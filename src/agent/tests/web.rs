//! Je traverse le vrai parcours de l'agent avec des résultats reproductibles.
//! Aucun de ces tests ne dépend d'un site externe.
use super::*;

fn article(site: &str, version: &str, subject: &str) -> Source {
    Source {
        title: format!("{subject} {version}"),
        url: format!("https://{site}/guide/{version}"),
        read: true,
        provider: "test".into(),
        excerpt: format!("{subject} {version} : les archers gagnent 12 points de précision."),
    }
}

#[tokio::test]
async fn web_version_produit_menu_et_faits_retenus() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Storage::open(dir.path())?;
    let token = CancellationToken::new();
    let mut t = Turn::new(
        "".into(),
        "Explique les nouveautés de Rust 1.80".into(),
        Mode::Chat,
        model::Model::Small,
    );
    t.web = true;
    t.checkpoint.gm_trace = Some(Default::default());
    db.begin(&t, "")?;
    let mut bridge = bridge::mock();
    bridge.emit = Arc::new(|ev| {
        assert_ne!(ev["type"], "permission");
        if ev["type"] == "delta" {
            assert!(!ev["text"].as_str().unwrap().contains("150 g"));
        }
    });
    let valid = "Dans Rust 1.80, la farine pèse 120 g [1].";
    let fake = Fake::with(vec![
        json!({"requete":"Rust 1.80"}),
        json!(format!("{valid}\n\nLa farine pèse 150 g [1].\n\n")),
    ]);
    let mut a = Agent::new(
        &fake,
        &mut t,
        &token,
        &db,
        &bridge,
        dir.path(),
        String::new(),
    )?;
    a.fetch = Arc::new(|q, _| {
        assert_eq!(search::versions(&q), ["1.80"]);
        Box::pin(async move {
            let mut menu = article("example.edu", "1.80", "Rust");
            menu.excerpt = "Menu : Rust 1.80 […] Rust 1.81 améliore la précision.".into();
            let mut unrelated = article("example.fr", "1.80", "Rust");
            unrelated.excerpt = "Rust est intéressant. […] Python 1.80 change les tableaux.".into();
            let mut good = article("example.org", "1.80", "Rust");
            good.excerpt = "Rust 1.80 : Farine 120 g, sucre 150 g.".into();
            Ok(vec![
                article("rust.example.com", "1.80", "Trust"),
                article("other.example.org", "1.80", "Python"),
                menu,
                unrelated,
                good,
                article("example.net", "1.80", "Rust"),
            ])
        })
    });
    a.chat().await?;
    assert_eq!(a.turn.sources.len(), 2);
    assert_eq!(
        a.turn
            .checkpoint
            .gm_trace
            .as_ref()
            .unwrap()
            .missing_versions,
        0
    );
    assert_eq!(a.turn.answer, valid);
    assert_eq!(reports::citations(&a.turn.answer).len(), 1);
    Ok(())
}

#[tokio::test]
async fn deux_versions_recherches_distinctes_et_comparaison_partielle() -> Result<()> {
    for incomplete in [false, true] {
        let d = tempfile::tempdir()?;
        let db = Storage::open(d.path())?;
        let mut t = Turn::new(
            "".into(),
            "Compare les archers de Path of Exile 3.25.0 et 3.25.1".into(),
            Mode::Chat,
            model::Model::Small,
        );
        t.web = true;
        db.begin(&t, "")?;
        let response = "Les archers gagnent 12 points de précision en 3.25.0 [1]. Les archers gagnent 18 points de précision en 3.25.1 [2].";
        let fake = Fake::with(vec![json!({"requete":""}), json!(response)]);
        let b = bridge::mock();
        let c = CancellationToken::new();
        let mut a = Agent::new(&fake, &mut t, &c, &db, &b, d.path(), String::new())?;
        a.fetch = Arc::new(move |q, _| {
            Box::pin(async move {
                let versions = search::versions(&q);
                assert_eq!(versions.len(), 1, "{q}");
                if versions[0] == "3.25.0" {
                    return Ok(vec![article("example.org", "3.25.0", "Path of Exile")]);
                }
                assert_eq!(versions[0], "3.25.1");
                if incomplete {
                    return Ok(vec![]);
                }
                let mut s = article("example.net", "3.25.1", "Path of Exile");
                s.excerpt = s.excerpt.replace("12 points", "18 points");
                Ok(vec![s])
            })
        });
        a.chat().await?;
        assert!(
            a.turn.answer.contains("12 points"),
            "{} / {}",
            a.turn.answer,
            a.turn.info
        );
        assert_eq!(
            a.turn.answer.contains("18 points"),
            !incomplete,
            "{}",
            a.turn.answer
        );
        assert_eq!(a.turn.info.contains("Comparaison incomplète"), incomplete);
        if !incomplete {
            assert_eq!(a.turn.checkpoint.queries.len(), 2);
        }
    }
    Ok(())
}

#[tokio::test]
async fn demandes_successives_en_chat_et_dev_sans_validation() -> Result<()> {
    for mode in [Mode::Chat, Mode::Dev] {
        let d = tempfile::tempdir()?;
        let db = Storage::open(d.path())?;
        let mut thread = String::new();
        for (input, version, proposal) in [
            (
                "Quelles nouveautés pour Path of Exile 3.25.0 ?",
                "3.25.0",
                "Path of Exile 3.25.1 patch notes | Path of Exile guide",
            ),
            ("Et pour les archers ?", "3.25.0", "archers guide"),
            ("Et pour la version 3.24.0 ?", "3.24.0", "PoE 3.25.0"),
            ("Et sur la 3.26.0 ?", "3.26.0", "Path of Exile 3.25.0"),
        ] {
            let mut t = Turn::new(thread.clone(), input.into(), mode, model::Model::Small);
            t.web = true;
            db.begin(&t, &thread)?;
            thread = t.thread.clone();
            let fake = Fake::with(vec![
                json!({"requete":proposal}),
                json!(format!(
                    "Path of Exile {version} : les archers gagnent 12 points de précision [1].\n\nLe prix fictif est de 777 euros [1].\n\n"
                )),
            ]);
            let mut b = bridge::mock();
            b.emit = Arc::new(|ev| {
                assert_ne!(ev["type"], "permission");
                if ev["type"] == "delta" {
                    assert!(!ev["text"].as_str().unwrap().contains("777"));
                }
            });
            let c = CancellationToken::new();
            let mut a = Agent::new(&fake, &mut t, &c, &db, &b, d.path(), String::new())?;
            a.fetch = Arc::new(move |q, _| {
                let terms = q.to_lowercase();
                assert!(terms.contains("path") && terms.contains("exile"), "{q}");
                assert_eq!(search::versions(&q), [version], "{q}");
                Box::pin(async move {
                    Ok(vec![
                        article("example.net", "3.25.1", "Path of Exile"),
                        article("other.example.org", version, "Autre produit"),
                        article("example.org", version, "Path of Exile"),
                        article("example.com", version, "Path of Exile"),
                    ])
                })
            });
            if mode == Mode::Dev {
                crate::dev::develop(&mut a).await?
            } else {
                a.chat().await?
            }
            assert!(
                a.turn.answer.contains("12 points") && !a.turn.answer.contains("777"),
                "{} · {}",
                a.turn.answer,
                a.turn.info
            );
            assert_eq!(a.turn.sources.len(), 2, "{:?}", a.turn.sources);
            assert!(a.turn.files.is_empty() && !a.turn.checkpoint.queries.is_empty());
            a.turn.status = "partial".into();
            db.update(a.turn)?;
            let again = db.turn(&a.turn.id)?;
            assert_eq!(again.sources, a.turn.sources);
        }
    }
    Ok(())
}

#[tokio::test]
async fn controle_du_quota_et_des_recherches_vides() -> Result<()> {
    for quota in [true, false] {
        let d = tempfile::tempdir()?;
        let db = Storage::open(d.path())?;
        let mut t = Turn::new(
            "".into(),
            "Quelles sont les nouveautés de Python 3.13 ?".into(),
            Mode::Chat,
            model::Model::Small,
        );
        t.web = true;
        db.begin(&t, "")?;
        let fake = Fake::with(vec![
            json!({"requete":"Python documentation | Python guide"}),
            json!("Python 3.13 améliore les messages d’erreur [1]."),
        ]);
        let b = bridge::mock();
        let c = CancellationToken::new();
        let n = Arc::new(AtomicUsize::new(0));
        let sent = n.clone();
        let mut a = Agent::new(&fake, &mut t, &c, &db, &b, d.path(), String::new())?;
        a.fetch = Arc::new(move |q, _| {
            let i = sent.fetch_add(1, Ordering::SeqCst);
            assert!(q.contains("3.13"), "{q}");
            Box::pin(async move {
                if quota {
                    anyhow::bail!("Quota de recherche épuisé.")
                }
                if i == 0 {
                    return Ok(vec![]);
                }
                let mut s = article("python.org", "3.13", "Python");
                s.excerpt = "Python 3.13 améliore les messages d’erreur.".into();
                let mut other = s.clone();
                other.url = "https://example.net/python".into();
                Ok(vec![s, other])
            })
        });
        a.chat().await?;
        assert_eq!(n.load(Ordering::SeqCst), if quota { 1 } else { 2 });
        assert_eq!(
            a.turn.answer.contains("messages"),
            !quota,
            "{}",
            a.turn.answer
        );
        if quota {
            assert!(a.turn.info.contains("Quota") && a.turn.answer.contains("3.13"));
        }
        assert!(!db.turn(&a.turn.id)?.checkpoint.pending_query);
    }
    Ok(())
}

#[tokio::test]
async fn historique_sans_internet_reouvert_et_calcul_local() -> Result<()> {
    struct Calcul;
    impl Brain for Calcul {
        fn context(&self) -> u32 {
            8192
        }
        async fn generate(
            &self,
            prompt: &Prompt,
            _: &CancellationToken,
            mut send: impl FnMut(&str) + Send,
        ) -> Result<Answer> {
            let task = prompt.messages[1]["content"].as_str().unwrap();
            assert!(
                task.contains("75 bleus") && task.contains("enlève encore 8"),
                "{task}"
            );
            let text = format!("{} pions bleus", 75 - 8);
            send(&text);
            Ok(Answer {
                text,
                ..Default::default()
            })
        }
    }
    let dir = tempfile::tempdir()?;
    let cancel = CancellationToken::new();
    let bridge = bridge::mock();
    for prefix in ["Sans Internet, ", ""] {
        let db = Storage::open(dir.path())?;
        let lib = crate::knowledge::Library::new(dir.path(), db.clone());
        let mut first = Turn::new(
            "".into(),
            format!(
                "{prefix}je range 7 boîtes de 13 pions bleus et je donne 16 pions. Combien en reste-t-il et de quelle couleur ?"
            ),
            Mode::Chat,
            model::Model::Small,
        );
        first.web = true;
        db.begin(&first, "")?;
        assert!(!lib.prepare(&mut first, &cancel)?);
        first.answer = "75 bleus".into();
        first.status = "done".into();
        db.update(&first)?;
        drop(lib);
        drop(db);
        let db = Storage::open(dir.path())?;
        let lib = crate::knowledge::Library::new(dir.path(), db.clone());
        let mut next = Turn::new(
            first.thread.clone(),
            "J’en enlève encore 8. Combien m’en reste-t-il et de quelle couleur ?".into(),
            Mode::Chat,
            model::Model::Small,
        );
        next.web = true;
        db.begin(&next, &first.thread)?;
        assert!(!lib.prepare(&mut next, &cancel)?);
        let mut agent = Agent::new(
            &Calcul,
            &mut next,
            &cancel,
            &db,
            &bridge,
            dir.path(),
            String::new(),
        )?;
        agent.fetch = Arc::new(|_, _| panic!("Aucun appel réseau pour ce calcul."));
        agent.chat().await?;
        assert_eq!(agent.turn.answer, "67 pions bleus");
        assert!(agent.turn.checkpoint.queries.is_empty());
    }
    Ok(())
}

#[tokio::test]
#[ignore = "Serveur local 9B, deux réponses sur une base temporaire, sans recherche Internet"]
async fn historique_sans_internet_9b() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let cancel = CancellationToken::new();
    let bridge = bridge::mock();
    let model = model::discover()?;
    ensure!(model.model == model::Model::Small, "Sélectionner le 9B");
    let mut engine = Engine::default();
    let server = engine
        .ready_for(&model, 8192, 8192, false, &cancel, Arc::new(|_| {}))
        .await?;
    let mut thread = String::new();
    for (question, expected) in [
        (
            "Sans Internet, je range 7 boîtes de 13 pions bleus et je donne 16 pions. Combien en reste-t-il et de quelle couleur ? Réponds uniquement par le nombre de pions restants puis leur couleur.",
            75,
        ),
        (
            "J’en enlève encore 8. Combien m’en reste-t-il et de quelle couleur ? Appuie-toi uniquement sur notre échange. Réponse en trois mots.",
            67,
        ),
    ] {
        // Je ferme et rouvre le fil entre les deux questions sans transmettre
        // moi-même au second appel la réponse produite par le premier.
        let db = Storage::open(dir.path())?;
        let lib = crate::knowledge::Library::new(dir.path(), db.clone());
        let mut turn = Turn::new(thread.clone(), question.into(), Mode::Chat, model.model);
        turn.web = true;
        turn.checkpoint.preferences =
            Some(db.profiles(None)?.snapshot(model.model, turn.mode, false));
        db.begin(&turn, &thread)?;
        assert!(!lib.prepare(&mut turn, &cancel)?);
        assert!(turn.local_only && turn.memory.is_empty());
        let mut agent = Agent::new(
            &*server,
            &mut turn,
            &cancel,
            &db,
            &bridge,
            dir.path(),
            String::new(),
        )?;
        if !thread.is_empty() {
            let task = agent.task();
            assert!(task.contains("75") && task.contains("bleus"));
        }
        agent.fetch = Arc::new(|_, _| panic!("Aucun appel réseau pour ce calcul."));
        tokio::time::timeout(Duration::from_secs(90), agent.chat()).await??;
        assert!(turn.checkpoint.queries.is_empty() && turn.sources.is_empty());
        let answer = turn
            .answer
            .trim()
            .trim_matches(['*', '.', ' ', '\x60'])
            .to_lowercase();
        println!(
            "9B · échange hors ligne · {} · {} recherche",
            turn.answer,
            turn.checkpoint.queries.len()
        );
        assert!(
            answer == format!("{expected} bleus") || answer == format!("{expected} pions bleus"),
            "{answer}"
        );
        turn.status = "done".into();
        db.update(&turn)?;
        thread = turn.thread;
    }
    Ok(())
}

#[tokio::test]
async fn resume_du_txt_joint_et_recoupement_public_explicite() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Storage::open(dir.path())?;
    let lib = crate::knowledge::Library::new(dir.path(), db.clone());
    let token = CancellationToken::new();
    let bridge = bridge::mock();
    for (input, external) in [
        ("Résume le fichier joint", false),
        ("Résume ce fichier", false),
        (
            "Résume le fichier joint puis recoupe sur Internet les nouveautés de Python 3.13",
            true,
        ),
    ] {
        let mut t = Turn::new("".into(), input.into(), Mode::Chat, model::Model::Small);
        t.attachments.push("Privé.txt".into());
        t.web = true;
        db.begin(&t, "")?;
        assert!(!lib.prepare(&mut t, &token)?);
        let answer = "Python 3.13 améliore les performances [1].";
        let fake = Fake::with(if external {
            vec![
                json!({"requete":"Python 3.13 MarqueurInterne"}),
                json!(answer),
            ]
        } else {
            vec![json!("Résumé local du fichier.")]
        });
        let mut a = Agent::new(
            &fake,
            &mut t,
            &token,
            &db,
            &bridge,
            dir.path(),
            String::new(),
        )?;
        a.prepare_documents(vec![(
            "Privé.txt".into(),
            "MarqueurInterne. Python 3.13 améliore les performances.".into(),
        )])
        .await?;
        assert_eq!(a.web.required, external, "{input}");
        a.fetch = Arc::new(move |q, _| {
            assert!(
                external && q.contains("3.13") && q.to_lowercase().contains("python"),
                "{q}"
            );
            assert!(
                !q.contains("MarqueurInterne") && !q.contains("Privé"),
                "{q}"
            );
            Box::pin(async move {
                let mut page = article("python.org", "3.13", "Python");
                page.excerpt = "Python 3.13 améliore les performances.".into();
                Ok(vec![page])
            })
        });
        a.chat().await?;
        assert_eq!(!a.turn.checkpoint.queries.is_empty(), external);
        assert_eq!(
            a.turn.answer,
            if external {
                answer
            } else {
                "Résumé local du fichier."
            }
        );
    }
    Ok(())
}

#[tokio::test]
async fn trois_pieces_et_synthese_par_sections() -> Result<()> {
    for synthesis in [false, true] {
        let d = tempfile::tempdir()?;
        let db = Storage::open(d.path())?;
        let input = if synthesis {
            "Résume ces documents"
        } else {
            "Quels archers ont le bonus en version 3.25.0 dans mes documents ?"
        };
        let mut t = Turn::new("".into(), input.into(), Mode::Chat, model::Model::Small);
        db.begin(&t, "")?;
        let answers = (0..12)
            .map(|i| json!({"resume":format!("Section {i} contrôlée.")}))
            .collect();
        let fake = Fake::with(answers);
        let b = bridge::mock();
        let c = CancellationToken::new();
        let mut a = Agent::new(&fake, &mut t, &c, &db, &b, d.path(), String::new())?;
        let filler = "Annexe ordinaire du rapport.\n".repeat(220);
        let text = format!("{filler}Archers rouges 3.25.0 bonus 47.\n{filler}");
        a.prepare_documents(vec![
            ("a.txt".into(), filler.clone()),
            ("b.txt".into(), text),
            ("c.txt".into(), filler),
        ])
        .await?;
        let prompt = a.composition_task("Réponds précisément.", "", 4100)?;
        let narrow = a.task_for(1200);
        for name in ["a.txt", "b.txt", "c.txt"] {
            assert!(narrow.contains(name), "{name} manque après compression")
        }
        if !synthesis {
            assert!(
                narrow.contains("Archers rouges 3.25.0 bonus 47."),
                "{narrow}"
            );
        }
        for name in ["a.txt", "b.txt", "c.txt"] {
            assert!(prompt.contains(name), "{name} manque")
        }
        if synthesis {
            assert!(a.calls >= 3 && prompt.contains("Section 2"));
        } else {
            assert_eq!(a.calls, 0);
            assert!(
                prompt.contains("Archers rouges 3.25.0 bonus 47."),
                "{}",
                compact(&prompt, 400)
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn deux_passages_sur_la_meme_page_conservent_le_meme_indice() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Storage::open(dir.path())?;
    let mut t = work();
    t.web = true;
    db.begin(&t, "")?;
    let fake = Fake::with(vec![]);
    let stop = CancellationToken::new();
    let b = bridge::mock();
    let mut a = Agent::new(&fake, &mut t, &stop, &db, &b, dir.path(), String::new())?;
    a.fetch = Arc::new(move |q, _| {
        Box::pin(async move {
            let mut s = source("guide".into());
            s.excerpt = format!("Nouveau passage sur {q}");
            Ok(vec![s])
        })
    });
    assert_eq!(a.research("Blender Cycles").await?, 1);
    assert_eq!(a.research("Blender EEVEE").await?, 0);
    assert_eq!(a.turn.sources.len(), 1);
    let text = a.evidence();
    assert!(text.contains("Cycles") && text.contains("EEVEE") && !text.contains("[2]"));
    Ok(())
}

#[tokio::test]
async fn repondre_maintenant_working_une_recherche_et_un_rapport() -> Result<()> {
    struct Redacteur(Fake);
    impl Brain for Redacteur {
        fn context(&self) -> u32 {
            self.0.context()
        }
        async fn generate(
            &self,
            p: &Prompt,
            cancel: &CancellationToken,
            chunk: impl FnMut(&str) + Send,
        ) -> Result<Answer> {
            self.0.generate(p, cancel, chunk).await
        }
        async fn generate_observed(
            &self,
            p: &Prompt,
            cancel: &CancellationToken,
            chunk: impl FnMut(&str) + Send,
            mut phase: impl FnMut(bool) + Send,
        ) -> Result<Answer> {
            // Je laisse passer le plan et j'interromps uniquement la rédaction du rapport.
            if p.schema.is_none() && p.thinking {
                phase(true);
                assert!(cancel.is_cancelled());
                anyhow::bail!("Rédaction interrompue avant le premier fragment")
            }
            if p.schema.is_none() {
                assert!(!p.thinking && p.budget.is_none());
            }
            self.generate(p, cancel, chunk).await
        }
    }
    let dir = tempfile::tempdir()?;
    let db = Storage::open(dir.path())?;
    let mut t = work();
    t.web = true;
    db.begin(&t, "")?;
    let brain = Redacteur(Fake::with(vec![
        json!({"objectifs":["Comparer"],"requete":"Blender Cycles"}),
        json!({"valides":[1],"acquis":"Preuve","rouvrir":[],"requete":"",
            "preuves":{"objectif_1":{"fait":"Donnée","sources":[1,2]}}}),
        json!("Donnée [1] [2]."),
        json!({"corrections":[]}),
    ]));
    let queries = Arc::new(AtomicUsize::new(0));
    let before = queries.clone();
    let gate = crate::agent::AnswerNow::default();
    let click = gate.clone();
    let mut b = bridge::mock();
    b.emit = Arc::new(move |e| {
        if e["type"] == "activity" && e["canAnswerNow"] == true {
            assert_eq!(before.load(Ordering::SeqCst), 1);
            let last = e["activity"].as_array().unwrap().last().unwrap();
            assert!(last["role"].as_str().unwrap().ends_with("Rédacteur"));
            click
                .request(last["seq"].as_u64().unwrap() as usize)
                .unwrap();
        }
    });
    let token = CancellationToken::new();
    let mut a = Agent::new(&brain, &mut t, &token, &db, &b, dir.path(), String::new())?;
    a.answer_now = gate;
    let counter = queries.clone();
    a.fetch = Arc::new(move |q, _| {
        counter.fetch_add(1, Ordering::SeqCst);
        Box::pin(async move {
            let mut other = source(q.clone());
            other.url = "https://example.net/cycles".into();
            Ok(vec![source(q), other])
        })
    });
    a.work(&[Format::Md]).await?;
    assert!(a.answer_now.accepted() && !token.is_cancelled() && a.turn.multi_agent());
    assert_eq!(queries.load(Ordering::SeqCst), 1);
    assert_eq!(a.calls, 5);
    assert!(a.turn.checkpoint.composed, "{}", a.turn.info);
    assert_eq!(a.turn.files.len(), 1);
    let path = dir.path().join(&a.turn.files[0].path);
    assert_eq!(std::fs::read_dir(path.parent().unwrap())?.count(), 1);
    let report = std::fs::read_to_string(path)?;
    assert_eq!(report.matches("Donnée [1] [2].").count(), 1);
    assert_eq!(a.turn.sources.len(), 2);
    for source in &a.turn.sources {
        assert_eq!(report.matches(source.url.as_str()).count(), 1);
    }
    Ok(())
}

#[tokio::test]
async fn working_bref_conserve_la_preuve_chiffree_sans_redaction_repetee() -> Result<()> {
    mesure_du_phare(false).await
}

#[tokio::test]
async fn working_isole_la_mesure_en_cas_de_chiffres_repartis_sans_recherche_supplementaire()
-> Result<()> {
    mesure_du_phare(true).await
}

async fn mesure_du_phare(retry: bool) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Storage::open(dir.path())?;
    let mut t = work();
    t.input="Quelle est la hauteur du phare de Cordouan ? Réponds en moins de 100 mots avec des sources.".into();
    t.web = true;
    db.begin(&t, "")?;
    let mut responses = vec![json!({"objectifs":["Hauteur du phare"],"requete":"phare Cordouan"})];
    if retry {
        responses.push(json!({"valides":[1],"acquis":"Deux chiffres","rouvrir":[],"requete":"",
         "preuves":{"objectif_1":{"fait":"Le phare de Cordouan mesure 68 mètres grâce à une base de 8 mètres.","sources":[1,2]}}}));
    }
    responses.push(
        json!({"valides":[1],"acquis":"Hauteur vérifiée","rouvrir":[],"requete":"",
         "preuves":{"objectif_1":{"fait":"Le phare de Cordouan mesure 68 mètres.","sources":[1,2]}}}));
    let fake = Fake::with(responses);
    let stop = CancellationToken::new();
    let b = bridge::mock();
    let mut a = Agent::new(&fake, &mut t, &stop, &db, &b, dir.path(), String::new())?;
    a.fetch = Arc::new(move |_, _| {
        Box::pin(async move {
            Ok(["example.org", "example.net"]
                .iter()
                .map(|domain| Source {
                    title: "Phare de Cordouan".into(),
                    url: format!("https://{domain}/monument"),
                    read: true,
                    provider: "test".into(),
                    excerpt: "Le phare de Cordouan mesure 68 mètres. […] La base mesure 8 mètres."
                        .into(),
                })
                .collect())
        })
    });
    a.work(&[Format::Md, Format::Html]).await?;
    assert_eq!(a.calls, if retry { 3 } else { 2 });
    // La première requête a déjà fourni les deux sites.
    assert_eq!(a.turn.sources.len(), 2);
    assert_eq!(a.turn.checkpoint.queries.len(), 1);
    assert!(!a.turn.answer.contains("base"));
    assert!(a.turn.info.is_empty(), "{}", a.turn.info);
    assert!(
        a.turn
            .activity
            .iter()
            .any(|e| e.role.ends_with("Rédacteur"))
    );
    assert!(a.turn.answer.ends_with("[2]."), "{}", a.turn.answer);
    assert!(
        a.turn.checkpoint.composed
            && a.turn.answer.contains("68 mètres")
            && a.turn.answer.contains("[1]")
    );
    assert_eq!(a.turn.files.len(), 2);
    Ok(())
}

#[test]
fn classe_les_questions_et_preserve_les_actions_mixtes() {
    assert!(research::documentary(
        "Explique les nouveautés de Python 3.13"
    ));
    assert!(research::documentary("Et les conditions ?"));
    assert!(!research::documentary(
        "Vérifie la documentation puis corrige le programme"
    ));
    assert!(!research::documentary(
        "Crée un outil pour connaître la météo ?"
    ));
}

#[tokio::test]
async fn nom_de_version_requete_ciblee_et_titre_distingue() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Storage::open(dir.path())?;
    let token = CancellationToken::new();
    let b = bridge::mock();
    let mut t=Turn::new("".into(),"Quel est le nom anglais de la ligue introduite dans Path of Exile 3.25.0 ? Réponds en une phrase.".into(),Mode::Chat,model::Model::Small);
    t.web = true;
    db.begin(&t, "")?;
    let fake = Fake::with(vec![json!(
        "The league introduced in Path of Exile 3.25.0 is called the Settlers Challenge League [1]."
    )]);
    let mut a = Agent::new(&fake, &mut t, &token, &db, &b, dir.path(), String::new())?;
    a.fetch = Arc::new(move |q, _| {
        assert_eq!(search::versions(&q), ["3.25.0"]);
        assert!(!q.contains("date") && !q.contains("2026"));
        Box::pin(async move {
            Ok(["example.org","example.net"].iter().map(|domain|Source{
                title:"Path of Exile 3.25.0".into(),url:format!("https://{domain}/patch"),
                excerpt:"Path of Exile 3.25.0 - Path of Exile: Settlers of Kalguur The Settlers Challenge League New Features".into(),
                read:true,provider:"test".into()
            }).collect())
        })
    });
    a.chat().await?;
    assert_eq!(a.calls, 1);
    assert!(
        a.turn
            .checkpoint
            .queries
            .iter()
            .any(|q| q.contains("league")),
        "{:?}",
        a.turn.checkpoint.queries
    );
    assert!(
        a.turn.answer.contains("Settlers of Kalguur")
            && a.turn.answer.contains("Settlers Challenge League")
            && a.turn.answer.contains("[1]"),
        "{}",
        a.turn.answer
    );
    Ok(())
}
