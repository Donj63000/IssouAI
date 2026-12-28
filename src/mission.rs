//! Je ne conserve que les étapes observables, jamais les réflexions privées du modèle.
use crate::{
    bridge::Bridge,
    reports::Format,
    storage::{Artifact, Mode, Turn, shorten},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Activity {
    pub seq: usize,
    pub action: String,
    pub role: String,
    pub label: String,
    pub state: String,
    pub phase: String,
    pub attempt: usize,
    pub active_ms: u64,
    pub thinking_ms: u64,
    pub at_ms: i64,
}

// Cette indication est reconstruite depuis les originaux à chaque ouverture.
// Elle n'accorde aucun droit et ne vaut jamais résultat de la mission en cours.
#[derive(Debug, Clone)]
pub(crate) struct PastCheck {
    pub turn: String,
    pub revision: String,
    pub tests: u64,
    pub gui: bool,
    pub matches_files: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Checkpoint {
    pub version: u8,
    pub parent: String,
    pub calls: usize,
    pub project: String,
    pub workspace: Value,
    pub origin: String,
    pub memory_version: u8,
    pub preferences: Option<crate::preferences::Style>,
    // Les plafonds suivent la mission. La trace facultative appartient au seul tour affiché.
    pub gm_limits: crate::gm_inspect::GmLimits,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gm_revision: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gm_trace: Option<crate::gm_inspect::GmTrace>,
    #[serde(skip)]
    pub(crate) past_check: Option<PastCheck>,
    pub initial: String,
    pub last_request: String,
    pub compactions: usize,
    pub generated_tokens: u64,
    pub estimated_input: u64,
    pub next_role: String,
    pub objective: String,
    pub reason: String,
    pub proofs: Vec<String>,
    pub dev: Value,
    pub goals: Vec<String>,
    pub done: Vec<bool>,
    pub memo: String,
    pub gap: String,
    pub next_query: String,
    // Je ne reprends que le sujet public déjà filtré, dans le même fil.
    pub web_subject: String,
    pub web_elapsed_ms: u64,
    pub queries: Vec<String>,
    pub web_stopped: bool,
    pub pending_query: bool,
    pub planned_exports: Vec<Format>,
    pub receipt: Option<Artifact>,
    pub composed: bool,
    pub attachment_ids: Vec<String>,
    pub editor_pending: bool,
    pub context: String,
}

impl Turn {
    // Les rôles techniques restent utilisables par les anciens parcours. Une
    // étape qui prolonge la précédente peut déjà porter son libellé public.
    fn public_role<'a>(&self, role: &'a str) -> &'a str {
        if !self.multi_agent() {
            return "Issou.AI";
        }
        match role {
            "Coordinateur" | "Orchestrateur" | "Superviseur" => "Esclave 1 · Orchestrateur",
            "Planificateur" | "Architecte" => "Esclave 2 · Architecte",
            "Chercheur" => "Esclave 3 · Chercheur",
            "Développeur" => "Esclave 4 · Développeur",
            "Analyste" => "Esclave 4 · Analyste",
            "Python isolé" | "Terminal" | "Opérateur terminal" => {
                "Esclave 5 · Opérateur terminal"
            }
            "Testeur" => "Esclave 6 · Testeur",
            "Contradicteur" => "Esclave 7 · Contradicteur",
            "Correcteur" | "Débogueur" => "Esclave 7 · Débogueur",
            "Rédacteur" => "Esclave 8 · Rédacteur",
            "Relecteur" => "Esclave 8 · Relecteur",
            "Export" | "Vérificateur" | "Vérificateur final" => "Esclave 9 · Vérificateur final",
            _ => role,
        }
    }

    // Le choix est figé au départ de la mission, même si on change les réglages pendant la réponse.
    pub fn multi_agent(&self) -> bool {
        self.thinking && matches!(self.mode, Mode::Work | Mode::Dev)
    }

    pub fn can_resume(&self) -> bool {
        self.checkpoint.version == 1
            && !self.checkpoint.editor_pending
            && matches!(self.mode, Mode::Dev | Mode::Work)
            && matches!(
                self.status.as_str(),
                "cancelled" | "partial" | "interrupted" | "error"
            )
    }

    pub fn record(&mut self, role: &str, phase: &str, attempt: usize, label: &str) {
        let now = Instant::now();
        if let Some(trace) = self.checkpoint.gm_trace.as_mut() {
            trace.started.get_or_insert(now);
        }
        let delta = self
            .clock
            .replace(now)
            .map(|p| now.saturating_duration_since(p))
            .unwrap_or_default();
        let visible_role = self.public_role(role);
        self.record_elapsed(visible_role, phase, attempt, label, delta);
    }

    // Une transition ferme l'intervalle précédent. L'horloge système ne sert qu'à l'affichage.
    fn record_elapsed(
        &mut self,
        role: &str,
        phase: &str,
        attempt: usize,
        label: &str,
        delta: Duration,
    ) {
        let mut active_ms = 0;
        let mut thinking_ms = 0;
        if let Some(last) = self.activity.last() {
            active_ms = last.active_ms;
            thinking_ms = last.thinking_ms;
            if last.state == "running" {
                active_ms += delta.as_millis() as u64;
                if last.phase == "thinking" {
                    thinking_ms += delta.as_millis() as u64;
                }
            }
        }
        let state = match phase {
            "waiting" | "done" | "partial" | "error" | "cancelled" => phase,
            _ => "running",
        };
        self.activity.push(Activity {
            seq: self.activity.len() + 1,
            action: format!("{}-{}", self.id, self.activity.len() + 1),
            role: shorten(role, 70),
            phase: phase.into(),
            attempt,
            label: shorten(label, 220),
            state: state.into(),
            active_ms,
            thinking_ms,
            at_ms: chrono::Utc::now().timestamp_millis(),
        });
    }
    pub fn notify_activity(&self, bridge: &Bridge) {
        self.notify_phase(bridge, false);
    }
    pub(crate) fn notify_phase(&self, bridge: &Bridge, can_answer_now: bool) {
        let mut event =
            json!({"type":"activity","id":self.id,"thread":self.thread,"activity":self.activity});
        if can_answer_now {
            event["canAnswerNow"] = json!(true);
        }
        bridge.send(event);
    }
    pub(crate) fn publish_answer(&mut self, bridge: &Bridge, sequence: usize) {
        if !self.answer.trim().is_empty()
            && let Some(trace) = self.checkpoint.gm_trace.as_mut()
        {
            trace.visible();
        }
        bridge.send(json!({"type":"delta","id":self.id,"thread":self.thread,
            "call":self.checkpoint.calls,"seq":sequence,"text":self.answer}));
    }
    pub fn finish_activity(&mut self) {
        let (phase, label) = match self.status.as_str() {
            "cancelled" => ("cancelled", "Travail arrêté"),
            "partial" => ("partial", "Vérifications restantes"),
            "done" => ("done", "Travail terminé"),
            _ => ("error", "Mission interrompue"),
        };
        self.record("Issou.AI", phase, 0, label);
        self.clock = None;
        // La copie de travail n'est utile que pour les missions qui restent à reprendre.
        if self.status == "done" {
            self.checkpoint.dev = Value::Null;
            self.checkpoint.context.clear();
            self.checkpoint.last_request.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roles_uniquement_dans_les_deux_modes_en_equipe() {
        for mode in [Mode::Chat, Mode::Work, Mode::Dev] {
            for thinking in [false, true] {
                let mut t = Turn {
                    mode,
                    thinking,
                    id: "tour".into(),
                    ..Default::default()
                };
                let roles = [
                    "Coordinateur",
                    "Architecte",
                    "Chercheur",
                    "Développeur",
                    "Python isolé",
                    "Testeur",
                    "Correcteur",
                    "Relecteur",
                    "Vérificateur",
                ];
                for (i, name) in roles.iter().enumerate() {
                    t.record(name, "model", 1, "Essai");
                    let event = t.activity.last().unwrap();
                    assert_eq!(event.action, format!("tour-{}", i + 1));
                    if thinking && mode != Mode::Chat {
                        assert!(event.role.starts_with(&format!("Esclave {} · ", i + 1)));
                    } else {
                        assert_eq!(event.role, "Issou.AI");
                    }
                }
            }
        }
        let ancient: Checkpoint = serde_json::from_str(r#"{"version":1,"calls":11}"#).unwrap();
        assert!(ancient.project.is_empty() && ancient.workspace.is_null());
        assert_eq!(ancient.calls, 11);
    }
    #[test]
    fn cumul_reflexion_sans_attente_ni_decalage_horloge() {
        let mut t = Turn::default();
        for (phase, d) in [
            ("loading", 0),
            ("thinking", 340),
            ("model", 230),
            ("waiting", 610),
            ("thinking", 7800),
            ("testing", 110),
            ("done", 930),
        ] {
            t.record_elapsed("Agent", phase, 1, "Étape", Duration::from_millis(d));
        }
        let last = t.activity.last().unwrap();
        assert_eq!((last.active_ms, last.thinking_ms, last.seq), (2220, 340, 7));
        let copy: Turn = serde_json::from_value(serde_json::to_value(t).unwrap()).unwrap();
        assert_eq!(copy.activity.last().unwrap().active_ms, 2220);
        assert!(copy.clock.is_none());
    }
}
