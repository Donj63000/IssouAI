use super::*;

fn initial() -> Result<(tempfile::TempDir, Storage, Snapshot)> {
    let dir = tempfile::tempdir()?;
    let db = Storage::open(dir.path())?;
    let mut profile = db.profiles(None)?;
    profile.large.context = 32768;
    profile.general = "MARQUEUR_ENTREPRISE".into();
    db.save_profiles(&profile)?;
    let snapshot = db.gm_snapshot()?;
    Ok((dir, db, snapshot))
}

#[test]
fn migration_catalogue_et_secours_9b_27b_puis_sauvegarde_4b() -> Result<()> {
    let (dir, db, initial) = initial()?;
    let mut prefs = initial.profiles.clone();
    prefs.small.threads = 9;
    let before = db.gm_preferences(0, prefs)?;
    // Je reconstitue un catalogue antérieur au 4B avec un historique 9B
    // et une copie de secours signée sur le JSON d'origine.
    let mut legacy = json!(before);
    for key in ["profiles", "book"] {
        legacy[key].as_object_mut().unwrap().remove("light");
    }
    let mut conn = db.connect()?;
    put(&conn, SETTINGS, &legacy["profiles"].to_string())?;
    put(&conn, STORE, &legacy["book"].to_string())?;
    let raw = legacy.to_string();
    let backup = format!("{:x}\n{raw}", Sha256::digest(raw.as_bytes()));
    put(&conn, BACKUP, &backup)?;
    let migrated = db.gm_snapshot()?;
    assert_eq!(migrated.book.small, before.book.small);
    assert_eq!(migrated.book.large, before.book.large);
    assert_eq!(migrated.book.light.initial.stamp, 0);
    assert_eq!(migrated.profiles.light, Profiles::default().light);
    assert_eq!(migrated, Snapshot::previous(&conn)?);
    assert_eq!(read(&conn, BACKUP)?, Some(backup));
    let restored = recover(&mut conn, &migrated, Some(before.revision()))?;

    let mut light = restored.share(Model::Light, "")?;
    light.tuning.threads = 3;
    light.limits.memory_passages = 2;
    let raw = serde_json::to_string(&light)?;
    assert!(Share::parse(&raw, Model::Small).is_err());
    assert!(Share::parse(&raw, Model::Large).is_err());
    let saved = db.gm_update(restored.revision(), "Réglage 4B", |s| {
        s.change(
            "save",
            Model::Light,
            &json!({}),
            Some(Share::parse(&raw, Model::Light)?),
        )
    })?;
    assert_eq!(saved.share(Model::Light, "")?, light);
    assert_eq!(saved.book.light.history.len(), 1);
    assert_eq!(saved.book.light.revision, saved.revision());
    assert_eq!(saved.book.small, before.book.small);
    assert_eq!(saved.book.large, before.book.large);
    assert_eq!(Snapshot::previous(&conn)?, restored);
    assert_eq!(Storage::open(dir.path())?.gm_snapshot()?, saved);
    let back = recover(&mut conn, &restored, Some(saved.revision()))?;
    assert_eq!(back.profiles, before.profiles);
    assert_eq!(back.limits(Model::Light), restored.limits(Model::Light));
    assert_eq!(Snapshot::previous(&conn)?, saved);
    Ok(())
}

#[test]
fn historique_confirmer_reouvrir_restaurer_et_preserver_autre_modele() -> Result<()> {
    let (dir, db, first) = initial()?;
    assert!(read(&db.connect()?, STORE)?.is_some());
    assert_eq!(first, Snapshot::previous(&db.connect()?)?);
    let mut a = first.share(Model::Large, "")?;
    a.tuning.context = 262144;
    a.tuning.threads = 8;
    a.limits.memory_passages = 3;
    let add = |s: &mut Snapshot| {
        s.change(
            "create",
            Model::Large,
            &json!({"name":"Grand contexte"}),
            Some(a.clone()),
        )
    };
    let saved = db.gm_update(0, "Création", add)?;
    assert_eq!(saved.profiles, first.profiles);
    assert!(db.gm_update(0, "Périmé", add).is_err());
    assert!(db.gm_update(1, "Doublon", add).is_err());
    let id = saved.view(Model::Large)["profiles"][0]["id"].clone();
    let v = json!({"id":id});
    let applied = db.gm_update(1, "Application", |s| {
        s.change("save", Model::Large, &v, Some(a.clone()))
    })?;
    assert_eq!(applied.profiles.small, first.profiles.small);
    assert_eq!(applied.profiles.general, first.profiles.general);
    assert_eq!(applied.view(Model::Large)["active"], id);
    assert_eq!(
        applied.view(Model::Large)["history"][0]["tuning"]["context"],
        32768
    );
    assert_eq!(applied.limits(Model::Large).memory_passages, 3);
    assert_eq!(applied.profiles.large.context, 262144);
    assert!(
        db.gm_update(2, "Retrait", |s| s.change("delete", Model::Large, &v, None))
            .is_err()
    );
    let db = Storage::open(dir.path())?;
    assert_eq!(applied, db.gm_snapshot()?);
    let restored = db.gm_update(2, "Restauration", |s| {
        s.change("restore", Model::Large, &json!({"id":"initial"}), None)
    })?;
    assert_eq!(restored.profiles, first.profiles);
    assert_eq!(restored.limits(Model::Large), first.limits(Model::Large));
    assert_eq!(restored.revision(), 3);
    assert_eq!(
        restored.view(Model::Large)["history"][0]["tuning"]["context"],
        262144
    );
    assert_eq!(restored.view(Model::Small)["history"], json!([]));
    let copied = db.gm_update(3, "Copie", |s| {
        s.change(
            "duplicate",
            Model::Large,
            &json!({"id":id,"name":"Copie"}),
            None,
        )
    })?;
    assert_eq!(copied.book.large.profiles.len(), 2);
    let renamed = db.gm_update(4, "Nom", |s| {
        s.change(
            "rename",
            Model::Large,
            &json!({"id":id,"name":"Contexte"}),
            None,
        )
    })?;
    assert_eq!(
        renamed.book.large.named(id.as_str().unwrap())?.name,
        "Contexte"
    );
    let deleted = db.gm_update(5, "Retrait", |s| s.change("delete", Model::Large, &v, None))?;
    assert_eq!(deleted.book.large.profiles.len(), 1);
    Ok(())
}
#[test]
fn partage_strict_inactif_et_sans_informations_privees() -> Result<()> {
    let (_dir, db, s) = initial()?;
    let raw = serde_json::to_string(&s.share(Model::Large, "")?)?;
    assert!(!raw.contains("MARQUEUR") && !raw.contains("general") && !raw.contains("gm"));
    assert!(Share::parse(&raw, Model::Small).is_err());
    assert!(Share::parse(&raw[..raw.len() - 1], Model::Large).is_err());
    assert!(Share::parse(&" ".repeat(32769), Model::Large).is_err());
    for (ptr, value) in [
        ("/tuning/threads", json!(0)),
        ("/limits/webQueries", json!(9)),
        ("/version", json!(2)),
        ("/tuning/device", json!("C:/secret")),
        ("/tuning/temperature", json!("0.5")),
    ] {
        let mut v: Value = serde_json::from_str(&raw)?;
        *v.pointer_mut(ptr).unwrap() = value;
        assert!(Share::parse(&v.to_string(), Model::Large).is_err(), "{ptr}");
    }
    let mut v: Value = serde_json::from_str(&raw)?;
    v["limits"]["private"] = json!("contenu");
    assert!(Share::parse(&v.to_string(), Model::Large).is_err());
    let copy = Share::parse(&raw, Model::Large)?;
    let r = db.gm_update(0, "Import", |s| {
        s.change(
            "import",
            Model::Large,
            &json!({"name":"Partagé"}),
            Some(copy),
        )
    })?;
    assert_eq!(r.profiles, s.profiles);
    assert!(r.book.large.active.is_empty());
    assert_eq!(r.book.large.profiles.len(), 1);
    Ok(())
}

#[test]
fn secours_repare_configuration_sans_ouvrir_les_tours_et_sans_perdre_le_catalogue() -> Result<()> {
    use crate::storage::{Mode, Turn};
    let (_dir, db, s) = initial()?;
    let turn = Turn::new("".into(), "PRIVE".into(), Mode::Chat, Model::Small);
    db.begin(&turn, "")?;
    let mut p = s.profiles.clone();
    p.large.context = 131072;
    db.gm_preferences(0, p)?;
    let mut conn = db.connect()?;
    let back = Snapshot::previous(&conn)?;
    assert_eq!(back.profiles, s.profiles);
    put(&conn, SETTINGS, "{}incomplet")?;
    assert!(db.gm_snapshot().is_err());
    assert!(db.gm_preferences(1, Profiles::default()).is_err());
    let restored = recover(&mut conn, &back, None)?;
    assert_eq!(db.gm_snapshot()?, restored);
    assert_eq!(restored.profiles, s.profiles);
    assert_eq!(restored.revision(), 2);
    assert_eq!(db.turn(&turn.id)?.status, "running");
    assert_eq!(
        read(&conn, "gm.damaged.profiles.v1")?.as_deref(),
        Some("{}incomplet")
    );
    put(&conn, BACKUP, "test\ncontenu altéré")?;
    assert!(recover(&mut conn, &back, Some(2)).is_err());
    assert_eq!(db.gm_snapshot()?, restored);
    Ok(())
}

#[test]
fn interruption_ecriture_conserve_ensemble_et_sauvegarde() -> Result<()> {
    let (_dir, db, s) = initial()?;
    let mut p = s.profiles.clone();
    p.large.context = 65536;
    let saved = db.gm_preferences(0, p.clone())?;
    let before = Snapshot::previous(&db.connect()?)?;
    db.connect()?.execute_batch("CREATE TRIGGER panne BEFORE INSERT ON config WHEN NEW.key='gm.v1' BEGIN SELECT RAISE(ABORT,'disque plein'); END;")?;
    p.large.context = 131072;
    assert!(db.gm_preferences(1, p).is_err());
    assert_eq!(db.gm_snapshot()?, saved);
    assert_eq!(Snapshot::previous(&db.connect()?)?, before);
    Ok(())
}
