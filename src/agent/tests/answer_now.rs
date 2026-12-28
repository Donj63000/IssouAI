use super::*;
use crate::agent::AnswerNow;

#[derive(Default)]
struct Flux {
    prompts: Mutex<Vec<Prompt>>,
    echec_relance: bool,
}

impl Brain for Flux {
    fn context(&self) -> u32 {
        8192
    }

    async fn generate(
        &self,
        p: &Prompt,
        stop: &CancellationToken,
        chunk: impl FnMut(&str) + Send,
    ) -> Result<Answer> {
        self.generate_observed(p, stop, chunk, |_| {}).await
    }

    async fn generate_observed(
        &self,
        p: &Prompt,
        stop: &CancellationToken,
        mut chunk: impl FnMut(&str) + Send,
        mut phase: impl FnMut(bool) + Send,
    ) -> Result<Answer> {
        self.prompts.lock().unwrap().push(p.clone());
        let text = match &p.schema {
            Some(s) if s["properties"]["objectifs"].is_object() => {
                r#"{"objectifs":["Comparer"],"requete":""}"#
            }
            Some(s) if s["properties"]["valides"].is_object() => {
                r#"{"rouvrir":[],"valides":[1],"acquis":"Critères vérifiés","requete":""}"#
            }
            Some(_) => r#"{"plan":"Tester"}"#,
            None => "Résultat complet.",
        };
        if p.thinking {
            phase(true);
            let interrupted = stop.is_cancelled();
            phase(false);
            if interrupted {
                chunk("Fragment périmé.");
                anyhow::bail!("Flux interrompu");
            }
            // Je simule un retour en réflexion après un premier fragment, même en JSON.
            chunk(&text[..1]);
            phase(true);
            phase(false);
            ensure!(!stop.is_cancelled(), "Premier texte perdu");
            chunk(&text[1..]);
        } else {
            ensure!(!self.echec_relance, "Relance indisponible");
            chunk(text);
        }
        Ok(Answer {
            text: text.into(),
            tokens: 5,
            ..Default::default()
        })
    }
}

fn observer(
    action: impl Fn(&AnswerNow, usize, bool) + Send + Sync + 'static,
) -> (Bridge, AnswerNow) {
    let gate = AnswerNow::default();
    let clic = gate.clone();
    let mut b = bridge::mock();
    b.emit = Arc::new(move |e| {
        if e["type"] == "activity"
            && let Some(last) = e["activity"].as_array().and_then(|a| a.last())
            && last["phase"] == "thinking"
        {
            action(
                &clic,
                last["seq"].as_u64().unwrap() as usize,
                e["canAnswerNow"] == true,
            );
        }
    });
    (b, gate)
}

fn double_clic(gate: &AnswerNow, seq: usize, active: bool) {
    assert!(active);
    assert!(gate.request(seq - 1).is_err());
    gate.request(seq).unwrap();
    assert!(gate.request(seq).is_err());
}

fn verifier_relance(prompts: &[Prompt], sortie: u32) {
    let (initial, direct) = (&prompts[0], &prompts[1]);
    assert!(initial.thinking && initial.budget.unwrap() > 0);
    assert_eq!(initial.messages, direct.messages);
    assert_eq!(initial.schema, direct.schema);
    assert_eq!(initial.temperature, direct.temperature);
    assert_eq!(initial.sampling, direct.sampling);
    assert_eq!(direct.max_tokens, sortie);
    assert!(
        prompts[1..]
            .iter()
            .all(|p| !p.thinking && p.budget.is_none())
    );
}

#[tokio::test]
async fn chat_double_clic_arret_prioritaire_et_echec_sans_boucle() -> Result<()> {
    for (arret, echec) in [(false, false), (true, false), (false, true)] {
        let dir = tempfile::tempdir()?;
        let db = Storage::open(dir.path())?;
        let mut t = work();
        t.mode = Mode::Chat;
        t.input =
            "Une salle contient 48 personnes. 15 sortent puis 7 entrent. Combien restent ?".into();
        let mut style = crate::preferences::Style::default();
        style.tuning.chat_tokens = 64;
        style.tuning.reasoning_tokens = 128;
        t.checkpoint.preferences = Some(style);
        t.checkpoint.gm_trace = Some(Default::default());
        db.begin(&t, "")?;
        let stop = CancellationToken::new();
        let parent = stop.clone();
        let (b, gate) = observer(move |g, seq, active| {
            double_clic(g, seq, active);
            if arret {
                parent.cancel();
            }
        });
        let brain = Flux {
            echec_relance: echec,
            ..Default::default()
        };
        let mut a = Agent::new(
            &brain,
            &mut t,
            &stop,
            &db,
            &b,
            dir.path(),
            if echec {
                "Document témoin".into()
            } else {
                String::new()
            },
        )?;
        a.answer_now = gate;
        let result = a.chat().await;
        let prompts = brain.prompts.lock().unwrap();
        assert_eq!(stop.is_cancelled(), arret);
        let system = prompts[0].messages[0]["content"].as_str().unwrap();
        assert_eq!(system.contains("48 − 15 + 7 = 40"), !echec);
        assert_eq!(prompts.len(), if arret { 1 } else { 2 });
        assert_eq!(a.turn.checkpoint.calls, prompts.len());
        if !arret {
            verifier_relance(&prompts, 64);
        }
        if arret || echec {
            assert!(result.is_err() && a.turn.answer.is_empty());
        } else {
            result?;
            assert!(a.answer_now.accepted() && a.turn.thinking);
            assert_eq!(a.turn.answer, "Résultat complet.");
            let view = crate::gm_inspect::inspect(a.turn);
            assert_eq!(view["composition"]["reasoning"], 0);
            assert_eq!(view["composition"]["response"], 64);
            assert!(view["firstTextMs"].is_number());
        }
    }
    Ok(())
}

#[tokio::test]
async fn plan_repris_une_fois_puis_etapes_et_redaction_sans_reflexion() -> Result<()> {
    for mode in [Mode::Work, Mode::Dev] {
        let dir = tempfile::tempdir()?;
        let db = Storage::open(dir.path())?;
        let mut t = work();
        t.mode = mode;
        db.begin(&t, "")?;
        let stop = CancellationToken::new();
        let (b, gate) = observer(double_clic);
        let brain = Flux::default();
        let mut a = Agent::new(&brain, &mut t, &stop, &db, &b, dir.path(), String::new())?;
        a.answer_now = gate;
        if mode == Mode::Work {
            a.work(&[Format::Md]).await?;
            assert_eq!(a.turn.checkpoint.done, [true]);
            assert_eq!(a.turn.files.len(), 1);
            reports::verify(dir.path(), &a.turn.files[0])?;
        } else {
            let schema = fields(json!({"plan":{"type":"string"}}));
            for task in ["Préparer", "Vérifier"] {
                let plan = a.plan_json("Plan", task, schema.clone(), 540).await?;
                assert_eq!(plan, json!({"plan":"Tester"}));
            }
            a.compose("Tests terminés", true).await?;
        }
        assert!(a.turn.multi_agent() && a.answer_now.accepted());
        assert_eq!(a.turn.answer, "Résultat complet.");
        assert_eq!(a.turn.checkpoint.generated_tokens, 15);
        let prompts = brain.prompts.lock().unwrap();
        assert_eq!(prompts.len(), 4);
        verifier_relance(&prompts, if mode == Mode::Work { 550 } else { 540 });
        let fresh = Agent::new(&brain, &mut t, &stop, &db, &b, dir.path(), String::new())?;
        assert!(!fresh.answer_now.accepted() && fresh.turn.multi_agent());
    }
    Ok(())
}

#[tokio::test]
async fn premier_fragment_ou_budget_insuffisant_conserve_le_flux_initial() -> Result<()> {
    for mode in [Mode::Chat, Mode::Work, Mode::Dev] {
        for limite in [false, true] {
            let dir = tempfile::tempdir()?;
            let db = Storage::open(dir.path())?;
            let mut t = work();
            t.mode = mode;
            if limite {
                let gm = &mut t.checkpoint.gm_limits;
                gm.chat_cycle = 1;
                gm.dev_cycle = 1;
                gm.work_cycle = 2; // Je garde le dernier appel pour la synthèse.
            }
            db.begin(&t, "")?;
            let stop = CancellationToken::new();
            let phases = AtomicUsize::new(0);
            let (b, gate) = observer(move |g, seq, active| {
                if limite {
                    assert!(g.request(seq).is_err());
                } else if phases.fetch_add(1, Ordering::SeqCst) == 0 {
                    assert!(active);
                } else {
                    assert!(!active && g.request(seq).is_err());
                }
            });
            let brain = Flux::default();
            let mut a = Agent::new(&brain, &mut t, &stop, &db, &b, dir.path(), String::new())?;
            a.answer_now = gate;
            if mode == Mode::Chat {
                a.chat().await?;
                assert_eq!(a.turn.answer, "Résultat complet.");
            } else {
                let schema = fields(json!({"plan":{"type":"string"}}));
                let plan = a.plan_json("Plan", "Préparer", schema, 540).await?;
                assert_eq!(plan["plan"], "Tester");
            }
            assert!(!a.answer_now.accepted() && !stop.is_cancelled());
            assert_eq!(a.calls, 1);
            assert_eq!(brain.prompts.lock().unwrap().len(), 1);
        }
    }
    Ok(())
}
