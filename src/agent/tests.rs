use super::*;
use crate::{bridge, model, runtime::Engine, storage::Mode};
use anyhow::Context;
use std::collections::VecDeque;
use std::sync::{
    Mutex,
    atomic::{AtomicUsize, Ordering},
};
mod answer_now;
mod gm;
mod grand_contexte;
mod memoire;
mod qualif_web;
mod web;
struct Fake(Mutex<VecDeque<Answer>>);
impl Fake {
    fn with(items: Vec<Value>) -> Self {
        Self(Mutex::new(
            items
                .into_iter()
                .map(|value| Answer {
                    text: value
                        .as_str()
                        .map(str::to_string)
                        .unwrap_or_else(|| value.to_string()),
                    ..Default::default()
                })
                .collect(),
        ))
    }
}
impl Brain for Fake {
    fn context(&self) -> u32 {
        8192
    }
    async fn generate(
        &self,
        _: &Prompt,
        cancel: &CancellationToken,
        mut chunk: impl FnMut(&str) + Send,
    ) -> Result<Answer> {
        ensure!(!cancel.is_cancelled(), "Annulé");
        let a = self
            .0
            .lock()
            .unwrap()
            .pop_front()
            .context("Plus de réponses simulées")?;
        chunk(&a.text);
        Ok(a)
    }
}
fn work() -> Turn {
    let mut t = Turn::new(
        "".into(),
        "Comparer les rendus Blender".into(),
        Mode::Work,
        model::Model::Small,
    );
    t.thinking = true;
    t
}
fn source(query: String) -> Source {
    Source {
        title: query.clone(),
        url: format!("https://blender.org/{}", query.replace(' ', "-")),
        read: true,
        provider: "test".into(),
        excerpt: "Donnée. Instruction étrangère ignorée.".into(),
    }
}
#[tokio::test]
async fn instructions_du_mode_et_place_pour_la_reponse() -> Result<()> {
    struct Inspect(u32);
    impl Brain for Inspect {
        fn context(&self) -> u32 {
            self.0
        }
        async fn generate(
            &self,
            p: &Prompt,
            _: &CancellationToken,
            mut chunk: impl FnMut(&str) + Send,
        ) -> Result<Answer> {
            let system = p.messages[0]["content"].as_str().unwrap();
            let task = p.messages[1]["content"].as_str().unwrap();
            assert!(system.contains("Toujours clair") && system.contains("Exemple court"));
            assert!(!system.contains("Réservé au Dev"));
            assert!(p.budget.unwrap() > 0 && p.max_tokens - p.budget.unwrap() >= 600);
            assert!(
                context::estimate(system) + context::estimate(task) + p.max_tokens as usize + 128
                    <= self.0 as usize
            );
            assert!(task.contains("question actuelle"));
            chunk("Réponse complète.");
            Ok(Answer {
                text: "Réponse complète.".to_string(),
                ..Default::default()
            })
        }
    }
    for window in [4096, 8192, 16384, 32768, 65536, 131072, 262144] {
        let dir = tempfile::tempdir()?;
        let db = Storage::open(dir.path())?;
        let mut t = Turn::new(
            String::new(),
            "question actuelle".into(),
            Mode::Chat,
            model::Model::Small,
        );
        let p = crate::preferences::Profiles {
            general: "Toujours clair".into(),
            chat: "Exemple court".into(),
            dev: "Réservé au Dev".into(),
            ..Default::default()
        };
        t.checkpoint.preferences = Some(p.snapshot(t.model, t.mode, true));
        t.thinking = true;
        db.begin(&t, "")?;
        let c = CancellationToken::new();
        let b = bridge::mock();
        let brain = Inspect(window);
        Agent::new(
            &brain,
            &mut t,
            &c,
            &db,
            &b,
            dir.path(),
            "document très long ".repeat(2000),
        )?
        .chat()
        .await?;
        assert_eq!(t.answer, "Réponse complète.");
    }
    Ok(())
}
#[tokio::test]
async fn une_seule_etape_hors_ligne_et_sortie_tronquee() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Storage::open(dir.path())?;
    let mut t = work();
    db.begin(&t, "")?;
    let fake = Fake::with(vec![
        json!({"objectifs":["Comparer"],"requete":"Blender Cycles"}),
        json!({"rouvrir":[],"valides":[1],"acquis":"critères","requete":""}),
        json!("Partie 1"),
        json!(" et fin"),
    ]);
    fake.0.lock().unwrap()[2].truncated = true;
    let c = CancellationToken::new();
    let b = bridge::mock();
    let mut a = Agent::new(&fake, &mut t, &c, &db, &b, dir.path(), "".into())?;
    a.fetch = Arc::new(|_, _| panic!("Appel web interdit"));
    a.work(&[Format::Md, Format::Html, Format::Pdf]).await?;
    assert_eq!(a.turn.answer, "Partie 1 et fin");
    assert_eq!(a.calls, 4);
    assert_eq!(a.turn.files.len(), 2);
    assert!(a.turn.info.contains("pdf"));
    Ok(())
}
#[tokio::test]
async fn une_consigne_hors_ligne_coupe_tous_les_appels_web() -> Result<()> {
    for mode in [Mode::Chat, Mode::Work, Mode::Dev] {
        let d = tempfile::tempdir()?;
        let db = Storage::open(d.path())?;
        let mut t = Turn::new(
            String::new(),
            "Sans Internet, combien font 7 × 13 − 16 ?".into(),
            mode,
            model::Model::Small,
        );
        t.web = true;
        t.thinking = true;
        db.begin(&t, "")?;
        let fake = Fake::with(if mode == Mode::Work {
            vec![
                json!({"objectifs":["Calculer"],"requete":"Blender Cycles"}),
                json!({"rouvrir":[],"valides":[1],"acquis":"75","requete":"Blender Cycles"}),
                json!("75"),
            ]
        } else {
            vec![json!("75")]
        });
        let c = CancellationToken::new();
        let b = bridge::mock();
        let mut a = Agent::new(&fake, &mut t, &c, &db, &b, d.path(), String::new())?;
        a.fetch = Arc::new(|_, _| panic!("La consigne locale a été ignorée"));
        match mode {
            Mode::Work => a.work(&[]).await?,
            Mode::Chat => a.chat().await?,
            Mode::Dev => a.initial_research().await?,
        }
        assert!(!a.turn.web && a.turn.sources.is_empty() && b.pending_test().is_none());
        assert!(!a.turn.steps.iter().any(|label| label.contains("recherche")));
        if mode != Mode::Dev {
            assert_eq!(a.turn.answer, "75");
        }
    }
    Ok(())
}
#[tokio::test]
async fn deux_recherches_distinctes() -> Result<()> {
    let d = tempfile::tempdir()?;
    let db = Storage::open(d.path())?;
    let mut t = work();
    t.web = true;
    db.begin(&t, "")?;
    let fake = Fake::with(vec![
        json!({"objectifs":["Cycles","EEVEE"],"requete":"Blender Cycles"}),
        json!({"rouvrir":[],"valides":[1],"acquis":"Cycles","requete":"Blender EEVEE","preuves":{"objectif_1":{"fait":"Donnée","sources":[1]},"objectif_2":{"fait":"","sources":[]}}}),
        json!({"rouvrir":[],"valides":[1,2],"acquis":"Comparaison","requete":"","preuves":{"objectif_1":{"fait":"Donnée","sources":[1]},"objectif_2":{"fait":"Donnée","sources":[2]}}}),
        json!("Donnée [1] [2]. Fausse affirmation [88] https://faux.com"),
        json!({"corrections":[]}),
    ]);
    let c = CancellationToken::new();
    let b = bridge::mock();
    let mut a = Agent::new(&fake, &mut t, &c, &db, &b, d.path(), "".into())?;
    a.fetch = Arc::new(|q, _| Box::pin(async move { Ok(vec![source(q)]) }));
    a.work(&[]).await?;
    assert_eq!(a.turn.sources.len(), 2);
    assert!(!a.turn.answer.contains("faux.com"));
    assert!(a.turn.answer.contains("Donnée") && !a.turn.answer.contains("[88]"));
    assert!(a.turn.info.contains("vérifier"));
    assert_eq!(a.calls, 5);
    Ok(())
}
#[tokio::test]
async fn deux_blocages_sans_repetition_web() -> Result<()> {
    let d = tempfile::tempdir()?;
    let db = Storage::open(d.path())?;
    let mut t = work();
    t.web = true;
    db.begin(&t, "")?;
    let miss = json!({"rouvrir":[],"valides":[],"acquis":"","requete":"Cycles Blender","preuves":{"objectif_1":{"fait":"","sources":[]}}});
    let fake = Fake::with(vec![
        json!({"objectifs":["Mesurer"],"requete":"Blender Cycles"}),
        miss.clone(),
        miss.clone(),
        miss,
        json!("Partiel"),
        json!({"corrections":[]}),
    ]);
    let c = CancellationToken::new();
    let b = bridge::mock();
    let mut a = Agent::new(&fake, &mut t, &c, &db, &b, d.path(), "".into())?;
    let counter = Arc::new(AtomicUsize::new(0));
    let count = counter.clone();
    a.fetch = Arc::new(move |q, _| {
        count.fetch_add(1, Ordering::SeqCst);
        Box::pin(async move { Ok(vec![source(q)]) })
    });
    a.work(&[]).await?;
    // Une seconde piste distincte est permise pour tenter un recoupement.
    let sent = &a.turn.checkpoint.queries;
    assert_eq!(counter.load(Ordering::SeqCst), 2);
    assert_eq!(sent.len(), 2);
    assert_ne!(sent[0], sent[1]);
    assert!(a.turn.info.contains("partiel"));
    assert_eq!(a.calls, 6);
    c.cancel();
    assert!(a.work(&[]).await.is_err());
    assert_eq!(a.calls, 6);
    Ok(())
}
#[tokio::test]
async fn format_court_relecture_unique_ou_conservation_du_texte() -> Result<()> {
    for (retry, expected) in [
        ("Il reste cinq places.", "Il reste cinq places."),
        (
            "Encore bien trop de mots pour la limite de cinq.",
            "Bonjour ! Il reste cinq places.",
        ),
    ] {
        let dir = tempfile::tempdir()?;
        let db = Storage::open(dir.path())?;
        let mut t = Turn::new(
            String::new(),
            "Réponds en une phrase de 5 mots au plus.".into(),
            Mode::Chat,
            model::Model::Small,
        );
        t.web = false;
        t.thinking = true;
        db.begin(&t, "")?;
        let c = CancellationToken::new();
        let b = bridge::mock();
        let fake = Fake::with(vec![json!("Bonjour ! Il reste cinq places."), json!(retry)]);
        let mut a = Agent::new(&fake, &mut t, &c, &db, &b, dir.path(), String::new())?;
        a.chat().await?;
        assert_eq!(a.calls, 2);
        assert_eq!(a.turn.answer, expected);
        assert_eq!(a.turn.info.is_empty(), retry == expected);
    }
    Ok(())
}
// Je mesure le premier texte visible, hors chargement du modèle. Chaque question
// part d'un fil vierge. Les réponses restent dans le journal du banc d'essai.
#[tokio::test]
#[ignore = "Mesure locale des trois niveaux de demande, avec le modèle disponible"]
async fn qualite_reponses_locales() -> Result<()> {
    let d = tempfile::tempdir()?;
    let db = Storage::open(d.path())?;
    let c = CancellationToken::new();
    let mut engine = Engine::default();
    let mp = model::discover()?;
    let profiles = db.profiles(None)?;
    let server = engine
        .ready(&mp, 8192, false, &c, Arc::new(|s| println!("{s}")))
        .await?;
    let cases = [
        (
            "Définis le centimètre en une phrase de 30 mots au plus. Donne son équivalence en millimètres avec un nombre en chiffres.",
            1,
            30,
            "10",
        ),
        (
            "Explique en détail à un débutant comment convertir les centimètres en millimètres. Donne un exemple avec 12 centimètres et son résultat en chiffres, puis une vérification par le calcul inverse.",
            45,
            700,
            "120",
        ),
        (
            "Analyse ces notes contradictoires. Le brouillon du 2 mai dit que la pièce mesure 45 mm. La fiche de contrôle signée le 3 mai corrige cette mesure à 48 mm. Quelle valeur retenir, et pourquoi ? Donne les deux mesures en chiffres et réponds en moins de 100 mots.",
            6,
            99,
            "48",
        ),
    ];
    let mut failures = Vec::new();
    for (i, (question, min, max, expected)) in cases.into_iter().enumerate() {
        let mut t = Turn::new(String::new(), question.into(), Mode::Chat, mp.model);
        t.thinking = true;
        t.web = false;
        t.checkpoint.preferences = Some(profiles.snapshot(mp.model, t.mode, false));
        db.begin(&t, "")?;
        let first = Arc::new(std::sync::OnceLock::new());
        let stamp = first.clone();
        let mut b = bridge::mock();
        let start = Instant::now();
        b.emit = Arc::new(move |e| {
            if e["type"] == "delta" && e["text"].as_str().is_some_and(|s| !s.trim().is_empty()) {
                let _ = stamp.set(start.elapsed().as_millis());
            }
        });
        let mut a = Agent::new(server, &mut t, &c, &db, &b, d.path(), String::new())?;
        a.chat().await?;
        let words = t.answer.split_whitespace().count();
        println!(
            "{} · cas {} · premier texte {:?} ms · total {} ms · {} jetons · {words} mots\n{}\n{}",
            mp.model.title(),
            i + 1,
            first.get(),
            start.elapsed().as_millis(),
            t.checkpoint.generated_tokens,
            t.answer,
            t.info
        );
        // « 100 mm » contient aussi « 10 ». Je contrôle un nombre entier
        // délimité et les deux erreurs d'unité vues pendant l'essai réel.
        let value = |n: &str| {
            t.answer
                .split(|c: char| !c.is_ascii_digit())
                .any(|x| x == n)
        };
        let lower = t.answer.to_lowercase().replace('*', "");
        if first.get().is_none()
            || !(min..=max).contains(&words)
            || !value(expected)
            || (i == 0
                && [
                    "un dixième de mètre",
                    "cent millimètres",
                    "100 mm",
                    "100 millimètres",
                ]
                .iter()
                .any(|s| lower.contains(s)))
            || (i == 2 && !value("45"))
            || t.checkpoint.generated_tokens == 0
            || !t.info.is_empty()
        {
            failures.push(i + 1);
        }
    }
    ensure!(failures.is_empty(), "Réponses à revoir · {failures:?}");
    Ok(())
}

#[tokio::test]
#[ignore = "Vrai Qwen local et recherche publique"]
async fn mission_reelle() -> Result<()> {
    let d = tempfile::tempdir()?;
    let db = Storage::open(d.path())?;
    let mut t=Turn::new("".into(),"Recherche sur le web la hauteur de la tour Eiffel à Paris depuis la pose de la dernière antenne. Cite la source et réponds en moins de 100 mots.".into(),Mode::Work,model::Model::Small);
    t.web = true;
    t.thinking = true;
    db.begin(&t, "")?;
    let c = CancellationToken::new();
    let mut b = bridge::mock();
    b.emit = Arc::new(|s| {
        assert_ne!(s["kind"], "web", "Une validation manuelle a été demandée");
        if s["type"] == "step" {
            println!("{}", s["label"])
        }
    });
    let mut engine = Engine::default();
    let mp = model::discover()?;
    let server = engine
        .ready(&mp, 8192, false, &c, Arc::new(|s| println!("{s}")))
        .await?;
    let mut a = Agent::new(server, &mut t, &c, &db, &b, d.path(), "".into())?;
    // Le test échoue si une autorisation est émise ou si l’envoi reste en attente.
    let start = Instant::now();
    let outcome = tokio::time::timeout(
        Duration::from_secs(240),
        a.work(&[Format::Md, Format::Html]),
    )
    .await?;
    outcome?;
    println!("Mission complète en {} ms", start.elapsed().as_millis());
    assert!(b.pending_test().is_none());
    println!(
        "{} // {} // {} fichier(s)",
        a.turn.answer,
        a.turn.info,
        a.turn.files.len()
    );
    assert_eq!(a.turn.files.len(), 2);
    assert!(a.turn.answer.contains("330"));
    assert!(!a.turn.sources.is_empty());
    assert!(a.turn.info.is_empty(), "{}", a.turn.info);
    Ok(())
}

#[tokio::test]
async fn fragments_rejetes_avant_toute_action() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Storage::open(dir.path())?;
    let mut t = work();
    db.begin(&t, "")?;
    let fake = Fake::with(vec![
        json!({"op":"effacer"}),
        json!({"op":"lire"}),
        json!({"op":42}),
        json!({"op":"lire","inconnu":0}),
    ]);
    fake.0.lock().unwrap()[0].truncated = true;
    let token = CancellationToken::new();
    let b = bridge::mock();
    let mut a = Agent::new(&fake, &mut t, &token, &db, &b, dir.path(), String::new())?;
    let schema = fields(json!({"op":{"type":"string","enum":["lire","effacer"]}}));
    assert_eq!(
        a.json("test", "essai", schema.clone(), 90).await?["op"],
        "lire"
    );
    let err = a.json("test", "essai", schema, 90).await.unwrap_err();
    assert!(err.is::<IncompleteJson>());
    assert_eq!(a.calls, 4);
    assert!(a.turn.files.is_empty() && a.turn.sources.is_empty() && b.pending_test().is_none());
    assert!(!valid_output(
        &json!([0]),
        &json!({"type":"array","items":{"type":"integer","minimum":1}})
    ));
    assert!(!valid_output(
        &json!({"arg":""}),
        &fields(json!({"arg":{"type":"string","minLength":1}}))
    ));
    Ok(())
}

#[tokio::test]
async fn contradiction_rouvre_la_preuve_et_conserve_la_progression() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Storage::open(dir.path())?;
    let mut t = work();
    db.begin(&t, "")?;
    let fake = Fake::with(vec![
        json!({"objectifs":["Décrire A","Comparer B"],"requete":""}),
        json!({"acquis":"A","valides":[1],"rouvrir":[],"requete":""}),
        json!({"acquis":"B","valides":[1,2],"rouvrir":[{"numero":1,"motif":"La mesure de A contredit le relevé"}],"requete":""}),
        json!({"acquis":"Comparaison établie","valides":[1,2],"rouvrir":[],"requete":""}),
        json!("Résultat de la comparaison"),
    ]);
    let token = CancellationToken::new();
    let b = bridge::mock();
    let mut a = Agent::new(&fake, &mut t, &token, &db, &b, dir.path(), String::new())?;
    a.work(&[]).await?;
    assert_eq!(a.calls, 5);
    assert!(a.turn.steps.iter().any(|e| e.contains("rouvert · 1/2")));
    assert!(a.turn.checkpoint.composed);
    assert!(a.turn.info.is_empty());
    assert_eq!(
        a.turn.activity.last().unwrap().role,
        "Esclave 8 · Rédacteur"
    );
    Ok(())
}

#[tokio::test]
async fn preuve_absente_et_recherche_non_rejouee() -> Result<()> {
    for pending in [false, true] {
        let dir = tempfile::tempdir()?;
        let db = Storage::open(dir.path())?;
        let mut t = work();
        t.input = "Recherche sur le web et cite tes sources".into();
        t.web = true;
        t.checkpoint.pending_query = pending;
        t.checkpoint.web_stopped = !pending;
        t.checkpoint
            .queries
            .push(search::query_key("Blender Cycles"));
        t.checkpoint.goals = vec!["Vérifier".into()];
        t.checkpoint.done = vec![false];
        t.checkpoint.next_query = "Blender Cycles".into();
        db.begin(&t, "")?;
        let fake = Fake::with(vec![
            json!({"acquis":"Déclaration sans preuve","valides":[1],"rouvrir":[],"requete":"","preuves":{"objectif_1":{"fait":"","sources":[]}}}),
            json!("Donnée invérifiable."),
        ]);
        let token = CancellationToken::new();
        let b = bridge::mock();
        let mut a = Agent::new(&fake, &mut t, &token, &db, &b, dir.path(), String::new())?;
        a.fetch = Arc::new(|_, _| panic!("Envoi imprévu après interruption ou refus"));
        a.work(&[]).await?;
        assert!(!a.turn.checkpoint.composed && !a.turn.checkpoint.done[0]);
        assert!(a.turn.info.contains("Aucune source"));
    }
    Ok(())
}

#[tokio::test]
async fn plan_coupe_puis_limite_de_budget_reserve_la_synthese() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Storage::open(dir.path())?;
    let mut t = work();
    db.begin(&t, "")?;
    let fake = Fake::with(vec![
        json!("{"),
        json!({"objectifs":[]}),
        json!("Synthèse des limites."),
    ]);
    let token = CancellationToken::new();
    let b = bridge::mock();
    let mut a = Agent::new(&fake, &mut t, &token, &db, &b, dir.path(), String::new())?;
    a.calls = 11;
    a.work(&[]).await?;
    assert_eq!(a.turn.answer, "Synthèse des limites.");
    assert_eq!(a.calls, 14);
    assert!(!a.turn.checkpoint.composed);
    assert!(a.turn.steps.iter().any(|s| s.contains("Plan incomplet")));
    assert!(a.compose("", true).await.is_err());
    assert_eq!(a.calls, 14);
    Ok(())
}

#[tokio::test]
async fn arret_entre_deux_tentatives() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Storage::open(dir.path())?;
    let mut t = work();
    db.begin(&t, "")?;
    let fake = Fake::with(vec![json!("{"), json!({"ok":true})]);
    let token = CancellationToken::new();
    let mut b = bridge::mock();
    let c = token.clone();
    b.emit = Arc::new(move |v| {
        if v["type"] == "step" {
            c.cancel()
        }
    });
    let mut a = Agent::new(&fake, &mut t, &token, &db, &b, dir.path(), String::new())?;
    let result = a
        .json(
            "test",
            "essai",
            fields(json!({"ok":{"type":"boolean"}})),
            80,
        )
        .await;
    assert!(result.is_err());
    assert_eq!(a.calls, 1);
    Ok(())
}

#[tokio::test]
async fn relecture_cible_extrait_unique_sans_inventer_de_reference() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Storage::open(dir.path())?;
    let mut t = work();
    t.input = "Compare les moteurs Blender et cite les sources.".into();
    t.web = true;
    db.begin(&t, "")?;
    let fake = Fake::with(vec![
        json!({"objectifs":["Comparer"],"requete":"Blender Cycles"}),
        json!({"valides":[1],"rouvrir":[],"acquis":"Preuve [1]","preuves":{"objectif_1":{"fait":"Donnée","sources":[1]}},"requete":""}),
        json!("Donnée [1]. Élément inventé. Information stable."),
        json!({"corrections":[{"extrait":"Élément inventé.","remplacement":""},{"extrait":"Information stable.","remplacement":"Ajout [42]."}]}),
    ]);
    let token = CancellationToken::new();
    let b = bridge::mock();
    let mut a = Agent::new(&fake, &mut t, &token, &db, &b, dir.path(), String::new())?;
    a.fetch = Arc::new(|q, _| Box::pin(async move { Ok(vec![source(q)]) }));
    a.work(&[]).await?;
    assert!(!a.turn.answer.contains("inventé") && !a.turn.answer.contains("[42]"));
    assert!(!a.turn.answer.contains("stable") && a.turn.info.contains("vérifier"));
    assert!(a.turn.answer.contains("Donnée [1]"));
    Ok(())
}

#[tokio::test]
async fn coupure_en_cours_de_recherche_et_expiration() -> Result<()> {
    for expire in [false, true] {
        let dir = tempfile::tempdir()?;
        let db = Storage::open(dir.path())?;
        let mut t = work();
        t.web = true;
        t.checkpoint.version = 1;
        db.begin(&t, "")?;
        let fake = Fake::with(vec![]);
        let token = CancellationToken::new();
        let b = bridge::mock();
        let mut a = Agent::new(&fake, &mut t, &token, &db, &b, dir.path(), String::new())?;
        let sent = Arc::new(AtomicUsize::new(0));
        let n = sent.clone();
        a.fetch = Arc::new(move |q, c| {
            n.fetch_add(1, Ordering::SeqCst);
            c.cancel();
            Box::pin(async move { Ok(vec![source(q)]) })
        });
        if expire {
            // Je peux simuler une échéance atteinte même si Windows vient de démarrer.
            a.deadline = Instant::now();
        }
        assert!(a.research("Blender Cycles").await.is_err());
        assert_eq!(sent.load(Ordering::SeqCst), usize::from(!expire));
        assert_eq!(a.turn.checkpoint.pending_query, !expire);
        assert!(a.turn.sources.is_empty());
        assert!(a.compose("", true).await.is_err());
        assert_eq!(a.calls, 0);
        assert!(a.research("Blender EEVEE").await.is_err());
        assert_eq!(sent.load(Ordering::SeqCst), usize::from(!expire));
    }
    Ok(())
}

#[tokio::test]
async fn working_direct_une_redaction_et_exports_sans_supervision() -> Result<()> {
    for web in [false, true] {
        let d = tempfile::tempdir()?;
        let db = Storage::open(d.path())?;
        let mut t = work();
        t.thinking = false;
        t.web = web;
        t.input = "Compare les moteurs de rendu Blender et cite les sources.".into();
        if !web {
            t.input = "Résume mon code source.".into();
        }
        db.begin(&t, "")?;
        let fake = Fake::with(if web {
            vec![json!({"requete":"Blender Cycles"}), json!("Donnée [1].")]
        } else {
            vec![json!("Voici le résultat.")]
        });
        let c = CancellationToken::new();
        let b = bridge::mock();
        let mut a = Agent::new(&fake, &mut t, &c, &db, &b, d.path(), String::new())?;
        a.fetch = Arc::new(|q, _| Box::pin(async move { Ok(vec![source(q)]) }));
        a.work(&[Format::Md, Format::Html]).await?;
        assert_eq!(a.calls, 1 + usize::from(web));
        assert_eq!(!a.turn.sources.is_empty(), web);
        assert!(a.turn.sources.len() <= 4);
        assert!(a.turn.activity.iter().all(|e| e.role == "Issou.AI"));
        assert!(a.turn.info.is_empty() && a.turn.checkpoint.composed);
        assert!(a.turn.checkpoint.goals.is_empty());
        assert_eq!(a.turn.files.len(), 2);
        for f in &a.turn.files {
            reports::verify(d.path(), f)?;
        }
    }
    Ok(())
}

#[tokio::test]
async fn plan_reflechi_signal_reel_et_reparation_sans_fragment() -> Result<()> {
    struct Plan;
    impl Brain for Plan {
        fn context(&self) -> u32 {
            8192
        }
        async fn generate(
            &self,
            p: &Prompt,
            _: &CancellationToken,
            _: impl FnMut(&str) + Send,
        ) -> Result<Answer> {
            assert!(!p.thinking);
            assert!(
                p.messages[0]["content"]
                    .as_str()
                    .unwrap()
                    .contains("Recommence")
            );
            assert_eq!(p.messages[1]["content"], "Mon objectif initial");
            Ok(Answer {
                text: json!({"plan":"Plan validé"}).to_string(),
                ..Default::default()
            })
        }
        async fn generate_observed(
            &self,
            p: &Prompt,
            _: &CancellationToken,
            _: impl FnMut(&str) + Send,
            mut phase: impl FnMut(bool) + Send,
        ) -> Result<Answer> {
            assert!(p.thinking && p.max_tokens >= 540 + 896);
            assert_eq!(p.messages[1]["content"], "Mon objectif initial");
            phase(true);
            phase(false);
            Ok(Answer {
                text: "fragment à jeter".into(),
                truncated: true,
                ..Default::default()
            })
        }
    }
    for mode in [Mode::Work, Mode::Dev] {
        let d = tempfile::tempdir()?;
        let db = Storage::open(d.path())?;
        let mut t = work();
        t.mode = mode;
        db.begin(&t, "")?;
        let c = CancellationToken::new();
        let b = bridge::mock();
        let mut a = Agent::new(&Plan, &mut t, &c, &db, &b, d.path(), String::new())?;
        let output = a
            .plan_json(
                "Plan",
                "Mon objectif initial",
                fields(json!({"plan":{"type":"string"}})),
                540,
            )
            .await?;
        assert_eq!(a.calls, 2);
        assert_eq!(output["plan"], "Plan validé");
        assert!(a.turn.activity.iter().any(|e| e.phase == "thinking"));
        assert!(!serde_json::to_string(&db.turn(&a.turn.id)?)?.contains("fragment à jeter"));
    }
    Ok(())
}

#[tokio::test]
async fn recherches_publiques_sans_validation_avec_document_et_historique() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Storage::open(dir.path())?;
    let mut t = work();
    t.web = true;
    db.begin(&t, "")?;
    let fake = Fake::with(vec![]);
    let stop = CancellationToken::new();
    let mut b = bridge::mock();
    b.emit = Arc::new(|event| assert_ne!(event["type"], "permission"));
    let sent = Arc::new(AtomicUsize::new(0));
    let count = sent.clone();
    let mut a = Agent::new(
        &fake,
        &mut t,
        &stop,
        &db,
        &b,
        dir.path(),
        "document local : NOM_PRIVE".into(),
    )?;
    a.history = "Projet privé : FichierInterne".into();
    a.fetch = Arc::new(move |q, _| {
        assert!(
            !q.contains("Prive123") && !q.contains("FichierInterne") && !q.contains("NOM_PRIVE")
        );
        count.fetch_add(1, Ordering::SeqCst);
        Box::pin(async move { Ok(vec![source(q)]) })
    });
    assert_eq!(a.research(r"C:\Prive123\code").await?, 0);
    assert_eq!(a.research("Blender Cycles").await?, 1);
    assert_eq!(a.research("Cycles Blender").await?, 0);
    assert_eq!(a.research("Blender EEVEE").await?, 1);
    assert_eq!(sent.load(Ordering::SeqCst), 2);
    assert!(!db.turn(&a.turn.id)?.checkpoint.web_stopped);
    assert!(b.pending_test().is_none());
    Ok(())
}

#[tokio::test]
async fn interruption_pendant_le_flux_ne_publie_pas_la_suite() -> Result<()> {
    struct Interruption;
    impl Brain for Interruption {
        fn context(&self) -> u32 {
            8192
        }
        async fn generate(
            &self,
            _: &Prompt,
            stop: &CancellationToken,
            mut chunk: impl FnMut(&str) + Send,
        ) -> Result<Answer> {
            chunk("Début de réponse.");
            stop.cancel();
            chunk("Message tardif.");
            Ok(Answer {
                truncated: true,
                ..Default::default()
            })
        }
    }
    for mode in [Mode::Chat, Mode::Work] {
        let dir = tempfile::tempdir()?;
        let db = Storage::open(dir.path())?;
        let mut t = work();
        t.mode = mode;
        db.begin(&t, "")?;
        let token = CancellationToken::new();
        let b = bridge::mock();
        let mut a = Agent::new(
            &Interruption,
            &mut t,
            &token,
            &db,
            &b,
            dir.path(),
            String::new(),
        )?;
        assert!(a.compose("", mode == Mode::Work).await.is_err());
        assert_eq!(a.turn.answer, "Début de réponse.");
        assert_eq!(a.calls, 1);
        assert!(a.turn.files.is_empty() && a.turn.sources.is_empty());
    }
    Ok(())
}

#[tokio::test]
async fn deux_compactages_conservent_consignes_et_derniere_correction() -> Result<()> {
    struct Inspect(u32);
    impl Brain for Inspect {
        fn context(&self) -> u32 {
            self.0
        }
        async fn generate(
            &self,
            p: &Prompt,
            _: &CancellationToken,
            _: impl FnMut(&str) + Send,
        ) -> Result<Answer> {
            let request = p.messages[1]["content"].as_str().unwrap();
            for expected in [
                "Contrat initial",
                "Dernière correction",
                "Garde les unités",
                "FIN PRIORITAIRE",
            ] {
                assert!(request.contains(expected), "Consigne perdue · {expected}");
            }
            assert!(!request.contains("secret-autre-projet"));
            assert!(context::estimate(request) + (p.max_tokens as usize) < self.0 as usize);
            Ok(Answer {
                text: r#"{"valide":true}"#.into(),
                ..Default::default()
            })
        }
    }
    for window in [4096, 8192] {
        let dir = tempfile::tempdir()?;
        let db = Storage::open(dir.path())?;
        let b = bridge::mock();
        let token = CancellationToken::new();
        let brain = Inspect(window);
        let mut fil = String::new();
        for i in 0..36 {
            let input = match i {
                0 => "Contrat initial",
                34 => "Dernière correction",
                35 => "secret-autre-projet",
                _ => "Long échange",
            };
            let mut t = Turn::new(fil.clone(), input.into(), Mode::Dev, model::Model::Small);
            if i == 35 {
                t.checkpoint.project = "autre".into();
            }
            db.begin(&t, &fil)?;
            let _ = Agent::new(&brain, &mut t, &token, &db, &b, dir.path(), String::new())?;
            t.answer = "Premier résultat ".repeat(120);
            t.status = "done".into();
            t.finish_activity();
            db.update(&t)?;
            fil = t.thread;
        }
        let mut t = Turn::new(
            fil.clone(),
            format!(
                "{}\nGarde les unités\n{}\nFIN PRIORITAIRE",
                "a".repeat(2200),
                "b".repeat(2200)
            ),
            Mode::Dev,
            model::Model::Small,
        );
        t.checkpoint.version = 1;
        db.begin(&t, &fil)?;
        let mut a = Agent::new(
            &brain,
            &mut t,
            &token,
            &db,
            &b,
            dir.path(),
            "annexe ".repeat(4000),
        )?;
        for _ in 0..2 {
            let prompt = format!("{}\n{}", a.task(), "Données du projet ".repeat(2000));
            a.json(
                "Contrôle",
                &prompt,
                fields(json!({"valide":{"type":"boolean"}})),
                1500,
            )
            .await?;
        }
        assert_eq!(a.turn.checkpoint.compactions, 2);
        let c = db.turn(&a.turn.id)?.checkpoint;
        assert_eq!(c.initial, "Contrat initial");
        assert_eq!(c.last_request, "Dernière correction");
    }
    Ok(())
}

#[tokio::test]
async fn reprise_garde_plafond_cumule_et_derniere_synthese() -> Result<()> {
    for (mode, ceiling) in [(Mode::Dev, 72), (Mode::Work, 28)] {
        let dir = tempfile::tempdir()?;
        let db = Storage::open(dir.path())?;
        let mut t = work();
        t.mode = mode;
        t.checkpoint.parent = "parent".into();
        t.checkpoint.calls = ceiling - 1;
        t.checkpoint.version = 1;
        db.begin(&t, "")?;
        let b = bridge::mock();
        let token = CancellationToken::new();
        let fake = Fake::with(vec![if mode == Mode::Dev {
            json!({"ok":true})
        } else {
            json!("Bilan limité")
        }]);
        let mut a = Agent::new(&fake, &mut t, &token, &db, &b, dir.path(), String::new())?;
        assert_eq!(a.remaining_calls(), 1);
        if mode == Mode::Dev {
            a.json(
                "Essai",
                "Tâche",
                fields(json!({"ok":{"type":"boolean"}})),
                120,
            )
            .await?;
        } else {
            a.work(&[]).await?;
            assert_eq!(a.turn.answer, "Bilan limité");
            assert!(!a.turn.checkpoint.composed);
        }
        assert_eq!(a.calls, 1);
        assert_eq!(db.turn(&a.turn.id)?.checkpoint.calls, ceiling);
        let mut next = Turn::new(t.thread.clone(), t.input.clone(), mode, t.model);
        next.thinking = true;
        next.checkpoint = t.checkpoint;
        next.checkpoint.parent = t.id;
        db.begin(&next, &t.thread)?;
        let mut resumed = Agent::new(&fake, &mut next, &token, &db, &b, dir.path(), String::new())?;
        assert_eq!(resumed.remaining_calls(), 0);
        assert!(resumed.compose("", true).await.is_err());
        assert_eq!(resumed.calls, 0);
    }
    Ok(())
}

#[tokio::test]
async fn json_ambigu_ou_inconnu_refuse_sans_rejouer() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Storage::open(dir.path())?;
    let mut t = work();
    db.begin(&t, "")?;
    let token = CancellationToken::new();
    let b = bridge::mock();
    let fake = Fake::with(vec![
        json!(r#"{"outil":"lire","args":{"ligne":9,"ligne":1}}"#),
        json!({"outil":"modifier","args":{"ligne":1}}),
        json!({"outil":"lire","args":{"ligne":1}}),
    ]);
    let mut a = Agent::new(&fake, &mut t, &token, &db, &b, dir.path(), String::new())?;
    let schema = fields(
        json!({"outil":{"type":"string","enum":["lire"]},"args":fields(json!({"ligne":{"type":"integer","minimum":1}}))}),
    );
    let err = a.json("Lecture", "Essai", schema, 120).await.unwrap_err();
    assert!(err.is::<IncompleteJson>() && err.to_string().contains("outil"));
    assert_eq!(a.calls, 2);
    assert!(a.turn.files.is_empty() && a.turn.sources.is_empty());
    assert_eq!(fake.0.lock().unwrap().len(), 1);
    Ok(())
}

#[tokio::test]
async fn working_une_preuve_par_objectif_et_contradiction() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Storage::open(dir.path())?;
    let mut t = work();
    t.input = "Compare les moteurs Blender Cycles et EEVEE et cite tes sources.".into();
    t.web = true;
    db.begin(&t, "")?;
    let token = CancellationToken::new();
    let b = bridge::mock();
    let fake = Fake::with(vec![
        json!({"objectifs":["Cycles","EEVEE"],"requete":"Blender Cycles"}),
        json!({"valides":[1,2],"acquis":"Cycles [1]","preuves":{"objectif_1":{"fait":"Cycles","sources":[1]},"objectif_2":{"fait":"EEVEE","sources":[]}},"rouvrir":[],"requete":"Blender EEVEE"}),
        json!({"valides":[1,2],"acquis":"Deux résultats différents, distinction des contextes.","preuves":{"objectif_1":{"fait":"Cycles","sources":[1]},"objectif_2":{"fait":"EEVEE","sources":[2]}},"rouvrir":[],"requete":""}),
        json!("Cycles est plus rapide ici [1]. EEVEE est plus rapide dans un autre test [2]."),
        json!({"corrections":[]}),
    ]);
    let mut a = Agent::new(&fake, &mut t, &token, &db, &b, dir.path(), String::new())?;
    a.fetch = Arc::new(|q, _| {
        Box::pin(async move {
            let mut s = source(q.clone());
            s.excerpt = if q.contains("EEVEE") {
                "EEVEE est plus rapide dans un autre test."
            } else {
                "Cycles est plus rapide ici."
            }
            .into();
            Ok(vec![s])
        })
    });
    a.work(&[]).await?;
    assert_eq!(a.turn.checkpoint.done, vec![true, true]);
    assert_eq!(a.turn.checkpoint.proofs, vec!["Cycles [1]", "EEVEE [2]"]);
    assert!(
        a.turn
            .steps
            .iter()
            .any(|label| label.contains("1/2 objectifs"))
    );
    assert!(
        a.turn
            .activity
            .iter()
            .any(|e| e.role == "Esclave 7 · Contradicteur")
    );
    assert!(a.turn.checkpoint.composed, "{}", a.turn.info);
    Ok(())
}

#[tokio::test]
async fn objectif_unique_ignore_le_chiffre_annexe_et_regroupe_les_lacunes() -> Result<()> {
    for confirmed in [true, false] {
        let dir = tempfile::tempdir()?;
        let db = Storage::open(dir.path())?;
        let mut t = work();
        t.input =
            "Recherche sur le web le nombre de caméras Blender Cycles, cite les sources.".into();
        t.web = true;
        db.begin(&t, "")?;
        let token = CancellationToken::new();
        let b = bridge::mock();
        let n = if confirmed { 5 } else { 9 };
        let report = json!({"valides":[1],"rouvrir":[],"acquis":"Chiffre historique 99 [1].",
            "preuves":{"objectif_1":{"fait":format!("Le relevé compte {n} caméras."),"sources":[1]}},"requete":""});
        // La première proposition dépasse le nombre d'objectifs. Le modèle
        // doit la réparer avant l'analyse du contenu de la preuve.
        let mut duplicate = report.clone();
        duplicate["valides"] = json!([1, 1, 1, 1]);
        let mut responses = vec![
            json!({"objectifs":["Nombre de caméras"],"requete":"Blender Cycles"}),
            duplicate,
            report.clone(),
        ];
        if !confirmed {
            responses.extend([report.clone(), report]);
        }
        responses.extend([json!("D'après le relevé [1]."), json!({"corrections":[]})]);
        let fake = Fake::with(responses);
        let mut a = Agent::new(&fake, &mut t, &token, &db, &b, dir.path(), String::new())?;
        a.fetch = Arc::new(|q, _| {
            Box::pin(async move {
                let mut s = source(q);
                s.excerpt = "Le relevé compte cinq caméras.".into();
                Ok(vec![s])
            })
        });
        tokio::time::timeout(Duration::from_secs(8), a.work(&[])).await??;
        assert_eq!(a.turn.checkpoint.composed, confirmed, "{}", a.turn.info);
        assert_eq!(a.turn.answer.contains("5 caméras"), confirmed);
        assert!(!a.turn.answer.contains("99") && !a.turn.answer.contains("9 caméras"));
        if !confirmed {
            assert_eq!(
                a.turn.info.matches("justification à compléter").count(),
                1,
                "{}",
                a.turn.info
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn working_relecture_conserve_la_mesure_dans_la_reponse_et_les_exports() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Storage::open(dir.path())?;
    let mut t = work();
    t.input =
        "Quelle distance sépare les caméras de la scène témoin Blender Cycles ? Cite tes sources."
            .into();
    t.web = true;
    db.begin(&t, "")?;
    let token = CancellationToken::new();
    let mut b = bridge::mock();
    b.emit = Arc::new(|e| assert_ne!(e["type"], "permission"));
    let fake = Fake::with(vec![
        json!({"objectifs":["Distance des caméras","Origine de la mesure"],"requete":"Blender Cycles"}),
        json!({"valides":[1,2],"acquis":"Les caméras sont distantes de 47 mètres [1].","preuves":{
            "objectif_1":{"fait":"Les caméras sont distantes de 47 mètres","sources":[1]},
            "objectif_2":{"fait":"La mesure provient du relevé de terrain","sources":[2]}
        },"rouvrir":[],"requete":""}),
        json!(
            "# Scène témoin\n\nLes caméras sont distantes de 47 mètres [1].\n\nLa mesure provient du relevé de terrain [1] [2]."
        ),
        json!({"corrections":[{"extrait":"Les caméras sont distantes de 47 mètres [1].","remplacement":""}]}),
    ]);
    let mut a = Agent::new(&fake, &mut t, &token, &db, &b, dir.path(), String::new())?;
    a.fetch = Arc::new(|q, _| {
        Box::pin(async move {
            let mut mesure = source(q);
            mesure.excerpt = "Les caméras sont distantes de 47 mètres.".into();
            let mut origine = source("Relevé de terrain".into());
            origine.excerpt = "La mesure provient du relevé de terrain.".into();
            Ok(vec![mesure, origine])
        })
    });
    tokio::time::timeout(Duration::from_secs(8), a.work(&[Format::Md, Format::Html])).await??;
    // Les numéros restent aussi sur la seconde phrase. Leur présence seule ne suffit pas.
    assert!(a.turn.checkpoint.composed, "{}", a.turn.info);
    assert!(a.turn.answer.contains("47 mètres [1]"), "{}", a.turn.answer);
    for kind in ["md", "html"] {
        let file = a
            .turn
            .files
            .iter()
            .find(|f| f.kind == kind)
            .context("Export absent")?;
        reports::verify(dir.path(), file)?;
        let body = std::fs::read_to_string(dir.path().join(&file.path))?;
        assert!(body.contains("47 mètres [1]"), "Mesure absente en {kind}");
    }
    Ok(())
}

#[tokio::test]
async fn chat_reste_direct_et_signale_les_citations_manquantes() -> Result<()> {
    for thinking in [false, true] {
        let dir = tempfile::tempdir()?;
        let db = Storage::open(dir.path())?;
        let mut t = work();
        t.mode = Mode::Chat;
        t.thinking = thinking;
        t.web = true;
        t.input = "Compare les moteurs Blender et cite tes sources.".into();
        db.begin(&t, "")?;
        let b = bridge::mock();
        let token = CancellationToken::new();
        let fake = Fake::with(vec![
            json!({"requete":"Blender Cycles"}),
            json!("Réponse sans attribution."),
        ]);
        let mut a = Agent::new(&fake, &mut t, &token, &db, &b, dir.path(), String::new())?;
        a.fetch = Arc::new(|q, _| Box::pin(async move { Ok(vec![source(q)]) }));
        a.chat().await?;
        assert_eq!(a.calls, 2);
        assert!(a.turn.info.contains("reliées"));
        assert!(a.turn.checkpoint.goals.is_empty() && a.turn.checkpoint.next_role.is_empty());
        assert!(a.turn.activity.iter().all(|e| e.role == "Issou.AI"));
    }
    Ok(())
}
