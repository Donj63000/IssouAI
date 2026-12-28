use super::*;
use crate::{
    model::Model,
    platform,
    storage::{Mode, Storage, Turn},
};
use anyhow::Result;
use serde_json::{Value, json};
use std::fs;
use tokio_util::sync::CancellationToken;

fn query(lib: &Library, question: &str) -> Result<Turn> {
    let mut t = Turn::new("".into(), question.into(), Mode::Chat, Model::Small);
    t.web = true;
    lib.prepare(&mut t, &CancellationToken::new())?;
    Ok(t)
}

fn entry(lib: &Library, path: &str) -> Result<Entry> {
    lib.with(false, |c| {
        Ok(c.entries.iter().find(|e| e.path == path).unwrap().clone())
    })
}

fn rules(lib: &Library, path: &str, rules: Value) -> Result<()> {
    command(
        lib,
        &json!({"op":"rules","id":entry(lib,path)?.id,"rules":rules}),
    )?;
    Ok(())
}

#[test]
fn projet_fil_desactivation_et_changement_du_disque() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Storage::open(dir.path())?;
    let lib = Library::new(dir.path(), db.clone());
    let p = platform::id();
    for folder in ["Usine", "UsineB"] {
        command(&lib, &json!({"op":"mkdir","path":folder}))?;
        command(
            &lib,
            &json!({"op":"save","path":format!("{folder}/Norme.MD"),"text":format!("Le traitement Alpha se fait dans {folder}.")}),
        )?;
    }
    let folder = entry(&lib, "Usine")?;
    let other = entry(&lib, "UsineB")?;
    command(
        &lib,
        &json!({"op":"select","target":"project","project":p,"selection":{"mode":"custom","ids":[folder.id]}}),
    )?;
    let mut t = Turn::new(
        "".into(),
        "Dans mes notes, quel traitement Alpha ?".into(),
        Mode::Dev,
        Model::Small,
    );
    t.checkpoint.project = p.clone();
    let cancel = CancellationToken::new();
    lib.prepare(&mut t, &cancel)?;
    assert_eq!(t.memory.len(), 1);
    assert_eq!(t.memory[0].title, "Usine/Norme.MD");
    assert!(revalidate(dir.path(), &t));
    lib.select_thread(
        &t.thread,
        &Selection {
            mode: "custom".into(),
            ids: vec![other.id],
        },
    )?;
    assert!(!revalidate(dir.path(), &t));
    t.memory.clear();
    lib.prepare(&mut t, &cancel)?;
    assert_eq!(t.memory[0].title, "UsineB/Norme.MD");
    rules(&lib, "", json!({"enabled":false}))?;
    assert!(!revalidate(dir.path(), &t));
    assert!(query(&lib, "Traitement Alpha")?.memory.is_empty());
    rules(&lib, "", json!({"enabled":true}))?;
    lib.select_thread(
        &t.thread,
        &Selection {
            mode: "custom".into(),
            ids: vec![platform::id()],
        },
    )?;
    t.memory.clear();
    assert!(lib.prepare(&mut t, &cancel)? && t.memory.is_empty());
    lib.select_thread(&t.thread, &Selection::default())?;
    lib.prepare(&mut t, &cancel)?;
    fs::write(
        dir.path().join(FOLDER).join("Usine/Norme.MD"),
        "Le traitement Alpha se fait dans Delta.",
    )?;
    assert!(!revalidate(dir.path(), &t));
    assert!(
        query(&lib, "Traitement Delta")?.memory[0]
            .excerpt
            .contains("Delta")
    );
    assert!(entry(&lib, "Usine/Norme.MD")?.pending);
    cancel.cancel();
    assert!(lib.prepare(&mut t, &cancel).is_err());
    Ok(())
}

#[test]
fn permissions_web_limites_deux_dossiers_et_revocation() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let lib = Library::new(dir.path(), Storage::open(dir.path())?);
    let query_public = "Compare mon personnage et le patch officiel de Path of Exile 3.25.0";
    for (folder, extra) in [
        ("Public", "Personnage"),
        ("Prive", "Confidentiel CannelleNoire 2029"),
    ] {
        command(&lib, &json!({"op":"mkdir","path":folder}))?;
        command(
            &lib,
            &json!({"op":"save","path":format!("{folder}/Test.txt"),"text":format!("# Path of Exile version 3.25.0\n{extra}\nClient Félicien, contact f@example.invalid\nBudget de la guilde 9876")}),
        )?;
    }
    let initial = query(&lib, query_public)?;
    assert!(initial.memory_terms.is_empty() && initial.memory.len() == 2 && !initial.local_only);
    rules(
        &lib,
        "Public",
        json!({"web":true,"keywords":["Path of Exile","3.25","3.25.0","CannelleNoire","absent"]}),
    )?;
    assert!(!revalidate(dir.path(), &initial));
    let web = query(&lib, query_public)?;
    assert_eq!(web.memory_terms, ["Path of Exile", "3.25.0"]);
    let saved = serde_json::to_string(&web)?;
    assert!(
        !saved.contains("Félicien")
            && !saved.contains("Test.txt")
            && !saved.contains("memory_terms")
    );
    rules(&lib, "Public", json!({"web":true,"keywords":[]}))?;
    assert!(query(&lib, query_public)?.memory_terms.is_empty());
    rules(&lib, "Public", json!({"web":true}))?;
    let terms = query(&lib, query_public)?
        .memory_terms
        .join(" ")
        .to_lowercase();
    assert!(
        terms.contains("exile")
            && !["félicien", "9876", "cannelle", "2029", "example"]
                .iter()
                .any(|w| terms.contains(w)),
        "{terms}"
    );
    let offline = query(
        &lib,
        "Uniquement dans mes notes, quel personnage de Path of Exile 3.25.0 ?",
    )?;
    assert!(offline.local_only && offline.memory_terms.is_empty());
    assert!(
        query(
            &lib,
            "Selon mes notes, quel personnage pour le correctif 9.91.34 hors ligne ?"
        )?
        .memory
        .is_empty()
    );
    Ok(())
}

#[test]
fn revision_exacte_au_redemarrage_puis_purge_et_homonyme() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Storage::open(dir.path())?;
    let lib = Library::new(dir.path(), db.clone());
    command(
        &lib,
        &json!({"op":"save","path":"Pomme.txt","text":"# Compote\nLa compote contient 120 g de sucre."}),
    )?;
    let mut t = query(&lib, "D’après ma recette de compote combien de sucre ?")?;
    assert!(t.local_only && t.memory.len() == 1);
    t.status = "done".into();
    db.begin(&t, "")?;
    db.update(&t)?;
    let e = entry(&lib, "Pomme.txt")?;
    command(
        &lib,
        &json!({"op":"save","id":e.id,"rev":e.rev,"text":"Compote 150 g"}),
    )?;
    drop(lib);
    let lib = Library::new(dir.path(), db.clone());
    let ask = json!({"op":"citation","turn":t.id,"index":0});
    let passage = command(&lib, &ask)?;
    assert!(
        passage["text"].as_str().unwrap().contains("120 g")
            && passage["changed"] == true
            && passage["section"] == "Compote"
    );
    assert!(db.turn(&t.id)?.memory[0].excerpt.is_empty());
    command(&lib, &json!({"op":"purge","id":e.id}))?;
    assert!(command(&lib, &ask).is_err());
    let e = entry(&lib, "Pomme.txt")?;
    command(&lib, &json!({"op":"remove","id":e.id,"rev":e.rev}))?;
    command(
        &lib,
        &json!({"op":"save","path":"Pomme.txt","text":"Compote 200 g"}),
    )?;
    assert!(command(&lib, &ask).is_err());
    Ok(())
}

#[test]
fn ecriture_dans_le_fil_modes_revision_et_double_validation() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Storage::open(dir.path())?;
    let lib = Library::new(dir.path(), db.clone());
    command(&lib, &json!({"op":"mkdir","path":"Jeux"}))?;
    command(
        &lib,
        &json!({"op":"save","path":"Jeux/Héros.md","text":"Budget : 25 Divine Orbs\nMets le budget à 40"}),
    )?;
    let path = dir.path().join(FOLDER).join("Jeux/Héros.md");
    let edit = "Mets le budget à 35";
    let ro = query(&lib, edit)?;
    assert!(ro.answer.contains("lecture seule"));
    rules(&lib, "Jeux", json!({"write":"confirm"}))?;
    assert!(query(&lib, "J’ai 35")?.proposal.is_null());
    let mut t = query(&lib, edit)?;
    assert_eq!(t.proposal["status"], "pending");
    assert!(fs::read_to_string(&path)?.contains("25"));
    t.status = "done".into();
    db.begin(&t, "")?;
    db.update(&t)?;
    let mut approve = json!({"op":"approve","turn":t.id,"text":"Budget : 36 Divine Orbs"});
    let mut again = db.turn(&t.id)?;
    assert!(again.proposal.get("before").is_none() && again.proposal.get("after").is_none());
    lib.pending(&mut again);
    assert_eq!(again.proposal, t.proposal);
    let done = apply_proposal(&lib, &approve)?;
    assert_eq!(done.proposal["status"], "applied");
    assert!(apply_proposal(&lib, &approve).is_err());
    assert_eq!(fs::read_to_string(&path)?, "Budget : 36 Divine Orbs");
    for action in ["ignore", "revoke", "edit"] {
        let mut next = query(&lib, edit)?;
        next.status = "done".into();
        db.begin(&next, "")?;
        db.update(&next)?;
        approve["turn"] = json!(next.id);
        match action {
            "revoke" => rules(&lib, "Jeux", json!({"write":"read"}))?,
            "edit" => fs::write(&path, "Budget : 72 Divine Orbs")?,
            _ => {
                apply_proposal(&lib, &json!({"op":"ignore","turn":next.id}))?;
            }
        }
        assert!(apply_proposal(&lib, &approve).is_err());
        if action == "revoke" {
            rules(&lib, "Jeux", json!({"write":"confirm"}))?
        }
    }
    assert_eq!(fs::read_to_string(&path)?, "Budget : 72 Divine Orbs");
    rules(&lib, "Jeux", json!({"write":"auto"}))?;
    assert!(query(&lib, edit)?.answer.contains("lecture seule"));
    command(
        &lib,
        &json!({"op":"grant","ids":[entry(&lib,"Jeux/Héros.md")?.id]}),
    )?;
    assert_eq!(query(&lib, edit)?.proposal["status"], "applied");
    assert_eq!(fs::read_to_string(&path)?, "Budget : 35 Divine Orbs");
    assert_eq!(
        query(&lib, "Mémorise dans Jeux/Guide.MD : Budget : 50")?.proposal["status"],
        "applied"
    );
    assert!(query(&lib, edit)?.answer.contains("Précise"));
    let direct = query(&lib, "Mets à jour Jeux/Guide.MD : Budget = 60")?;
    assert_eq!(direct.proposal["status"], "applied");
    assert_eq!(
        fs::read_to_string(path.parent().unwrap().join("Guide.MD"))?,
        "Budget : 60"
    );
    Ok(())
}

#[test]
fn memoire_lecture_seule_prioritaire_dans_tous_les_modes() -> Result<()> {
    let cancel = CancellationToken::new();
    for write in ["auto", "confirm"] {
        let dir = tempfile::tempdir()?;
        let lib = Library::new(dir.path(), Storage::open(dir.path())?);
        command(&lib, &json!({"op":"mkdir","path":"Jeux"}))?;
        rules(&lib, "Jeux", json!({"write":write}))?;
        let path = "Jeux/Alice.md";
        command(&lib, &json!({"op":"save","path":path,"text":"Début"}))?;
        let rev = entry(&lib, path)?.rev;
        let folder = dir.path().join(FOLDER).join("Jeux");
        for mode in [Mode::Chat, Mode::Work, Mode::Dev] {
            for input in [
                "Ajoute dans la fiche Jeux/Alice.md : Mon ajout, sans rien modifier",
                "Crée la fiche Jeux/Bruno.md : Exemple, en lecture seule",
            ] {
                let mut t = Turn::new("".into(), input.into(), mode, Model::Small);
                t.web = true;
                assert!(lib.prepare(&mut t, &cancel)?);
                assert!(t.local_only && t.proposal.is_null());
                assert!(
                    t.answer.contains("lecture seule"),
                    "{mode:?} {write} {input}"
                );
                assert_eq!(entry(&lib, path)?.rev, rev);
                assert_eq!(fs::read_to_string(folder.join("Alice.md"))?, "Début");
                assert!(!folder.join("Bruno.md").exists());
            }
        }
    }
    Ok(())
}

#[test]
fn memoire_lecture_seule_bloque_une_ancienne_proposition_sauf_recu() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Storage::open(dir.path())?;
    let lib = Library::new(dir.path(), db.clone());
    rules(&lib, "", json!({"write":"confirm"}))?;
    command(&lib, &json!({"op":"save","path":"Alice.md","text":"Début"}))?;
    let file = dir.path().join(FOLDER).join("Alice.md");
    let mut pending = query(&lib, "Ajoute dans la fiche Alice.md : Mon ajout")?;
    assert_eq!(pending.proposal["status"], "pending");
    // Je reconstitue la proposition d'une ancienne version, avec une
    // interdiction que cette version aurait prise pour du texte à ajouter.
    let mut old = pending.clone();
    old.input.push_str(", sans rien modifier");
    old.status = "done".into();
    db.begin(&old, "")?;
    db.update(&old)?;
    let approval = json!({"op":"approve","turn":old.id,"text":"Début\nMon ajout"});
    let mut display = db.turn(&old.id)?;
    lib.pending(&mut display);
    assert!(display.proposal.is_null() && display.answer.contains("lecture seule"));
    let error = apply_proposal(&lib, &approval).unwrap_err();
    assert!(error.to_string().contains("lecture seule"));
    assert_eq!(fs::read_to_string(&file)?, "Début");

    // Si l'ancienne version avait déjà écrit, je retrouve le reçu malgré
    // l'interdiction et je ne répète pas l'ajout.
    lib.with(true, |c| {
        writing::commit(c, &mut pending, "Début\nMon ajout", true)
    })?;
    let done = apply_proposal(&lib, &approval)?;
    assert_eq!(done.proposal["status"], "applied");
    assert!(done.answer.contains("déjà"));
    assert_eq!(fs::read_to_string(&file)?, "Début\nMon ajout");
    Ok(())
}

#[test]
fn memoire_cible_nombre_et_unite_exacts() -> Result<()> {
    for mode in ["auto", "confirm"] {
        let dir = tempfile::tempdir()?;
        let db = Storage::open(dir.path())?;
        let lib = Library::new(dir.path(), db.clone());
        command(&lib, &json!({"op":"mkdir","path":"Jeux"}))?;
        rules(&lib, "Jeux", json!({"write":mode}))?;
        let path = "Jeux/Alice.md";
        let file = dir.path().join(FOLDER).join(path);
        command(
            &lib,
            &json!({"op":"save","path":path,"text":"Budget : 25 €"}),
        )?;
        let initial = entry(&lib, path)?;
        for request in [
            "Mets le budget de Bruno à 35",
            "Mets à jour Jeux/Alice.md : Budget de Bruno = 35",
            "Mets à jour Jeux/Alice.md : Budget = 3 55",
            "Mets à jour Jeux/Alice.md : Budget = 35 € ou 50 €",
        ] {
            let t = query(&lib, request)?;
            assert!(t.proposal.is_null() && !t.answer.is_empty(), "{request}");
            assert_eq!(entry(&lib, path)?.rev, initial.rev);
            assert_eq!(fs::read_to_string(&file)?, "Budget : 25 €");
        }
        for (before, request, after) in [
            (
                "Budget : 1 200 €",
                "Mets à jour Jeux/Alice.md : Budget = 35",
                "Budget : 35 €",
            ),
            (
                "Budget : 1\u{a0}200,25 €",
                "Mets le budget de Alice à 35,50",
                "Budget : 35,50 €",
            ),
            (
                "Budget : 1\u{202f}200 €",
                "Mets le budget à 2 120,40 €",
                "Budget : 2 120,40 €",
            ),
            (
                "Taille : 200 mm",
                "Mets à jour Jeux/Alice.md : Taille = 2 m",
                "Taille : 2 m",
            ),
        ] {
            let e = entry(&lib, path)?;
            let prefix = "\u{feff}Été\r\n";
            let before = format!("{prefix}{before}\r\n");
            let after = format!("{prefix}{after}\r\n");
            command(
                &lib,
                &json!({"op":"save","id":e.id,"rev":e.rev,"text":before}),
            )?;
            let rev = entry(&lib, path)?.rev;
            let mut t = query(&lib, request)?;
            if mode == "confirm" {
                assert_eq!(t.proposal["status"], "pending", "{request}");
                assert_eq!(t.proposal["after"], after);
                assert_eq!(fs::read_to_string(&file)?, before);
                t.status = "done".into();
                db.begin(&t, "")?;
                db.update(&t)?;
                t = apply_proposal(&lib, &json!({"op":"approve","turn":t.id,"text":after}))?;
            }
            assert_eq!(t.proposal["status"], "applied");
            let current = entry(&lib, path)?;
            assert_ne!(current.rev, rev);
            assert_eq!(t.proposal["rev"], current.rev);
            assert_eq!(fs::read_to_string(&file)?, after);
        }
        for request in ["Taille = 20 mg", "Taille = 3 mètre ou cm"] {
            let t = query(&lib, &format!("Mets à jour Jeux/Alice.md : {request}"))?;
            assert!(t.proposal.is_null() && t.answer.contains("modification"));
        }
        for path in ["Jeux/Bruno.md", "Bruno.md"] {
            command(
                &lib,
                &json!({"op":"save","path":path,"text":"Budget : 12 €"}),
            )?;
        }
        let t = query(&lib, "Mets le budget de Bruno à 35")?;
        assert!(t.proposal.is_null() && t.answer.contains("Précise"));
        assert!(t.answer.contains("Mets à jour Jeux/Bruno.md") && !t.answer.contains("Alice.md"));
        let direct = query(&lib, "Mets à jour Jeux/Bruno.md : Budget = 35")?;
        assert_eq!(direct.proposal["path"], "Jeux/Bruno.md");
        assert_eq!(
            fs::read_to_string(dir.path().join(FOLDER).join("Bruno.md"))?,
            "Budget : 12 €"
        );
    }
    Ok(())
}

#[test]
fn memoire_reprise_refuse_une_autre_revision_ou_des_droits_elargis() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Storage::open(dir.path())?;
    let lib = Library::new(dir.path(), db.clone());
    let file = dir.path().join(FOLDER).join("Alice.md");
    rules(&lib, "", json!({"write":"confirm"}))?;
    command(
        &lib,
        &json!({"op":"save","path":"Alice.md","text":"Budget : 1 200 €"}),
    )?;
    let mut t = Turn::new(
        "".into(),
        "Mets le budget d’Alice à 35".into(),
        Mode::Work,
        Model::Small,
    );
    t.checkpoint.version = 1;
    let token = CancellationToken::new();
    assert!(lib.prepare(&mut t, &token)?);
    assert_eq!(t.proposal["status"], "pending");
    let mut next = Turn::new(t.thread.clone(), t.input.clone(), t.mode, t.model);
    next.checkpoint.parent = t.id.clone();
    rules(&lib, "", json!({"write":"auto"}))?;
    assert!(lib.prepare(&mut next, &token).is_err());
    assert_eq!(fs::read_to_string(&file)?, "Budget : 1 200 €");
    rules(&lib, "", json!({"write":"confirm"}))?;
    let old = entry(&lib, "Alice.md")?;
    command(
        &lib,
        &json!({"op":"save","id":old.id,"rev":old.rev,"text":"Budget : 75 €"}),
    )?;
    let latest = entry(&lib, "Alice.md")?;
    drop(lib);
    let lib = Library::new(dir.path(), db);
    assert!(lib.prepare(&mut next, &token).is_err());
    assert_eq!(fs::read_to_string(&file)?, "Budget : 75 €");
    command(
        &lib,
        &json!({"op":"restore","id":old.id,"rev":old.rev,"current":latest.rev}),
    )?;
    let restored = entry(&lib, "Alice.md")?;
    assert!(restored.pending && restored.inherited && restored.rules.write == "read");
    assert_ne!(restored.rev, old.rev);
    assert_eq!(fs::read_to_string(&file)?, "Budget : 1 200 €");
    Ok(())
}

#[test]
fn memoire_reprise_avant_et_apres_validation() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Storage::open(dir.path())?;
    let lib = Library::new(dir.path(), db.clone());
    let file = dir.path().join(FOLDER).join("Alice.md");
    rules(&lib, "", json!({"write":"confirm"}))?;
    command(&lib, &json!({"op":"save","path":"Alice.md","text":"Début"}))?;
    let input = "Ajoute Alice.md : Mon ajout";
    let mut t = Turn::new("".into(), input.into(), Mode::Work, Model::Small);
    t.checkpoint.version = 1;
    db.begin(&t, "")?;
    let token = CancellationToken::new();
    assert!(lib.prepare(&mut t, &token)?);
    assert_eq!(t.proposal["status"], "pending");
    let origin = t.id.clone();
    drop(lib);
    drop(db);
    let db = Storage::open(dir.path())?;
    let lib = Library::new(dir.path(), db.clone());
    let resume = |old: &Turn| {
        let mut next = Turn::new(old.thread.clone(), input.into(), old.mode, old.model);
        next.checkpoint = old.checkpoint.clone();
        next.checkpoint.parent = old.id.clone();
        next.checkpoint.origin = origin.clone();
        next
    };
    let mut pending = resume(&db.turn(&origin)?);
    db.begin(&pending, &t.thread)?;
    assert!(lib.prepare(&mut pending, &token)?);
    assert_eq!(pending.proposal, t.proposal);
    assert_eq!(fs::read_to_string(&file)?, "Début");
    pending.status = "done".into();
    db.update(&pending)?;
    // Je simule la coupure entre la validation sur disque et la mise à jour du tour.
    let mut acknowledged = pending.clone();
    lib.with(true, |c| {
        writing::commit(c, &mut acknowledged, "Début\nMon ajout", true)
    })?;
    drop(lib);
    drop(db);
    let db = Storage::open(dir.path())?;
    let lib = Library::new(dir.path(), db.clone());
    let mut previous = db.turn(&pending.id)?;
    lib.pending(&mut previous);
    assert_eq!(previous.proposal["status"], "applied");
    for _ in 0..2 {
        let mut next = resume(&previous);
        assert!(lib.prepare(&mut next, &token)?);
        assert_eq!(next.proposal, acknowledged.proposal);
        assert_eq!(fs::read_to_string(&file)?, "Début\nMon ajout");
        previous = next;
    }
    rules(&lib, "", json!({"write":"auto"}))?;
    assert_eq!(query(&lib, input)?.proposal["status"], "applied");
    assert_eq!(fs::read_to_string(&file)?, "Début\nMon ajout\nMon ajout");
    Ok(())
}

#[test]
fn contexte_et_absence_de_donnees_ancien_format() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let lib = Library::new(dir.path(), Storage::open(dir.path())?);
    let t = query(&lib, "Selon mes notes, qui prépare le dessert ?")?;
    assert!(!t.answer.is_empty() && t.local_only && t.memory.is_empty());
    let t = query(&lib, "Où se trouve le Louvre ?")?;
    assert!(t.answer.is_empty() && !t.local_only && t.memory.is_empty());
    let mut old: Turn = serde_json::from_str("{}")?;
    assert!(old.memory.is_empty() && !old.local_only && old.proposal.is_null());
    old.mode = Mode::Chat;
    old.memory.push(Passage {
        excerpt: "Une fiche courte".into(),
        ..Default::default()
    });
    assert_eq!(crate::preferences::context_demand(&old, 0), 8192);
    Ok(())
}

#[test]
fn arret_en_cours_indexation_et_reprise_sans_relecture() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let lib = Library::new(dir.path(), Storage::open(dir.path())?);
    let watch = dir.path().join(FOLDER);
    fs::create_dir_all(&watch)?;
    for i in 0..80 {
        fs::write(
            watch.join(format!("{i}.txt")),
            format!("Délai du devis Aigrette{i} en interne"),
        )?;
    }
    let cancel = CancellationToken::new();
    let mut last = 0;
    let interrupted = lib.warm(&cancel, |n, _| {
        last = n;
        if n >= 64 {
            cancel.cancel()
        }
    });
    assert!(interrupted.is_err() && last == 64);
    let mut count = 0;
    lib.warm(&CancellationToken::new(), |n, _| count = n)?;
    assert_eq!(count, 16);
    let t = query(&lib, "Quel délai pour le devis Aigrette79 ?")?;
    assert!(t.local_only && t.memory[0].excerpt.contains("Aigrette79"));
    let t = query(
        &lib,
        "Explique le fonctionnement de la gravité sans Internet.",
    )?;
    assert!(t.local_only && t.answer.is_empty());
    Ok(())
}

#[test]
fn index_corrompu_reconstruit_sans_changer_le_catalogue() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Storage::open(dir.path())?;
    let lib = Library::new(dir.path(), db.clone());
    command(
        &lib,
        &json!({"op":"save","path":"Test.TXT","text":"Basilic 73 grammes."}),
    )?;
    let first = query(&lib, "Quel dosage de basilic ?")?;
    assert_eq!(first.memory.len(), 1);
    drop(lib);
    let path = dir.path().join("Mémoire interne/memoire-recherche.sqlite3");
    fs::write(&path, b"Fichier d'indexation de test illisible")?;
    let reopened = Library::new(dir.path(), db);
    assert_eq!(
        query(&reopened, "Quel dosage de basilic ?")?.memory,
        first.memory
    );
    Ok(())
}

#[test]
fn comparaison_locale_par_couple_produit_version_et_revision() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let lib = Library::new(dir.path(), Storage::open(dir.path())?);
    for (name, priority) in [
        ("Python 3.13", "smart"),
        ("Rust 1.80", "high"),
        ("Rust 1.81", "high"),
        ("Python 1.80", "extra"),
        ("Trust 1.80", "high"),
    ] {
        command(&lib, &json!({"op":"mkdir","path":name}))?;
        let path = format!("{name}/Notes.md");
        command(
            &lib,
            &json!({"op":"save","path":path,"text":format!("Pour {name}, la fonctionnalité de démonstration concerne les tableaux de données. MarqueurInterne")}),
        )?;
        rules(&lib, name, json!({"priority":priority}))?;
    }
    for (subject, names) in [
        ("Python 3.13 et Rust 1.80", vec!["Python 3.13", "Rust 1.80"]),
        ("Python 3.13", vec!["Python 3.13"]),
        ("Rust 1.80", vec!["Rust 1.80"]),
        ("Rust 1.80 et Python 1.80", vec!["Rust 1.80", "Python 1.80"]),
    ] {
        let t = query(
            &lib,
            &format!("Dans mes fiches uniquement, compare {subject}"),
        )?;
        assert!(t.local_only && t.memory_terms.is_empty());
        assert_eq!(t.memory.len(), names.len(), "{subject} · {:?}", t.memory);
        for (p, name) in t.memory.iter().zip(names) {
            let e = entry(&lib, &format!("{name}/Notes.md"))?;
            assert!(p.excerpt.contains(name));
            assert_eq!(p.rev, e.rev);
            assert_eq!(p.id, e.id);
            assert_eq!(p.priority, e.rules.priority);
        }
    }
    let question = "Dans mes fiches uniquement, compare Python 3.13 et Rust 1.80";
    let original = query(&lib, question)?;
    rules(&lib, "Rust 1.80", json!({"enabled":false}))?;
    assert!(!revalidate(dir.path(), &original));
    let t = query(&lib, question)?;
    assert_eq!(t.memory.len(), 1);
    assert_eq!(t.memory[0].title, "Python 3.13/Notes.md");
    Ok(())
}

#[test]
fn relance_sur_une_autre_version_sans_repeter_le_produit() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Storage::open(dir.path())?;
    let lib = Library::new(dir.path(), db.clone());
    for name in [
        "Python 3.11.0",
        "Python 3.12.0",
        "Blender 3.12.0",
        "Blender 3.11.0",
    ] {
        command(
            &lib,
            &json!({"op":"save","path":format!("{name}.txt"),"text":format!("Documentation de {name}")}),
        )?;
    }
    let mut t = query(
        &lib,
        "Dans mes notes uniquement, quelle documentation de Python 3.11.0 ?",
    )?;
    assert_eq!(t.memory.len(), 1);
    t.status = "done".into();
    db.begin(&t, "")?;
    db.update(&t)?;
    for (q, product) in [
        ("Et pour la version 3.12.0 ?", "Python 3.12.0"),
        ("Et Blender 3.11.0 ?", "Blender 3.11.0"),
    ] {
        let mut next = Turn::new(t.thread.clone(), q.into(), Mode::Chat, Model::Small);
        lib.prepare(&mut next, &CancellationToken::new())?;
        assert_eq!(next.memory.len(), 1);
        assert!(next.memory[0].excerpt.contains(product));
    }
    Ok(())
}
