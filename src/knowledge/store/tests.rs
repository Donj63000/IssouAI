use super::*;
use std::os::windows::fs::OpenOptionsExt;

fn entry(store: &mut Store, path: &str) -> Result<Entry> {
    store
        .scan()?
        .into_iter()
        .find(|f| f.path == path)
        .with_context(|| format!("Fiche absente · {path}"))
}

fn save(store: &mut Store, path: &str, text: &str) -> Result<Entry> {
    store.command(&json!({"op":"save","path":path,"text":text,"origin":"user"}))?;
    entry(store, path)
}

#[test]
fn profil_de_memoire_separe_de_l_installation_et_des_projets_dev() -> Result<()> {
    use crate::{owned, workspace::Project};

    let d = tempfile::tempdir()?;
    let profile = d.path().join("Local/IssouAI");
    let project = d.path().join("Projet");
    fs::create_dir_all(&profile)?;
    fs::create_dir(&project)?;
    let mut store = Store::open(&profile)?;
    store.scan()?;
    store.command(&json!({"op":"mkdir","path":"Interne"}))?;
    let note = save(&mut store, "Interne/Coûts.md", "Coût initial")?;
    let changed =
        store.command(&json!({"op":"save","id":note.id,"rev":note.rev,"text":"Coût révisé"}))?;
    drop(store);

    // Même nom final que l'installation normale, mais aucun marqueur de
    // propriété. Une erreur de sélection ne doit ni annexer ni vider le profil.
    assert!(owned::init(&profile).is_err());
    assert!(owned::remove(&profile, true, true).is_err());
    assert!(!profile.join(owned::MARKER).exists());

    let mut dev = Project::open(&profile, &project)?;
    dev.set_level(&profile, "extended")?;
    for path in [
        profile.parent().unwrap().to_path_buf(),
        profile.clone(),
        profile.join(FOLDER),
        profile.join(FOLDER).join("Interne"),
        profile.join("Mémoire interne"),
    ] {
        assert!(Project::open(&profile, &path).is_err());
        assert!(dev.grant(&profile, &path).is_err());
    }
    assert!(Project::load(&profile, &dev.id)?.grants.is_empty());
    let mut reopened = Store::open(&profile)?;
    reopened.scan()?;
    assert_eq!(reopened.read(&note.id, &note.rev)?, "Coût initial");
    assert_eq!(
        reopened.read_current(&note.id, changed["rev"].as_str().unwrap())?,
        "Coût révisé"
    );
    Ok(())
}

#[test]
fn revision_windows_et_brouillon_en_conflit() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut store = Store::open(dir.path())?;
    let root = entry(&mut store, "")?;
    assert_eq!(root.rules, Rules::default());
    let name = "Pâte à crêpes.MD";
    let old = save(&mut store, name, "\u{feff}Farine\r\n150 g\r\n")?;
    let path = store.root.join(name);
    fs::write(&path, "\u{feff}Farine\r\n120 g\r\n")?;
    assert!(store.read_current(&old.id, &old.rev).is_err());
    let edit = json!({"op":"save","id":old.id,"rev":old.rev,"text":"Farine\n90 g\n"});
    assert!(store.command(&edit).is_err());
    store.invalidate(name);
    let new = entry(&mut store, name)?;
    assert_eq!(new.id, old.id);
    assert_ne!(new.rev, old.rev);
    assert!(new.pending && store.command(&edit).is_err());
    assert_eq!(
        store.read(&old.id, &old.rev)?,
        "\u{feff}Farine\r\n150 g\r\n"
    );
    assert_eq!(
        store.read_current(&new.id, &new.rev)?,
        "\u{feff}Farine\r\n120 g\r\n"
    );
    let mut edit = edit;
    edit["rev"] = json!(new.rev);
    store.command(&edit)?;
    assert_eq!(fs::read_to_string(&path)?, "\u{feff}Farine\r\n90 g\r\n");
    drop(store);
    let mut store = Store::open(dir.path())?;
    let current = entry(&mut store, name)?;
    store.command(&json!({"op":"restore","id":old.id,"rev":old.rev,"current":current.rev}))?;
    assert_eq!(fs::read_to_string(&path)?, "\u{feff}Farine\r\n150 g\r\n");
    assert_ne!(entry(&mut store, name)?.rev, old.rev);
    assert_eq!(
        store.history(&old.id)?["items"].as_array().unwrap().len(),
        4
    );
    Ok(())
}

#[test]
fn droits_parent_copie_privee_et_validation_unique() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut s = Store::open(dir.path())?;
    let root = entry(&mut s, "")?;
    s.command(&json!({"op":"mkdir","path":"Jeux"}))?;
    let games = entry(&mut s, "Jeux")?;
    s.command(&json!({"op":"rules","id":games.id,"rules":{"web":true,"write":"confirm","priority":"high","keywords":["Path of Exile"]}}))?;
    s.command(&json!({"op":"mkdir","path":"Jeux/Ligue"}))?;
    let sub = entry(&mut s, "Jeux/Ligue")?;
    assert!(sub.inherited && sub.rules.web && sub.rules.priority == "high");
    let secret = save(&mut s, "Budget.txt", "20")?;
    let target = "Jeux/Ligue/Budget.txt";
    s.command(&json!({"op":"copy","id":secret.id,"rev":secret.rev,"path":target}))?;
    let copied = entry(&mut s, target)?;
    assert!(copied.pending && copied.rules.write == "read" && !copied.rules.web);
    assert_ne!(copied.id, secret.id);
    let mut proposal = json!({"op":"save","id":copied.id,"rev":copied.rev,"origin":"assistant","text":"35","operation":"modifier-budget"});
    assert!(s.command(&proposal).is_err());
    s.command(&json!({"op":"grant","ids":[copied.id]}))?;
    let allowed = entry(&mut s, target)?;
    assert!(!allowed.pending && allowed.rules.web);
    assert!(s.command(&proposal).is_err());
    proposal["approved"] = json!(true);
    let result = s.command(&proposal)?;
    assert_eq!(s.command(&proposal)?, result);
    assert_eq!(s.history(&copied.id)?["items"].as_array().unwrap().len(), 2);
    proposal["text"] = json!("50");
    assert!(s.command(&proposal).is_err());
    s.command(&json!({"op":"rules","id":root.id,"rules":{"enabled":false}}))?;
    let hidden = entry(&mut s, target)?;
    assert!(!hidden.rules.enabled && !hidden.rules.web);
    s.command(&json!({"op":"rules","id":root.id,"rules":null}))?;
    fs::copy(s.root.join("Budget.txt"), s.root.join(target))?;
    s.invalidate(target);
    let imported = entry(&mut s, target)?;
    assert!(imported.pending && !imported.rules.web && imported.rules.write == "read");
    Ok(())
}

#[test]
fn parent_remplace_et_revision_restauree_restent_prives() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut store = Store::open(d.path())?;
    let root = entry(&mut store, "")?;
    store.command(&json!({"op":"rules","id":root.id,"rules":{"web":true,"write":"auto"}}))?;
    store.command(&json!({"op":"mkdir","path":"Notes"}))?;
    let folder = entry(&mut store, "Notes")?;
    store.command(&json!({"op":"rules","id":folder.id,"rules":Rules::default()}))?;
    store.command(&json!({"op":"mkdir","path":"Notes/Interne"}))?;
    let path = "Notes/Interne/Budget.md";
    let old = save(&mut store, path, "privé")?;
    assert!(!old.pending && !old.rules.web);

    // Un remplacement hors ligne laisse le chemin, le parent direct et le
    // fichier identiques. Seul l'ancêtre qui accordait les droits a changé.
    let previous = d.path().join("Archives");
    fs::rename(store.root.join("Notes"), &previous)?;
    fs::create_dir(store.root.join("Notes"))?;
    fs::rename(previous.join("Interne"), store.root.join("Notes/Interne"))?;
    assert!(store.read_current(&old.id, &old.rev).is_err());
    let moved = entry(&mut store, path)?;
    assert_eq!(moved.id, old.id);
    assert!(moved.pending && !moved.rules.web && moved.rules.write == "read");

    let mut grant =
        json!({"op":"grant","ids":[moved.id],"revisions":{(moved.id.clone()):moved.rev}});
    fs::write(store.root.join(path), "public")?;
    store.invalidate(path);
    let current = entry(&mut store, path)?;
    assert!(store.command(&grant).is_err());
    grant["revisions"][&current.id] = json!(current.rev);
    store.command(&grant)?;
    assert!(entry(&mut store, path)?.rules.web);
    store.command(&json!({"op":"restore","id":old.id,"rev":old.rev,"current":current.rev}))?;
    let restored = entry(&mut store, path)?;
    assert!(restored.pending && !restored.rules.web && restored.rules.write == "read");
    assert_eq!(store.read_current(&restored.id, &restored.rev)?, "privé");
    Ok(())
}

#[test]
fn versions_epinglees_et_expiration_de_la_corbeille() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut s = Store::open(dir.path())?;
    let root = entry(&mut s, "")?;
    s.clock = Some(2 * DAY_MS);
    let first = save(&mut s, "A.txt", "0")?;
    s.command(&json!({"op":"pin","id":first.id,"rev":first.rev,"pinned":true}))?;
    let mut current = first.rev.clone();
    for i in 1..=31 {
        let saved =
            s.command(&json!({"op":"save","id":first.id,"rev":current,"text":i.to_string()}))?;
        current = saved["rev"].as_str().unwrap().to_owned();
    }
    assert_eq!(s.history(&first.id)?["items"].as_array().unwrap().len(), 31);
    s.command(&json!({"op":"rules","id":root.id,"rules":{"versions":2,"days":3}}))?;
    assert_eq!(s.history(&first.id)?["items"].as_array().unwrap().len(), 3);
    fs::remove_file(s.root.join("A.txt"))?;
    assert!(s.scan()?.iter().all(|n| n.id != first.id));
    s.clock = Some(6 * DAY_MS);
    s.scan()?;
    assert_eq!(s.trash()?["items"][0]["id"], first.id);
    assert_eq!(s.read(&first.id, &first.rev)?, "0");
    let other = save(&mut s, "A.txt", "nouveau")?;
    assert_ne!(first.id, other.id);
    assert!(
        s.command(&json!({"op":"restore","id":first.id,"rev":current}))
            .is_err()
    );
    s.command(&json!({"op":"pin","id":first.id,"rev":first.rev,"pinned":false}))?;
    s.scan()?;
    assert!(s.trash()?["items"].as_array().unwrap().is_empty());
    assert!(s.read(&first.id, &first.rev).is_err());
    assert_eq!(s.read_current(&other.id, &other.rev)?, "nouveau");
    Ok(())
}

#[test]
fn limites_par_dossier_et_retrait_d_une_branche_depuis_windows() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut store = Store::open(d.path())?;
    store.scan()?;
    store.clock = Some(DAY_MS);
    for (path, versions, days) in [("Suivi", 30, 2), ("Suivi/Brouillons", 4, 7)] {
        let folder = store.command(&json!({"op":"mkdir","path":path}))?;
        store.command(
            &json!({"op":"rules","id":folder["id"],"rules":{"versions":versions,"days":days}}),
        )?;
    }
    let a = "Suivi/A.txt";
    let b = "Suivi/Brouillons/B.txt";
    for i in 1..=32 {
        for path in [a, b] {
            fs::write(store.root.join(path), i.to_string())?;
            store.invalidate(path);
        }
        store.scan()?;
    }
    let first = entry(&mut store, a)?;
    let second = entry(&mut store, b)?;
    assert_eq!(
        store.history(&first.id)?["items"].as_array().unwrap().len(),
        30
    );
    assert_eq!(
        store.history(&second.id)?["items"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    fs::rename(store.root.join("Suivi"), d.path().join("Archive"))?;
    store.scan()?;
    store.clock = Some(4 * DAY_MS);
    store.scan()?;
    assert_eq!(store.trash()?["items"][0]["expires"], 8 * DAY_MS);
    assert_eq!(store.read(&second.id, &second.rev)?, "32");
    store.clock = Some(8 * DAY_MS);
    store.scan()?;
    assert!(store.trash()?["items"].as_array().unwrap().is_empty());
    assert!(store.read(&second.id, &second.rev).is_err());
    assert_eq!(
        fs::read_to_string(d.path().join("Archive/Brouillons/B.txt"))?,
        "32"
    );
    Ok(())
}

#[test]
fn dossier_deplace_retire_restaure_avec_enfants() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut s = Store::open(dir.path())?;
    s.scan()?;
    for path in ["Menus", "Menus/Été"] {
        s.command(&json!({"op":"mkdir","path":path}))?;
    }
    let old = save(&mut s, "Menus/Été/Plat.md", "Crème")?;
    let folder = entry(&mut s, "Menus")?;
    s.command(&json!({"op":"move","id":folder.id,"rev":folder.rev,"path":"Repas"}))?;
    let item = entry(&mut s, "Repas/Été/Plat.md")?;
    assert_eq!(item.id, old.id);
    let remove = json!({"op":"remove","id":folder.id,"rev":folder.rev});
    fs::write(s.root.join("Repas/Photo.jpg"), "autre")?;
    assert!(s.command(&remove).is_err());
    assert_eq!(fs::read_to_string(s.root.join("Repas/Photo.jpg"))?, "autre");
    fs::remove_file(s.root.join("Repas/Photo.jpg"))?;
    s.command(&remove)?;
    assert!(!s.root.join("Repas").exists());
    let row = s.trash()?["items"][0].clone();
    assert_eq!(row["path"], "Repas");
    s.command(&json!({"op":"restore","id":row["id"],"rev":row["rev"]}))?;
    let restored = entry(&mut s, "Repas/Été/Plat.md")?;
    assert_eq!(restored.id, old.id);
    assert_eq!(s.read_current(&restored.id, &restored.rev)?, "Crème");
    s.command(&json!({"op":"purge","id":folder.id}))?;
    assert!(s.read(&old.id, &old.rev).is_err());
    assert_eq!(s.read_current(&restored.id, &restored.rev)?, "Crème");
    Ok(())
}

#[test]
fn import_limite_verrou_et_liens_physiques() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut s = Store::open(d.path())?;
    s.scan()?;
    for path in [
        "../secret.txt",
        "NUL.txt",
        "C:/hors.md",
        "image.bin",
        "a.txt:flux",
        "A\\B.md",
    ] {
        assert!(
            s.command(&json!({"op":"save","path":path,"text":"non"}))
                .is_err(),
            "{path}"
        );
    }
    let body = "é".repeat(MAX_BYTES / 2);
    s.command(&json!({"op":"save","origin":"import","path":"Été.md","text":body}))?;
    let n = entry(&mut s, "Été.md")?;
    assert!(n.pending && n.size == MAX_BYTES as u64);
    assert!(
        s.command(&json!({"op":"save","path":"trop.txt","text":format!("{body}x")}))
            .is_err()
    );
    let path = s.root.join("Été.md");
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&path)?;
    s.invalidate("Été.md");
    assert!(!entry(&mut s, "Été.md")?.error.is_empty());
    assert!(s.trash()?["items"].as_array().unwrap().is_empty());
    drop(held);
    assert_eq!(entry(&mut s, "Été.md")?.id, n.id);
    let other = d.path().join("autre.txt");
    fs::hard_link(&path, &other)?;
    s.invalidate("Été.md");
    assert!(!entry(&mut s, "Été.md")?.error.is_empty());
    assert!(s.read_current(&n.id, &n.rev).is_err());
    assert_eq!(fs::read_to_string(other)?, body);
    Ok(())
}
