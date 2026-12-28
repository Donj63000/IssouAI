use super::*;
use crate::{
    bridge,
    model::{self, Model},
    runtime::Engine,
    storage::Mode,
};
use std::sync::Arc;

#[test]
fn refuser_code_et_bornes() {
    let mut a = Action {
        kind: "move".into(),
        label: "Tour".into(),
        target: 1,
        values: vec![0., 1., 0.],
    };
    let targets = [json!({"name":"A","type":"MESH"})];
    let valid = |a: &Action| actions::validate(std::slice::from_ref(a), &targets, false).is_ok();
    assert!(valid(&a));
    assert!(actions::validate(&[a.clone()], &targets, true).is_err());
    a.target = 2;
    assert!(!valid(&a));
    a.target = 1;
    a.kind = "exec".into();
    assert!(!valid(&a));
    a.kind = "tint".into();
    assert!(!valid(&a));
    a.kind = "scale".into();
    assert!(!valid(&a));
    a.kind = "box".into();
    a.target = 0;
    for n in 0..=8 {
        a.values = vec![0.4; n];
        assert!(!valid(&a))
    }
    a.values = vec![1.; 9];
    assert!(valid(&a));
    a.values[8] = 1.01;
    assert!(!valid(&a));
    a.values[8] = 0.;
    a.values[3] = 0.;
    assert!(!valid(&a));
    a.values[3] = 2.;
    a.values[1] = f64::NAN;
    assert!(!valid(&a));
    a.values[1] = 1.;
    a.label = "../copie".into();
    assert!(!valid(&a));
    a.label.clear();
    assert!(actions::validate(&vec![a.clone(); 49], &targets, false).is_err());
    assert!(actions::validate(&[a, Action::file("import_glb")], &targets, false).is_err());
    assert!(actions::validate(&[Action::file("export_glb")], &[], false).is_err());
    assert!(
        serde_json::from_value::<Action>(
            json!({"kind":"box","target":0,"values":[],"label":"","python":"return"})
        )
        .is_err()
    )
}

#[tokio::test]
#[ignore = "Vrai Qwen local et cycle de rendu Blender"]
async fn creation_reelle() -> Result<()> {
    let base = std::env::current_dir()?.join("target/test-scene");
    fs::create_dir_all(&base)?;
    let dir = tempfile::tempdir_in(&base)?;
    let root = dir.path();
    let db = Storage::open(root)?;
    let mut t=Turn::new("".into(),"Dans une nouvelle scène Blender, fabrique une petite tour de guet en bois. Elle doit avoir quatre piliers de 3 m, une plateforme à 3 m, un toit rouge et une lanterne. Garde des proportions cohérentes et limite-toi à 14 objets.".into(),Mode::Dev,Model::Small);
    db.begin(&t, "")?;
    let hub = Hub::default();
    let choice = Choice {
        connection: "atelier".into(),
        ..Default::default()
    };
    hub.check(root, &choice)?;
    let token = CancellationToken::new();
    let mut b = bridge::mock();
    b.emit = Arc::new(|v| {
        if v["type"] == "step" {
            println!("{}", v["label"])
        }
    });
    let mut engine = Engine::default();
    let server = engine
        .ready(
            &model::discover()?,
            8192,
            false,
            &token,
            Arc::new(|s| println!("{s}")),
        )
        .await?;
    let mut agent = Agent::new(server, &mut t, &token, &db, &b, root, "".into())?;
    hub.assist(&mut agent, &choice, &[]).await?;
    assert_eq!(agent.turn.files.len(), 3);
    let description = agent.turn.extra["checks"][0]["text"].as_str().unwrap();
    println!("{description}");
    assert!(description.lines().count() <= 14);
    assert!(
        description
            .lines()
            .filter(|l| l.contains(" / 3 m · RVB"))
            .count()
            >= 4,
        "Les montants de trois mètres sont absents."
    );
    for f in &agent.turn.files {
        assert!(policy::known_file(root, f)?.is_file());
    }
    println!("{}", agent.turn.answer);
    let rel = folder(agent.turn);
    let path = dir.keep().join(rel);
    println!("ISSOU_ATELIER_OK {}", path.display());
    Ok(())
}

#[tokio::test]
#[ignore = "Vrai Unreal Editor 5.9, projet de test jetable, hors écran"]
async fn liaison_unreal() -> Result<()> {
    use std::{
        os::windows::{io::AsHandle, process::CommandExt},
        process::Command,
        time::{Duration, Instant},
    };
    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
    let base = std::env::current_dir()?.join("target/essai-ue");
    fs::create_dir_all(base.join("Content"))?;
    fs::create_dir_all(base.join("Config"))?;
    let project = base.join("IssouLiaison.uproject");
    let empty = br#"{"FileVersion":3,"Category":"Test","EngineAssociation":"5.9"}"#;
    if !project.exists() {
        policy::write_new(&project, empty)?;
    }
    ensure!(fs::read(&project)? == empty, "Ce projet a été modifié.");
    let cfg = base.join("Config/DefaultEngine.ini");
    let expected = include_str!("../../tests/DefaultEngine.ini");
    if !cfg.exists() {
        policy::write_new(&cfg, expected.as_bytes())?;
    }
    ensure!(
        fs::read_to_string(&cfg)?
            .replace('\r', "")
            .starts_with(expected.replace('\r', "").trim()),
        "Autre configuration détectée."
    );
    let dir = tempfile::Builder::new()
        .prefix("Connexion à Issou ")
        .tempdir_in(&base)?;
    let root = dir.path().join("IssouAI");
    let db = Storage::open(&root)?;
    let hub = Hub::default();
    let exe = hub
        .editors
        .get(Editor::Unreal)?
        .with_file_name("UnrealEditor-Cmd.exe");
    let script = dir.path().join("demarrage.py");
    policy::write_new(&script, include_bytes!("../../tests/ue_ouverture.py"))?;
    let mut cmd = Command::new(exe);
    editors::configure_unreal(&mut cmd, &project, &script)?;
    let guard = platform::job(None, None)?;
    let mut child = cmd
        .env("ISSOU_BRIDGE_TEST", &base)
        .current_dir(&base)
        .creation_flags(CREATE_NO_WINDOW)
        .args([
            "-d3d11",
            "-sm5",
            "-RenderOffscreen",
            "-nosound",
            "-nosplash",
            "-nop4",
            "-unattended",
            "-NoLiveCoding",
            "-NoAnalytics",
            "-DDC=IssouTest",
            "-DDC-ForceMemoryCache",
            "-NoZenAutoLaunch",
            "-NoCrashDialog",
            "-NoRestoreOpenAssetTabs",
            "-NoSaveConfig",
            "-NoWelcome",
            "-NoRHIThread",
            "-NoAutoLoadLatestProject",
            "-NoAssetRegistryCache",
        ])
        .spawn()?;
    if let Err(e) = platform::attach(&guard, child.as_handle()) {
        let _ = child.kill();
        return Err(e);
    }
    let start = Instant::now();
    let poll = || tokio::time::sleep(Duration::from_millis(250));
    let meta = loop {
        if let Some(meta) = Session::list(&root).pop() {
            break meta;
        }
        ensure!(
            child.try_wait()?.is_none() && start.elapsed() < Duration::from_secs(110),
            "Connexion Unreal non disponible."
        );
        poll().await;
    };
    println!("Séance active · {meta}");
    let session = Session::open(&root, meta["id"].as_str().unwrap())?;
    let c = CancellationToken::new();
    let b = bridge::mock();
    let choice = Choice {
        connection: session.id.clone(),
        project: session.project.clone(),
        ..Default::default()
    };
    let state = inspect(&session, &c).await?;
    assert_eq!(selection(&state)?.len(), 3);
    let mut t = Turn::new(
        "".into(),
        "Éclairage de test".into(),
        Mode::Dev,
        Model::Small,
    );
    db.begin(&t, "")?;
    let actions = (1..=3)
        .map(|target| Action {
            kind: "energy".into(),
            label: String::new(),
            target,
            values: vec![1200. + 100. * target as f64],
        })
        .collect::<Vec<_>>();
    let p = Project {
        root: &root,
        bridge: &b,
        db: &db,
        cancel: &c,
    };
    let answer = async {
        let now = Instant::now();
        while now.elapsed() < Duration::from_secs(16) {
            if let Some(key) = b.pending_test() {
                b.resolve(&key, Some("ok".to_owned())).unwrap();
                return;
            }
            poll().await;
        }
    };
    let (a, _) = tokio::join!(
        p.propose(&mut t, &choice, &session, &state, &actions, &hub.editors),
        answer
    );
    a?;
    assert_eq!(t.extra["confirmed"], true);
    let after = inspect(&session, &c).await?;
    assert_eq!(after["selection"][2]["energy"], 1500.);
    session.call("close", json!({}), &c).await?;
    let end = Instant::now();
    while child.try_wait()?.is_none() {
        ensure!(
            end.elapsed() < Duration::from_secs(40),
            "Fermeture de l’éditeur trop longue."
        );
        poll().await
    }
    assert_eq!(fs::read_to_string(dir.path().join("confirme.txt"))?, "OK");
    println!("ISSOU_LIAISON_UNREAL_OK");
    Ok(())
}

#[tokio::test]
#[ignore = "Blender installé, vraie liaison locale"]
async fn liaison_blender() -> Result<()> {
    use std::process::Stdio;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
    let base = std::env::current_dir()?.join("target/test-scene");
    fs::create_dir_all(&base)?;
    let dir = tempfile::tempdir_in(&base)?;
    let root = dir.path();
    let db = Storage::open(root)?;
    let hub = Hub::default();
    let mut child = tokio::process::Command::new(hub.editors.get(Editor::Blender)?)
        .args([
            "--background",
            "--factory-startup",
            "--disable-autoexec",
            "--threads",
            "3",
            "--python-exit-code",
            "15",
            "--python",
        ])
        .arg(std::env::current_dir()?.join("tests/blender_canal.py"))
        .arg("--")
        .arg(root)
        .stdin(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .kill_on_drop(true)
        .spawn()?;
    let start = Instant::now();
    let sess = loop {
        if let Some(v) = Session::list(root).pop() {
            break v;
        }
        ensure!(
            child.try_wait()?.is_none() && start.elapsed() < Duration::from_secs(30),
            "Ouverture de Blender impossible."
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    let mut choice = Choice {
        connection: sess["id"].as_str().unwrap().into(),
        project: "Autre".to_owned(),
        operation: "inspect".to_owned(),
        ..Default::default()
    };
    assert!(hub.check(root, &choice).is_err());
    choice.project = sess["project"].as_str().unwrap().into();
    hub.check(root, &choice)?;
    let token = CancellationToken::new();
    let b = bridge::mock();
    let turn = |label: &str| Turn::new("".into(), label.into(), Mode::Dev, Model::Small);
    let mut t = turn("Lecture");
    db.begin(&t, "")?;
    hub.direct(root, &b, &db, &mut t, &choice, &token).await?;
    assert!(t.answer.contains("Cube étalon"), "{}", t.answer);
    let session = Session::open(root, &choice.connection)?;
    let answer = |allow: bool| {
        let responder = b.clone();
        let expire = Instant::now();
        async move {
            loop {
                if let Some(key) = responder.pending_test() {
                    responder
                        .resolve(&key, allow.then(|| "ok".to_owned()))
                        .unwrap();
                    return;
                }
                assert!(
                    expire.elapsed() < Duration::from_secs(18),
                    "Aucun aperçu reçu"
                );
                tokio::time::sleep(Duration::from_millis(50)).await
            }
        }
    };
    choice.operation = "export_glb".into();
    let mut export = turn("Export de la sélection");
    db.begin(&export, "")?;
    let (a, _) = tokio::join!(
        hub.direct(root, &b, &db, &mut export, &choice, &token),
        answer(true)
    );
    a?;
    assert_eq!(export.files.len(), 1);
    db.update(&export)?;
    choice.operation = "import_glb".into();
    choice.source_id = export.id.clone();
    let mut refuse = turn("Refus de l’import");
    db.begin(&refuse, "")?;
    let (a, _) = tokio::join!(
        hub.direct(root, &b, &db, &mut refuse, &choice, &token),
        answer(false)
    );
    a?;
    assert_eq!(inspect(&session, &token).await?["count"], 1);
    let mut import = turn("Réimportation");
    db.begin(&import, "")?;
    let (a, _) = tokio::join!(
        hub.direct(root, &b, &db, &mut import, &choice, &token),
        answer(true)
    );
    a?;
    assert!(import.answer.contains("Cube étalon"));
    assert_eq!(inspect(&session, &token).await?["count"], 2);
    session.call("close", json!({}), &token).await?;
    assert!(Session::list(root).is_empty());
    assert!(
        tokio::time::timeout(Duration::from_secs(10), child.wait())
            .await??
            .success()
    );
    Ok(())
}
