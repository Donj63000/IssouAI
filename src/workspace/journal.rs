//! Je prépare le lot entier avant la première publication. Les originaux sont
//! déplacés sur le même volume, sans écrasement. Le reçu durable valide le lot.
use super::profile::Profile;
use super::*;
use std::collections::BTreeSet;

pub(super) const PENDING: &str = "operation.bin";
const RECEIPT: &str = "patch.bin";
const LOT_LIMIT: usize = 4 * 1024 * 1024;

#[derive(Debug, Serialize, Deserialize)]
struct Entry {
    path: String,
    before: Option<String>,
    after: Option<String>,
}
#[derive(Debug, Serialize, Deserialize)]
struct Journal {
    id: String,
    epoch: String,
    publishing: bool,
    entries: Vec<Entry>,
    dirs: Vec<(PathBuf, String)>,
}
#[derive(Serialize, Deserialize)]
struct Receipt {
    id: String,
    epoch: String,
    patch: String,
}

fn revision(path: &Path) -> Result<Option<String>> {
    Ok(bytes(path, FILE_LIMIT)?.map(|b| digest(&b)))
}

fn siblings(path: &Path, id: &str, index: usize) -> (PathBuf, PathBuf) {
    let name = format!(".issou-tx-{id}-{index}");
    (
        path.with_file_name(format!("{name}.new")),
        path.with_file_name(format!("{name}.old")),
    )
}

fn room(path: &Path, needed: u64) -> Result<()> {
    ensure!(
        platform::free_space(path)? > needed + 64 * 1024 * 1024,
        "Espace disque insuffisant pour préparer le patch sans risque pour les originaux."
    );
    Ok(())
}

impl Project {
    pub fn last_patch(&self, data: &Path) -> Result<String> {
        let store = self.authorize(data)?;
        Ok(store
            .read::<Receipt>(RECEIPT)?
            .filter(|r| r.epoch == self.epoch)
            .map(|r| r.patch)
            .unwrap_or_default())
    }
    pub fn apply(&self, data: &Path, changes: Vec<Change>) -> Result<String> {
        let store = self.authorize(data)?;
        ensure!(
            !changes.is_empty() && changes.len() <= 64,
            "Un patch doit contenir de 1 à 64 fichiers."
        );
        let mut paths = BTreeSet::new();
        let mut size = 0;
        let mut batch = Journal {
            id: platform::id(),
            epoch: self.epoch.clone(),
            publishing: false,
            entries: vec![],
            dirs: vec![],
        };
        let mut diff = String::new();
        let mut payloads = Vec::new();
        for change in changes {
            let at = self.location(&change.path, false)?;
            let key = at.path.to_string_lossy().to_lowercase();
            ensure!(paths.insert(key), "Chemin en double dans le patch.");
            let old = text(&at.path)?;
            let before = old.as_ref().map(|s| digest(s.as_bytes()));
            ensure!(
                change.revision == before.as_deref().unwrap_or_default(),
                "Conflit sur {}. Le fichier a changé depuis sa lecture. Relis-le avant de proposer un autre patch.",
                change.path
            );
            ensure!(
                old.is_some() || change.content.is_some(),
                "Suppression d'un fichier inexistant."
            );
            if old == change.content {
                continue;
            }
            if let Some(new) = &change.content {
                check_text(new)?
            }
            size += old.as_ref().map_or(0, String::len)
                + change.content.as_ref().map_or(0, String::len);
            ensure!(
                size <= LOT_LIMIT,
                "Le lot dépasse 4 Mio. Découpe-le en étapes plus petites."
            );
            patch::append(
                &mut diff,
                &change.path,
                old.as_deref(),
                change.content.as_deref(),
            )?;
            let after = change.content.as_ref().map(|s| digest(s.as_bytes()));
            batch.entries.push(Entry {
                path: change.path,
                before,
                after,
            });
            payloads.push(change.content);
        }
        ensure!(
            !batch.entries.is_empty(),
            "Aucune modification dans ce patch."
        );
        let mut keys: Vec<_> = paths.iter().map(|k| format!("{k}\\")).collect();
        keys.sort();
        ensure!(
            !keys.windows(2).any(|p| p[1].starts_with(&p[0])),
            "Un fichier du patch est également utilisé comme dossier."
        );
        room(data, (diff.len() * 4 + size) as u64)?;
        store.write(PENDING, &batch)?;
        let result = self.publish(&store, &mut batch, payloads, &diff);
        if let Err(failure) = result {
            if let Err(rollback) = self.recover(&store) {
                bail!(
                    "Patch interrompu ({failure:#}). Récupération suspendue pour préserver les fichiers : {rollback:#}"
                );
            }
            return Err(failure);
        }
        // Le reçu est durable. Une interruption du nettoyage ne doit jamais
        // déclencher une seconde application du patch.
        self.recover(&store)
            .context("Patch appliqué. Nettoyage à reprendre sans réappliquer le patch.")?;
        Ok(diff)
    }

    fn publish(
        &self,
        store: &Profile,
        batch: &mut Journal,
        payloads: Vec<Option<String>>,
        diff: &str,
    ) -> Result<()> {
        let mut locked = vec![];
        for (i, payload) in payloads.into_iter().enumerate() {
            let item = &batch.entries[i];
            let mut at = self.location(&item.path, false)?;
            for parent in std::mem::take(&mut at.missing) {
                fs::create_dir(&parent)?;
                let f = pin(&parent)?;
                batch.dirs.push((parent.clone(), identity(&parent, &f)?));
                at._guards.push(f);
                store.write(PENDING, batch)?;
            }
            let (new, backup) = siblings(&at.path, &batch.id, i);
            ensure!(
                revision(&new)?.is_none() && revision(&backup)?.is_none(),
                "Fichier de préparation déjà présent."
            );
            if let Some(content) = payload {
                room(at.path.parent().unwrap(), content.len() as u64)?;
                policy::write_new(&new, content.as_bytes())?;
                ensure!(
                    revision(&new)? == item.after,
                    "La copie de préparation a été altérée."
                );
            }
            locked.push(at);
        }
        batch.publishing = true;
        store.write(PENDING, batch)?;
        for (i, (at, item)) in locked.iter().zip(&batch.entries).enumerate() {
            let (new, backup) = siblings(&at.path, &batch.id, i);
            ensure!(
                revision(&at.path)? == item.before,
                "Conflit sur {} pendant la préparation.",
                item.path
            );
            if item.before.is_some() {
                policy::publish(&at.path, &backup)?;
                ensure!(
                    revision(&backup)? == item.before,
                    "Conflit sur {} pendant le remplacement.",
                    item.path
                );
            }
            if item.after.is_some() {
                ensure!(revision(&new)? == item.after, "La copie préparée a changé.");
                policy::publish(&new, &at.path)?;
            }
        }
        for (at, item) in locked.iter().zip(&batch.entries) {
            ensure!(
                revision(&at.path)? == item.after,
                "Modification concurrente de {}.",
                item.path
            );
        }
        store.write(
            RECEIPT,
            &Receipt {
                id: batch.id.clone(),
                epoch: self.epoch.clone(),
                patch: diff.to_owned(),
            },
        )
    }

    pub(super) fn recover(&self, store: &Profile) -> Result<()> {
        let Some(batch) = store.read::<Journal>(PENDING)? else {
            return Ok(());
        };
        ensure!(
            batch.epoch == self.epoch && storage::valid_id(&batch.id),
            "Le périmètre du patch a changé."
        );
        let committed = store
            .read::<Receipt>(RECEIPT)?
            .is_some_and(|r| r.id == batch.id && r.epoch == self.epoch);
        for (i, item) in batch.entries.iter().enumerate().rev() {
            let at = self.location(&item.path, false)?;
            let (new, backup) = siblings(&at.path, &batch.id, i);
            let prev = revision(&backup)?;
            if committed {
                if prev.is_some() {
                    ensure!(
                        prev == item.before,
                        "Sauvegarde modifiée de {}. Je la conserve.",
                        item.path
                    );
                    fs::remove_file(&backup)?;
                }
                continue;
            }
            let staging = revision(&new)?;
            if batch.publishing && (prev.is_some() || item.before.is_none() && staging.is_none()) {
                // Ne jamais retirer un fichier de l'utilisateur arrivé pendant la coupure.
                if let Some(current) = revision(&at.path)? {
                    ensure!(
                        Some(current) == item.after && staging.is_none(),
                        "Conflit externe sur {}. Les deux versions sont conservées.",
                        item.path
                    );
                    policy::publish(&at.path, &new)?;
                    if revision(&new)? != item.after {
                        policy::publish(&new, &at.path)?;
                        bail!("Le fichier {} a changé pendant la récupération.", item.path);
                    }
                }
                if prev.is_some() {
                    policy::publish(&backup, &at.path)?;
                }
            }
            if let Some(found) = revision(&new)? {
                ensure!(
                    !batch.publishing || Some(found) == item.after,
                    "Copie de préparation modifiée pour {}. Je la conserve.",
                    item.path
                );
                fs::remove_file(&new)?;
            }
        }
        if !committed {
            for (dir, id) in batch.dirs.iter().rev() {
                // Je ne retire que les dossiers vides créés par cette transaction.
                if let Ok((path, guards)) = directory(dir) {
                    if identity(&path, guards.last().unwrap())? == *id {
                        drop(guards);
                        let _ = fs::remove_dir(path);
                    }
                }
            }
        }
        store.remove(PENDING)
    }
}

#[cfg(test)]
#[test]
fn coupure_avant_et_apres_le_recu() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let data = tmp.path().join("Data");
    let root = tmp.path().join("Code");
    fs::create_dir(&data)?;
    fs::create_dir(&root)?;
    let p = Project::open(&data, &root)?;
    for committed in [false, true] {
        let file = root.join("lib.rs");
        fs::write(&file, b"ancien")?;
        let journal = Journal {
            id: platform::id(),
            epoch: p.epoch.clone(),
            publishing: true,
            dirs: vec![],
            entries: vec![Entry {
                path: "lib.rs".into(),
                before: Some(digest(b"ancien")),
                after: Some(digest(b"nouveau")),
            }],
        };
        let store = p.authorize(&data)?;
        store.write(PENDING, &journal)?;
        let (_, backup) = siblings(&file, &journal.id, 0);
        fs::rename(&file, &backup)?;
        fs::write(&file, b"nouveau")?;
        if committed {
            store.write(
                RECEIPT,
                &Receipt {
                    id: journal.id,
                    epoch: p.epoch.clone(),
                    patch: "validé".into(),
                },
            )?;
        }
        drop(store);
        let reopened = Project::load(&data, &p.id)?;
        assert_eq!(
            reopened.read("lib.rs")?["content"],
            if committed { "nouveau" } else { "ancien" }
        );
        assert!(!backup.exists());
        assert_eq!(
            reopened.last_patch(&data)?,
            if committed { "validé" } else { "" }
        );
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn panne_au_second_remplacement_annule_le_lot() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let data = tmp.path().join("Profil");
    let root = tmp.path().join("Projet");
    fs::create_dir(&data)?;
    fs::create_dir(&root)?;
    let p = Project::open(&data, &root)?;
    let mut changes = vec![];
    for name in ["premier.rs", "second.rs"] {
        fs::write(root.join(name), b"avant")?;
        changes.push(Change {
            path: name.to_owned(),
            revision: digest(b"avant"),
            content: Some("après".to_owned()),
        });
    }
    // Le second fichier reste lisible pour la préparation mais Windows refuse
    // son déplacement. L'erreur intervient donc après publication du premier.
    let locked = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(root.join("second.rs"))?;
    let error = p.apply(&data, changes).unwrap_err();
    ensure!(
        format!("{error:#}").contains("Impossible de publier le fichier"),
        "{error:#}"
    );
    drop(locked);
    let restored = Project::load(&data, &p.id)?;
    for name in ["premier.rs", "second.rs"] {
        assert_eq!(restored.read(name)?["content"], "avant");
    }
    assert_eq!(fs::read_dir(&root)?.count(), 2);
    assert!(restored.last_patch(&data)?.is_empty());
    assert!(
        restored
            .authorize(&data)?
            .read::<Journal>(PENDING)?
            .is_none()
    );
    Ok(())
}

#[cfg(test)]
#[test]
fn reprise_avec_retouche_externe_conserve_les_deux_versions() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let data = tmp.path().join("Profil");
    let root = tmp.path().join("Projet");
    fs::create_dir(&data)?;
    fs::create_dir(&root)?;
    let p = Project::open(&data, &root)?;
    let journal = Journal {
        id: platform::id(),
        epoch: p.epoch.clone(),
        publishing: true,
        dirs: vec![],
        entries: ["a.rs", "b.rs"]
            .into_iter()
            .map(|name| Entry {
                path: name.into(),
                before: Some(digest(b"avant")),
                after: Some(digest(b"apres")),
            })
            .collect(),
    };
    let store = p.authorize(&data)?;
    store.write(PENDING, &journal)?;
    let first = root.join("a.rs");
    let second = root.join("b.rs");
    let (_, backup) = siblings(&first, &journal.id, 0);
    let (staged, _) = siblings(&second, &journal.id, 1);
    // La coupure survient entre les deux publications. Une autre personne
    // retouche ensuite la première source avant de rouvrir le projet.
    fs::write(&backup, b"avant")?;
    fs::write(&first, b"apres")?;
    fs::write(&second, b"avant")?;
    fs::write(&staged, b"apres")?;
    drop(store);
    fs::write(&first, b"retouche manuelle")?;
    for _ in 0..2 {
        let error = Project::load(&data, &p.id).unwrap_err();
        ensure!(
            format!("{error:#}").contains("Conflit externe"),
            "{error:#}"
        );
        assert_eq!(fs::read(&first)?, b"retouche manuelle");
        assert_eq!(fs::read(&backup)?, b"avant");
        assert_eq!(fs::read(&second)?, b"avant");
    }
    assert!(!staged.exists());
    // Je simule la résolution du conflit en mettant la retouche à part,
    // sans modifier le journal ni les originaux préservés.
    fs::rename(&first, root.join("manuel.rs"))?;
    let restored = Project::load(&data, &p.id)?;
    assert_eq!(restored.read("a.rs")?["content"], "avant");
    assert_eq!(restored.read("b.rs")?["content"], "avant");
    assert_eq!(restored.read("manuel.rs")?["content"], "retouche manuelle");
    assert!(!backup.exists());
    assert!(
        restored
            .authorize(&data)?
            .read::<Journal>(PENDING)?
            .is_none()
    );
    Ok(())
}
