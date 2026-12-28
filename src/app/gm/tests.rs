use super::*;

use crate::app::tests::etat_test;
type Events = Arc<Mutex<Vec<Value>>>;
fn setup() -> Result<(tempfile::TempDir, App, Events)> {
    let dir = tempfile::tempdir_in("target")?;
    let mut state = etat_test(dir.path())?;
    let events: Events = Default::default();
    let writes = events.clone();
    Arc::get_mut(&mut state).unwrap().bridge.emit =
        Arc::new(move |e| writes.lock().unwrap().push(e));
    let app = App(state);
    app.receive(json!({"action":"ready"}))?;
    Ok((dir, app, events))
}
fn enable(app: &App, gm: bool) -> Result<()> {
    let mut prefs = app.0.db.settings()?;
    prefs.gm = gm;
    app.receive(json!({"action":"prefs","gmToggle":true,"prefs":prefs}))
}
async fn command(app: &App, events: &Events, op: &str, mut args: Value) -> Result<Value> {
    let id = platform::id();
    args["action"] = json!("gm");
    args["op"] = json!(op);
    args["request"] = json!(id);
    app.receive(args)?;
    tokio::time::timeout(Duration::from_secs(600), async {
        loop {
            if let Some(evt) = events
                .lock()
                .unwrap()
                .iter()
                .find(|e| e["request"] == id && e["status"] != "progress")
                .cloned()
            {
                ensure!(evt["status"] == "ok", "{op} · {}", evt["error"]);
                return Ok(evt["data"].clone());
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await?
}

#[tokio::test]
async fn export_diagnostic_filtre_et_sans_ecrasement() -> Result<()> {
    let (dir, app, events) = setup()?;
    enable(&app, true)?;
    let dest = dir.path().join("rapport.json");
    let bytes = gm_engine::Diagnostic::new(false).report(Model::Large)?;
    let cancel = CancellationToken::new();
    cancel.cancel();
    assert!(maintenance::save_export(&dest, bytes.as_bytes(), &cancel).is_err());
    assert!(!dest.exists());
    let active = CancellationToken::new();
    maintenance::save_export(&dest, bytes.as_bytes(), &active)?;
    assert!(maintenance::save_export(&dest, b"autre", &active).is_err());
    assert_eq!(std::fs::read_to_string(&dest)?, bytes);
    assert!(maintenance::save_export(&dest.join("interdit.json"), b"{}", &active).is_err());
    let old = command(&app, &events, "support", json!({})).await?;
    let new = command(&app, &events, "support", json!({})).await?;
    assert!(
        command(
            &app,
            &events,
            "exportSupport",
            json!({"token":old["token"]})
        )
        .await
        .is_err()
    );
    enable(&app, false)?;
    assert!(
        command(
            &app,
            &events,
            "exportSupport",
            json!({"token":new["token"]})
        )
        .await
        .is_err()
    );
    Ok(())
}

#[tokio::test]
async fn activation_migration_echec_et_annulation_ciblee() -> Result<()> {
    let (dir, app, events) = setup()?;
    app.0.db.connect()?.execute(
        "INSERT OR REPLACE INTO config VALUES ('settings','{\"web\":true}')",
        [],
    )?;
    assert!(command(&app, &events, "state", json!({})).await.is_err());
    enable(&app, true)?;
    assert!(Storage::open(dir.path())?.settings()?.gm);
    assert!(
        command(&app, &events, "terminal", json!({"cmd":"inconnu"}))
            .await
            .is_err()
    );
    let token = app.0.reserve("discussion", "")?;
    assert!(command(&app, &events, "preload", json!({})).await.is_err());
    assert!(
        command(&app, &events, "cancel", json!({"target":"discussion"}))
            .await
            .is_err()
    );
    enable(&app, false)?;
    assert!(!token.is_cancelled());
    app.0.release("discussion");
    enable(&app, true)?;
    let token = app.0.reserve("gm:essai", "")?;
    assert!(
        command(&app, &events, "cancel", json!({"target":"autre"}))
            .await
            .is_err()
    );
    assert!(!token.is_cancelled());
    command(&app, &events, "cancel", json!({"target":"essai"})).await?;
    assert!(token.is_cancelled());
    assert!(app.0.idle().is_err());
    app.0.release("gm:essai");
    let other = app.0.reserve("gm:autre", "")?;
    enable(&app, false)?;
    assert!(other.is_cancelled());
    assert!(!Storage::open(dir.path())?.settings()?.gm);
    app.0.db.connect()?.execute_batch("CREATE TRIGGER panne BEFORE INSERT ON config WHEN NEW.key='settings' BEGIN SELECT RAISE(ABORT,'disque plein'); END;")?;
    enable(&app, true)?;
    let last = events.lock().unwrap().last().unwrap().clone();
    assert!(last["type"] == "gmEnabled" && last["enabled"] == false && last["error"].is_string());
    assert!(!app.0.db.settings()?.gm);
    Ok(())
}

#[tokio::test]
async fn commandes_4b_preservent_les_autres_modeles() -> Result<()> {
    let (_dir, app, events) = setup()?;
    enable(&app, true)?;
    let before = app.0.db.gm_snapshot()?;
    let state = command(&app, &events, "state", json!({"model":"light"})).await?;
    assert_eq!(state["initial"]["model"], "light");
    assert_eq!(
        state["reserveAutoMib"],
        crate::preferences::Tuning::default().reserve(Model::Light)
    );
    assert!(
        state["models"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["key"] == "light")
    );
    let mut tuning = state["tuning"].clone();
    tuning["threads"] = json!(3);
    let request = json!({"model":"light","revision":before.revision(),"tuning":tuning,"limits":state["limits"]});
    let saved = command(&app, &events, "save", request).await?;
    assert_eq!(saved["tuning"], tuning);
    assert_eq!(saved["history"][0]["model"], "light");
    let after = app.0.db.gm_snapshot()?;
    for model in [Model::Small, Model::Large] {
        assert_eq!(after.share(model, "")?, before.share(model, "")?);
        assert_eq!(
            after.view(model)["modelRevision"],
            before.view(model)["modelRevision"]
        );
    }
    Ok(())
}

#[tokio::test]
async fn commandes_revision_doublon_journal_et_lecture_sans_relance() -> Result<()> {
    let (_dir, app, events) = setup()?;
    enable(&app, true)?;
    let before = command(&app, &events, "state", json!({"model":"large"})).await?;
    let mut tuning = before["tuning"].clone();
    tuning["temperature"] = json!(0.7);
    let request = json!({"model":"large","revision":0,"tuning":tuning,"limits":before["limits"]});
    let after = command(&app, &events, "save", request.clone()).await?;
    assert_eq!(after["revision"], 1);
    assert!(command(&app, &events, "save", request).await.is_err());
    let old = json!({"action":"profiles","profiles":Profiles::default(),"revision":0});
    assert!(app.receive(old).is_err());
    let first = app.0.db.gm_snapshot()?;
    let mut t = Turn::new("".into(), "CONFIDENTIEL".into(), Mode::Work, Model::Large);
    t.status = "partial".into();
    t.checkpoint.initial = "CONFIDENTIEL".into();
    t.answer = "CONFIDENTIEL".into();
    t.checkpoint.gm_revision = Some(1);
    app.0.db.begin(&t, "")?;
    let inspected = command(
        &app,
        &events,
        "inspect",
        json!({"thread":t.thread,"turn":t.id}),
    )
    .await?;
    assert_eq!(inspected["status"], "partial");
    assert_eq!(inspected["detailed"], false);
    assert!(!inspected.to_string().contains("CONFIDENTIEL"));
    assert!(
        command(
            &app,
            &events,
            "inspect",
            json!({"thread":platform::id(),"turn":t.id})
        )
        .await
        .is_err()
    );
    assert_eq!(app.0.db.history(&t.thread, 100)?.len(), 1);
    assert_eq!(first, app.0.db.gm_snapshot()?);
    let dedup = json!({"action":"gm","request":"unique","op":"logs"});
    app.receive(dedup.clone())?;
    app.receive(dedup)?;
    let db = app.0.db.connect()?;
    db.execute(
        "INSERT INTO gm_events VALUES(0,'save','error',42,'0.2.0')",
        [],
    )?;
    db.execute(
        "INSERT INTO gm_events VALUES(?1,'CONFIDENTIEL','ok',43,'0.2.0')",
        [crate::gm::now()],
    )?;
    let report = command(&app, &events, "support", json!({})).await?;
    let report = report["report"].as_str().unwrap();
    assert!(
        report.contains("save")
            && !report.contains("CONFIDENTIEL")
            && !report.contains("\"stamp\": 0")
    );
    assert!(
        command(&app, &events, "exportSupport", json!({"token":"faux"}))
            .await
            .is_err()
    );
    assert_eq!(
        events
            .lock()
            .unwrap()
            .iter()
            .filter(|e| e["request"] == "unique")
            .count(),
        1
    );
    Ok(())
}

#[tokio::test]
async fn aucune_preparation_automatique_et_journal_borne() -> Result<()> {
    let (_dir, app, events) = setup()?;
    enable(&app, true)?;
    let before = app.0.db.gm_snapshot()?;
    assert!(
        command(
            &app,
            &events,
            "try",
            json!({"revision":0,"model":"large","tuning":before.profiles.large})
        )
        .await
        .is_err()
    );
    assert!(app.0.idle().is_ok());
    assert_eq!(before, app.0.db.gm_snapshot()?);
    app.0.db.connect()?.execute_batch("WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<510) INSERT INTO gm_events SELECT unixepoch(),'save','ok',i,'0.2.0' FROM n")?;
    let logs = app.0.gm_logs()?;
    assert_eq!(logs.len(), 500);
    assert_eq!(logs[0]["ms"], 510);
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
#[ignore = "Mesure avec le moteur Windows et les poids réels du 9B"]
async fn gm_reel_9b_essai_et_comparaison_sans_changer_le_profil() -> Result<()> {
    let (_dir, mut app, events) = setup()?;
    let path = model::discover()?;
    ensure!(path.model == Model::Small && path.present(), "9B absent");
    Arc::get_mut(&mut app.0).unwrap().default = path;
    enable(&app, true)?;
    let before = app.0.db.gm_snapshot()?;
    let basic = json!({"model":"small","revision":0});
    for op in [
        "installation",
        "python",
        "cards",
        "verify",
        "preload",
        "metrics",
    ] {
        let data = command(&app, &events, op, basic.clone()).await?;
        println!("{op} {data}");
    }
    let mut test = basic.clone();
    test["tuning"] = json!(before.profiles.small);
    test["tuning"]["topK"] = json!(42);
    let result = command(&app, &events, "try", test.clone()).await?;
    println!("essai {result}");
    assert_eq!(result["valid"], true);
    let report = command(&app, &events, "compare", test).await?;
    println!("rapport {report}");
    assert_eq!(report["baseline"]["topK"], before.profiles.small.top_k);
    assert_eq!(report["candidate"]["topK"], 42);
    let optimized = command(&app, &events, "optimize", basic.clone()).await?;
    println!("optimisation {optimized}");
    let qualification = command(&app, &events, "qualify", basic.clone()).await?;
    assert_eq!(qualification["cancelled"], true);
    println!("qualification {qualification}");
    let diag = &qualification["diagnostic"];
    assert_eq!(diag["profileUnchanged"], true);
    assert_eq!(diag["restoration"], "restaure");
    assert_eq!(diag["levels"].as_array().unwrap().len(), 7);
    assert!(diag["checks"].as_array().unwrap().len() >= 8);
    let bytes = qualification["preview"]["report"]
        .as_str()
        .unwrap()
        .as_bytes();
    let dest = _dir.path().join("bilan.json");
    maintenance::save_export(&dest, bytes, &CancellationToken::new())?;
    let doc: Value = serde_json::from_slice(&std::fs::read(dest)?)?;
    assert_eq!(doc["diagnostic"], *diag);
    assert!(doc.get("pid").is_none());
    let restored = app
        .0
        .engine
        .lock()
        .await
        .active()
        .context("Moteur non restauré")?;
    assert_eq!(restored.1, before.profiles.small);
    command(&app, &events, "unload", basic).await?;
    assert!(app.0.engine.lock().await.active().is_none());
    assert_eq!(app.0.db.gm_snapshot()?, before);
    Ok(())
}

#[tokio::test]
#[ignore = "Teste la commande Internet GM sur la question publique d’une version de Path of Exile 2"]
async fn gm_web_public_version_et_arret_explique() -> Result<()> {
    let (_dir, app, events) = setup()?;
    enable(&app, true)?;
    let mut prefs = app.0.db.settings()?;
    prefs.web = false;
    app.0.db.save_settings(&prefs)?;
    assert!(
        command(&app, &events, "webTest", json!({"text":"poe"}))
            .await
            .is_err()
    );
    prefs.web = true;
    app.0.db.save_settings(&prefs)?;
    let r = command(&app, &events, "webTest", json!({"text":"poe"})).await?;
    println!("essai Web GM {r}");
    assert_eq!(r["queries"], 1);
    assert_eq!(
        r["sources"].as_u64().unwrap(),
        r["pages"].as_u64().unwrap() + r["snippets"].as_u64().unwrap()
    );
    assert!(r["sources"] != 0 || !r["stop"].as_str().unwrap().is_empty());
    assert!(
        !events
            .lock()
            .unwrap()
            .iter()
            .any(|e| e["type"] == "permission")
    );
    Ok(())
}

#[tokio::test]
async fn diagnostic_annule_ne_charge_rien_et_conserve_le_profil() -> Result<()> {
    let (dir, app, _events) = setup()?;
    enable(&app, true)?;
    let snapshot = app.0.db.gm_snapshot()?;
    let path = ModelPath::at(dir.path(), Model::Large);
    let cancel = CancellationToken::new();
    cancel.cancel();
    let mut engine = app.0.engine.lock().await;
    let data = app
        .0
        .qualify_model(&mut engine, &path, &snapshot, &cancel, Arc::new(|_| {}))
        .await?;
    assert_eq!(data["diagnostic"]["status"], "annule");
    assert_eq!(data["diagnostic"]["profileUnchanged"], true);
    assert_eq!(data["diagnostic"]["restoration"], "decharge");
    assert!(
        !data["preview"]["report"]
            .as_str()
            .unwrap()
            .contains(dir.path().file_name().unwrap().to_str().unwrap())
    );
    assert!(engine.active().is_none());
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
#[ignore = "Parcours GM seul, paliers et réflexion du vrai 9B sur un profil jetable"]
async fn diagnostic_paliers_9b() -> Result<()> {
    let (dir, mut app, events) = setup()?;
    let path = model::discover()?;
    ensure!(path.model == Model::Small && path.present(), "9B absent");
    Arc::get_mut(&mut app.0).unwrap().default = path.clone();
    enable(&app, true)?;
    let before = app.0.db.gm_snapshot()?;
    let data = command(
        &app,
        &events,
        "qualify",
        json!({"model":"small","revision":0}),
    )
    .await?;
    let report = data["preview"]["report"]
        .as_str()
        .context("Aperçu absent")?;
    let dest = dir.path().join("bilan.json");
    maintenance::save_export(&dest, report.as_bytes(), &CancellationToken::new())?;
    assert_eq!(std::fs::read_to_string(dest)?, report);
    let parsed: Value = serde_json::from_str(report)?;
    println!("bilan {parsed}");
    let diag = &parsed["diagnostic"];
    assert_eq!(diag["profileUnchanged"], true);
    assert_eq!(diag["restoration"], "decharge");
    assert!(diag["checks"].as_array().unwrap().len() >= 8);
    assert_eq!(diag["levels"][0]["state"], "valide");
    assert_eq!(app.0.db.gm_snapshot()?, before);
    let mut engine = app.0.engine.lock().await;
    assert!(engine.active().is_none());
    let cancel = CancellationToken::new();
    let server = engine
        .ready_for_tuning(
            &path,
            &before.profiles.small,
            8192,
            &cancel,
            Arc::new(|_| {}),
        )
        .await?;
    // Je provoque une sortie longue pour mesurer la part réellement visible.
    // Les jetons de réflexion absents du flux restent inconnus.
    for budget in [0, 128] {
        let mut p = crate::runtime::Prompt::text(
            "Tu réponds en français.",
            "Écris les nombres de un à cent en lettres, séparés par des virgules.",
        );
        p.max_tokens = 64 + budget;
        p.thinking = budget > 0;
        p.budget = Some(budget);
        let a = server.ask(&p, &cancel, |_| {}).await?;
        let visible = server.visible_tokens(&a.text, &cancel).await;
        println!(
            "budget {budget} · visibles {visible:?} · réflexion {:?} · total {:?} · tronqué {}",
            a.reasoning_tokens, a.measured_tokens, a.truncated
        );
        assert!(visible.is_some_and(|n| n > 0));
        assert!(
            a.measured_tokens
                .is_none_or(|n| n <= u64::from(p.max_tokens))
        );
    }
    engine.unload_checked()?;
    Ok(())
}
