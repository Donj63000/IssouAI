use super::*;
use crate::gm_inspect::{GmLimits, WebDepth, inspect};

#[tokio::test]
async fn gm_reserve_de_synthese_et_compteur_cumule() -> Result<()> {
    let d = tempfile::tempdir()?;
    let db = Storage::open(d.path())?;
    let c = CancellationToken::new();
    let b = bridge::mock();
    let brain = Fake::with(vec![]);
    let mut t = work();
    t.checkpoint.gm_limits = GmLimits {
        work_cycle: 2,
        work_total: 3,
        ..Default::default()
    };
    t.checkpoint.gm_trace = Some(Default::default());
    db.begin(&t, "")?;
    {
        let mut a = Agent::new(&brain, &mut t, &c, &db, &b, d.path(), String::new())?;
        assert_eq!(a.remaining_calls(), 2);
        a.reserve_call(false)?;
        assert!(a.reserve_call(false).is_err());
        a.reserve_call(true)?;
        assert_eq!(a.remaining_calls(), 0);
    }
    let mut t = db.turn(&t.id)?;
    let mut a = Agent::new(&brain, &mut t, &c, &db, &b, d.path(), String::new())?;
    assert_eq!(a.remaining_calls(), 1);
    assert!(a.reserve_call(false).is_err());
    a.reserve_call(true)?;
    let view = inspect(a.turn);
    assert_eq!(view["tools"]["cycleCalls"], 1);
    assert_eq!(view["calls"], 3);
    assert_eq!(view["tools"]["remaining"], 0);
    Ok(())
}

#[tokio::test]
async fn gm_plafond_reponse_sur_passe_et_suite_pas_sur_json() -> Result<()> {
    struct Writer(AtomicUsize);
    impl Brain for Writer {
        fn context(&self) -> u32 {
            8192
        }
        async fn generate(
            &self,
            p: &Prompt,
            _: &CancellationToken,
            mut send: impl FnMut(&str) + Send,
        ) -> Result<Answer> {
            let n = self.0.fetch_add(1, Ordering::SeqCst);
            let text = match n {
                0 => {
                    assert!(p.schema.is_some());
                    assert_eq!(p.max_tokens, 512);
                    r#"{"ok":true}"#
                }
                1 => {
                    assert_eq!(p.budget, Some(128));
                    assert_eq!(p.max_tokens, 128 + 64);
                    "Un début."
                }
                2 => {
                    assert_eq!(p.max_tokens, 64);
                    " Une fin."
                }
                _ => panic!("Appel supplémentaire inattendu"),
            };
            send(text);
            Ok(Answer {
                text: text.into(),
                truncated: n == 1,
                ..Default::default()
            })
        }
    }
    let d = tempfile::tempdir()?;
    let db = Storage::open(d.path())?;
    let c = CancellationToken::new();
    let mut b = bridge::mock();
    let mut t = Turn::new(
        "".into(),
        "Réponds au message.".into(),
        Mode::Chat,
        model::Model::Small,
    );
    let mut p = crate::preferences::Style::default();
    p.tuning.chat_tokens = 64;
    p.tuning.reasoning_tokens = 128;
    p.maximum = true;
    t.thinking = true;
    t.checkpoint.preferences = Some(p);
    t.checkpoint.gm_trace = Some(Default::default());
    db.begin(&t, "")?;
    let (thread, id) = (t.thread.clone(), t.id.clone());
    b.emit = Arc::new(move |e| {
        if e["type"] == "delta" || e["type"] == "metrics" {
            assert_eq!(e["thread"], thread);
            assert_eq!(e["id"], id);
            assert!(e["call"] == 2 || e["call"] == 3);
            assert!(e["seq"].as_u64().unwrap() >= 1);
        }
    });
    let brain = Writer(AtomicUsize::new(0));
    let mut a = Agent::new(&brain, &mut t, &c, &db, &b, d.path(), "Pièce témoin".into())?;
    a.json(
        "Réponds en JSON.",
        "Test.",
        fields(json!({"ok":{"type":"boolean"}})),
        512,
    )
    .await?;
    a.chat().await?;
    assert_eq!(t.answer, "Un début. Une fin.");
    let view = inspect(&t);
    assert_eq!(view["composition"]["response"], 64);
    assert_eq!(view["composition"]["reasoning"], 128);
    assert!(view["composition"]["attachments"].as_u64().unwrap() > 0);
    assert!(view["firstTextMs"].is_number());
    Ok(())
}

#[tokio::test]
async fn gm_recherche_personnalisee_profondeur_et_quota() -> Result<()> {
    for quota in [false, true] {
        let d = tempfile::tempdir()?;
        let db = Storage::open(d.path())?;
        let c = CancellationToken::new();
        let b = bridge::mock();
        let mut t = Turn::new(
            "".into(),
            "Compare en détail les rendus Blender sur Internet.".into(),
            Mode::Chat,
            model::Model::Small,
        );
        t.web = true;
        t.checkpoint.gm_limits = GmLimits {
            web_depth: WebDepth::Custom,
            web_queries: 2,
            web_sources: 3,
            web_seconds: 10,
            ..Default::default()
        };
        t.checkpoint.gm_trace = Some(Default::default());
        db.begin(&t, "")?;
        let brain = Fake::with(vec![
            json!({"requete":"Blender Cycles | Blender EEVEE | Blender rendu"}),
        ]);
        let mut a = Agent::new(&brain, &mut t, &c, &db, &b, d.path(), String::new())?;
        a.fetch = Arc::new(move |q, _| {
            Box::pin(async move {
                if quota {
                    anyhow::bail!("Quota gratuit d’Exa atteint. MarqueurPrive")
                }
                let mut first = source(q.clone());
                first.url = format!("https://example.org/{q}").replace(' ', "-");
                let mut second = source(q.clone());
                second.url = format!("https://example.net/{q}").replace(' ', "-");
                Ok(vec![first, second])
            })
        });
        a.initial_research().await?;
        let view = inspect(a.turn);
        assert_eq!(view["web"]["depth"], "deep");
        assert_eq!(view["web"]["queryLimit"], 2);
        assert_eq!(view["web"]["sourceLimit"], 3);
        assert_eq!(view["web"]["seconds"], 10);
        if quota {
            assert_eq!(view["web"]["queries"], 1);
            assert!(view["web"]["stop"].as_str().unwrap().contains("Quota"));
            assert!(!view.to_string().contains("MarqueurPrive"));
        } else {
            assert_eq!(view["web"]["queries"], 2);
            assert_eq!(view["web"]["pages"], 3);
            assert_eq!(view["web"]["domains"], 2);
        }
    }
    Ok(())
}

#[tokio::test]
async fn gm_filtre_confidentiel_retient_uniquement_les_categories() -> Result<()> {
    let d = tempfile::tempdir()?;
    let db = Storage::open(d.path())?;
    let c = CancellationToken::new();
    let mut b = bridge::mock();
    let mut t = Turn::new(
        "".into(),
        "D’après mes notes, quel est le poids de la farine ?".into(),
        Mode::Chat,
        model::Model::Small,
    );
    t.local_only = true;
    t.memory.push(crate::knowledge::Passage {
        title: "MarqueurPrive.md".into(),
        excerpt: "Farine 120 g.".into(),
        ..Default::default()
    });
    t.checkpoint.gm_trace = Some(Default::default());
    db.begin(&t, "")?;
    let fake = Fake::with(vec![json!(
        "La farine pèse 999 kg [M1].\n\nLa farine pèse 120 g [M1]."
    )]);
    b.emit = Arc::new(|e| {
        if e["type"] == "delta" {
            assert_eq!(e["text"], "La farine pèse 120 g [M1].")
        }
    });
    let mut a = Agent::new(&fake, &mut t, &c, &db, &b, d.path(), String::new())?;
    a.fetch = Arc::new(|_, _| panic!("Fuite vers le réseau"));
    a.chat().await?;
    db.update(&t)?;
    let view = inspect(&db.turn(&t.id)?);
    assert_eq!(view["memory"]["sent"], 1);
    assert_eq!(view["references"]["memory"], json!([1]));
    assert!(view["firstTextMs"].is_number());
    assert!(!view["rejections"].as_object().unwrap().is_empty());
    assert!(!view.to_string().contains("MarqueurPrive"));
    assert!(!view.to_string().contains("999 kg"));
    Ok(())
}
