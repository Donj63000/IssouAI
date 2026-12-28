//! Le clic vaut pour cette exécution seulement. Une reprise retrouve les réglages du tour.
use super::{Agent, Brain, Mode, Prompt, Turn};
use crate::runtime::Answer;
use anyhow::Result;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio_util::sync::CancellationToken;

#[derive(Clone, Default)]
pub(crate) struct AnswerNow(Arc<Mutex<State>>);

#[derive(Default)]
struct State {
    active: Option<Reflection>,
    accepted: bool,
}

struct Reflection {
    seq: usize,
    stream: CancellationToken,
    available: bool,
    deadline: Instant,
}

impl AnswerNow {
    pub(crate) fn request(&self, seq: usize) -> Result<(), &'static str> {
        let mut state = self.0.lock().unwrap();
        let Some(active) = state.active.as_ref().filter(|a| a.seq == seq) else {
            return Err("");
        };
        if active.stream.is_cancelled() {
            return Err("");
        }
        if !active.available || Instant::now() >= active.deadline {
            return Err(
                "La limite d’appels ou de temps empêche une relance. La réflexion en cours continue.",
            );
        }
        // Le même verrou départage le clic et le premier fragment, même encore privé.
        active.stream.cancel();
        state.accepted = true;
        state.active = None;
        Ok(())
    }

    pub(crate) fn accepted(&self) -> bool {
        self.0.lock().unwrap().accepted
    }

    fn close(&self) {
        self.0.lock().unwrap().active = None;
    }
}

impl<B: Brain> Agent<'_, B> {
    pub(super) async fn observed(
        &mut self,
        prompt: &mut Prompt,
        role: &str,
        pass: usize,
        text_limit: u32,
        mut chunk: impl FnMut(&mut Turn, &str) + Send,
    ) -> Result<Answer> {
        let plan = prompt.schema.is_some();
        let control = &self.answer_now;
        let bridge = self.bridge;
        let parent = self.cancel;
        if prompt.thinking {
            let stream = parent.child_token();
            let available = self.remaining_calls() > if plan { self.for_final() } else { 0 };
            let deadline = self.deadline;
            let result = {
                // Les deux callbacks partagent le tour, sans verrou pendant les lectures réseau.
                let current = Mutex::new((&mut *self.turn, false));
                self.brain
                    .generate_observed(
                        prompt,
                        &stream,
                        |text| {
                            let mut current = current.lock().unwrap();
                            let (turn, started) = &mut *current;
                            if !*started {
                                control.close();
                                *started = true;
                            }
                            if !stream.is_cancelled() {
                                chunk(turn, text);
                            }
                        },
                        |thinking| {
                            let mut current = current.lock().unwrap();
                            let (turn, started) = &mut *current;
                            if !thinking {
                                control.close();
                            }
                            if *started || stream.is_cancelled() {
                                return;
                            }
                            let (phase, label) = match (thinking, plan) {
                                (true, true) => ("thinking", "Réflexion sur la demande"),
                                (true, false) => ("thinking", "Réflexion en cours"),
                                (false, true) => ("model", "Préparation du plan"),
                                (false, false) => ("model", "Rédaction de la réponse"),
                            };
                            turn.record(role, phase, pass, label);
                            if thinking {
                                control.0.lock().unwrap().active = Some(Reflection {
                                    seq: turn.activity.len(),
                                    stream: stream.clone(),
                                    available,
                                    deadline,
                                });
                            }
                            turn.notify_phase(bridge, thinking);
                        },
                    )
                    .await
            };
            control.close();
            self.check()?;
            if !stream.is_cancelled() {
                return result;
            }

            anyhow::ensure!(control.accepted(), "Génération arrêtée.");

            // Je relance uniquement la génération, jamais la recherche ni les actions du plan.
            self.check_memory()?;
            prompt.thinking = false;
            prompt.budget = None;
            prompt.max_tokens = text_limit;
            if !plan
                && let Some(composition) = self
                    .turn
                    .checkpoint
                    .gm_trace
                    .as_mut()
                    .and_then(|g| g.composition.as_mut())
            {
                composition.reasoning = 0;
                composition.response = text_limit;
            }
            let label = if self.turn.mode == Mode::Chat {
                "Préparation de la réponse…"
            } else {
                "Poursuite de la tâche…"
            };
            self.turn.record(role, "model", pass, label);
            self.turn.notify_activity(bridge);
            self.reserve_call(!plan)?;
        }
        self.check()?;
        self.brain
            .generate_observed(
                prompt,
                parent,
                |text| {
                    if !parent.is_cancelled() {
                        chunk(self.turn, text);
                    }
                },
                |_| {},
            )
            .await
    }
}
