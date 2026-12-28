//! Les épreuves utilisent l'entrée du logiciel et un vrai stockage. Je sépare
//! entièrement ces données du profil utilisateur et du projet de développement.
use super::*;
use crate::{storage::Mode, workspace::Project};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
fn profile() -> Result<(tempfile::TempDir, PathBuf, PathBuf)> {
    let base = std::env::current_dir()?.join("target");
    let temp = tempfile::tempdir_in(base)?;
    let dir = temp.path().join("Projet témoin");
    let data = temp.path().join("Profil");
    fs::create_dir(&dir)?;
    fs::create_dir(&data)?;
    Ok((temp, dir, data))
}
#[test]
fn editeur_rouvre_et_refuse_les_versions_perimees() -> Result<()> {
    let (_tmp, dir, data) = profile()?;
    let p = Project::open(&data, &dir)?;
    let s = tests::etat_test(&data)?;
    s.db.bind_project("", &p.id)?;
    let op = |v: Value| {
        let mut result = json!({});
        s.project_op(&v, &mut result).map(|_| result)
    };
    let saved = op(
        json!({"op":"save","project":p.id,"path":"lib/calcul.rs","content":"// brouillon","revision":""}),
    )?;
    assert_eq!(saved["content"], "// brouillon");
    assert!(saved["patch"].as_str().unwrap().contains("brouillon"));
    let mut t = Turn::new("".into(), "Essai".into(), Mode::Dev, Model::Small);
    t.checkpoint.project = p.id.clone();
    s.db.begin(&t, "")?;
    let reloaded = Storage::open(&data)?;
    assert_eq!(reloaded.project(&t.thread)?, p.id);
    assert_eq!(pack(&t)["project"], p.id);
    fs::write(dir.join("lib/calcul.rs"), "// nouvelle version")?;
    assert!(op(json!({"op":"save","project":p.id,"path":"lib/calcul.rs","content":"// ancienne","revision":saved["revision"]})).is_err());
    assert_eq!(
        fs::read_to_string(dir.join("lib/calcul.rs"))?,
        "// nouvelle version"
    );
    assert!(op(json!({"op":"read","project":platform::id(),"path":"lib/calcul.rs"})).is_err());
    assert!(
        op(json!({"op":"read","project":p.id,"thread":platform::id(),"path":"lib/calcul.rs"}))
            .is_err()
    );
    s.db.manage(&t.thread, "delete", "")?;
    assert_eq!(s.db.project(&t.thread)?, "");
    Ok(())
}
fn live(data: &Path, interrupt: bool) -> Result<Arc<State>> {
    let mut state = tests::etat_test(data)?;
    let mp = model::discover()?;
    ensure!(
        mp.model == Model::Small && mp.present(),
        "Le 9B local est nécessaire."
    );
    Arc::get_mut(&mut state).unwrap().default = mp;

    let cell = Arc::new(std::sync::OnceLock::<std::sync::Weak<State>>::new());
    let slot = cell.clone();
    let armed = AtomicBool::new(interrupt);
    Arc::get_mut(&mut state).unwrap().bridge.emit = Arc::new(move |e| {
        if e["type"] == "status" || e["type"] == "step" {
            println!("{}", e["label"]);
        }
        if e["type"] == "workspace" && e["output"].is_string() {
            println!(
                "{}",
                crate::agent::compact(e["output"].as_str().unwrap(), 2300)
            );
        }
        if e["type"] == "permission" {
            if let Some(s) = slot.get().and_then(|r| r.upgrade()) {
                let _ = s.bridge.resolve(e["key"].as_str().unwrap(), None);
            }
        }
        if e["type"] == "step"
            && e["label"]
                .as_str()
                .unwrap_or("")
                .starts_with("Vérification du patch")
            && armed.swap(false, Ordering::AcqRel)
        {
            if let Some(s) = slot.get().and_then(|r| r.upgrade()) {
                s.cancel(None);
            }
        }
    });

    cell.set(Arc::downgrade(&state)).unwrap();
    Ok(state)
}
async fn result(s: &Arc<State>, thread: &str) -> Result<Turn> {
    let started = std::time::Instant::now();
    loop {
        if s.idle().is_ok() {
            break;
        }
        if started.elapsed().as_secs() > 1750 {
            s.cancel(None);
            bail!("Délai de l’épreuve atteint.");
        }
        if platform::free_space(&s.root)? < 380_000_000 {
            s.cancel(None);
            bail!("Réserve disque atteinte.");
        }
        tokio::time::sleep(Duration::from_millis(220)).await;
    }
    let turn =
        s.db.history(thread, 1)?
            .pop()
            .context("Échange introuvable.")?;
    println!(
        "État {} · {} appels · {} compactages · {:.1}s\n{}\n{}",
        turn.status,
        turn.checkpoint.calls,
        turn.checkpoint.compactions,
        started.elapsed().as_secs_f32(),
        turn.answer,
        turn.info
    );
    println!(
        "Entrée estimée · {} jetons. Sortie signalée par le moteur · {}.",
        turn.checkpoint.estimated_input, turn.checkpoint.generated_tokens
    );
    Ok(turn)
}
fn launch(s: &Arc<State>, p: &Project, task: &str) -> Result<String> {
    s.db.bind_project("", &p.id)?;
    let app = App(s.clone());
    app.receive(json!({"action":"send","thread":"","text":task,"mode":"dev","model":"small","thinking":true,"web":false,"project":p.id}))?;
    Ok(s.active
        .lock()
        .unwrap()
        .as_ref()
        .context("Mission non lancée")?
        .thread
        .clone())
}
#[tokio::test]
#[ignore = "Projet Rust réel et deux chargements successifs de Qwen 9B"]
async fn qualification_b_rust() -> Result<()> {
    let (_tmp, dir, data) = profile()?;
    fs::create_dir(dir.join("src"))?;
    for name in ["Cargo.toml", "src/main.rs", "src/calcul.rs"] {
        fs::copy(
            Path::new("tests/fixtures/convertisseur").join(name),
            dir.join(name),
        )?;
    }
    let git = |args: &[&str]| -> Result<Vec<u8>> {
        let r = std::process::Command::new("git")
            .current_dir(&dir)
            .args(args)
            .output()?;
        ensure!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
        Ok(r.stdout)
    };
    git(&["init", "--quiet"])?;
    git(&["add", "src/main.rs"])?;
    let index = git(&["ls-files", "--stage"])?;
    let path = dir.join("src/calcul.rs");
    let old = fs::read_to_string(&path)?;
    let s = live(&data, true)?;
    let p = Project::open(&data, &dir)?;
    // J'exerce le compactage avec un historique de mesures saturant le petit contexte.
    let mut prefs = s.db.profiles(None)?;
    prefs.small.context = 4096;
    s.db.save_profiles(&prefs)?;
    s.workbench.trial_full(&p.id);
    assert!(s.workbench.is_full(&p.id));
    let samples = (0..135)
        .map(|k| format!("- Relevé {k} · {k} °C → ? °F"))
        .collect::<Vec<_>>()
        .join("\n");
    let task = "Répare le convertisseur graphique Windows Rust. Corrige le calcul Celsius vers Fahrenheit et implémente la conversion inverse. Conserve mes modifications manuelles et la gestion du format décimal, de l'arrondi au centième et des erreurs. Le seul fichier à modifier est src/calcul.rs. Ne modifie ni les tests ni l'interface existante. Compile, lance tous les tests et vérifie l'interface graphique réelle.";
    let request =
        format!("Répare le projet existant. Mesures historiques indicatives\n{samples}\n{task}");
    let thread = launch(&s, &p, &request)?;
    let t = result(&s, &thread).await?;
    ensure!(
        t.status == "cancelled" && t.checkpoint.workspace["pending"].is_object(),
        "Pas de point de reprise avant le patch."
    );
    assert_eq!(fs::read_to_string(&path)?, old);
    assert!(t.checkpoint.compactions > 0, "Compactage absent");
    assert!(!s.workbench.is_full(&p.id));
    prefs.small.context = 8192;
    s.db.save_profiles(&prefs)?;
    s.engine.lock().await.unload();
    drop(s);
    fs::write(&path, format!("// Mon relevé manuel est conservé.\n{old}"))?;
    let s = live(&data, false)?;
    assert!(!s.workbench.is_full(&p.id));
    s.resume(&json!({"id":t.id}))?;
    let end = result(&s, &thread).await?;
    ensure!(
        end.extra["verified"] == true
            && end.extra["tests"].as_u64().unwrap_or(0) >= 5
            && end.checkpoint.workspace["proof"]["gui"] == true,
        "Le parcours Rust reste incomplet."
    );
    assert_eq!(git(&["ls-files", "--stage"])?, index);
    assert!(fs::read_to_string(&path)?.contains("// Mon relevé manuel est conservé."));
    assert!(
        end.files
            .iter()
            .any(|f| f.kind == "exe" && policy::known_file(&data, f).is_ok())
    );
    assert!(!s.workbench.is_full(&p.id));
    s.engine.lock().await.unload();
    drop(s);
    let reopened = tests::etat_test(&data)?;
    let saved = reopened.db.turn(&end.id)?;
    let exe = saved
        .files
        .iter()
        .find(|f| f.kind == "exe")
        .context("Livrable introuvable à la réouverture")?;
    println!(
        "Réouverture depuis l’historique · {}",
        crate::studio::reopened_binary(&data, exe)?
    );
    ensure!(
        saved
            .files
            .iter()
            .any(|f| f.name.ends_with(".patch") && policy::known_file(&data, f).is_ok()),
        "Patch manquant après réouverture."
    );
    Ok(())
}
#[tokio::test]
#[ignore = "Création autonome d'une application locale avec le 9B"]
async fn qualification_c_stocks() -> Result<()> {
    let (_tmp, dir, data) = profile()?;
    let s = live(&data, false)?;
    let p = Project::open(&data, &dir)?;
    let task = "Crée une application Windows de gestion de stocks avec interface graphique Tk, SQLite et tests unittest. Gère création et modification des produits, catégorie, recherche et filtre, entrées et sorties, historique et export CSV. Refuse les doublons, les quantités invalides et les stocks négatifs sans modifier les données. Vérifie le résultat. Utilise uniquement Python standard. Trois fichiers dans cet ordre : stock.py pour la logique et SQLite, main.py pour la fenêtre et test_stock.py pour les tests avec base isolée. Contrat d’interopérabilité de la fenêtre Tk : champs ttk.Entry à nom Tk explicite name='ref', 'nom', 'categorie', 'stock', 'quantite', 'recherche', 'filtre'. Boutons nommés par name='ajouter', 'modifier', 'entree', 'sortie', 'chercher', 'exporter'. Deux ttk.Treeview nommées 'produits' (ref, nom, categorie, stock) et 'historique' (ref, type, quantite). Une ligne sélectionnée charge les champs, les mouvements portent sur la sélection. Filtre et recherche via chercher. Base stocks.db avec tables produits(ref,nom,categorie,stock) et mouvements(ref,type,quantite), type entrée/sortie. Export stocks.csv en UTF-8. Interface sous garde __main__.";
    let thread = launch(&s, &p, task)?;
    let end = result(&s, &thread).await?;
    let observed = end.answer.contains("Intégrité SQLite");
    // Cet essai ne contient que les exemples générés dans le dossier vide.
    if !observed {
        let diag = Path::new("target/diagnostics").join(format!("stocks-{}", platform::id()));
        fs::create_dir_all(&diag)?;
        for name in ["stock.py", "main.py", "test_stock.py"] {
            if let Ok(doc) = p.read(name) {
                fs::write(
                    diag.join(format!("{name}.txt")),
                    doc["content"].as_str().unwrap_or_default(),
                )?;
            }
        }
        println!("Reproduction sans exécutable · {}", diag.display());
    }
    ensure!(
        end.extra["verified"] == true
            && observed
            && end.checkpoint.workspace["proof"]["gui"] == true,
        "La fenêtre, la base et l’export n’ont pas tous été vérifiés."
    );
    Ok(())
}
