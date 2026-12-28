//! Je reprends les textes associés à une édition précise du fil. Le ZIP reste
//! intact et aucun chemin de sortie ne provient de la conversation ou du modèle.
use super::*;
use std::fs;
use std::io::Read;
use std::path::Path;

pub(super) struct Import {
    pub(super) folder: String,
    thread: String,
    files: dev::Files,
}

pub(super) fn source(state: &State, thread: &str, id: &str) -> Result<Import> {
    ensure!(valid_id(thread) && valid_id(id), "Édition Python invalide.");
    let turn = state.db.turn(id)?;
    ensure!(
        turn.thread == thread
            && turn.id == id
            && turn.checkpoint.project.is_empty()
            && !matches!(turn.status.as_str(), "running" | "waiting"),
        "Cette édition ne correspond pas au fil Python."
    );
    // read_program vérifie chaque reçu, le préfixe de l'édition, les noms
    // et les bornes du format historique. Je compare aussi leurs octets au ZIP.
    let files = dev::read_program(&state.root, &turn)?;
    let edition = turn.extra["edition"].as_str().unwrap_or(id);
    let mut archives = turn.files.iter().filter(|f| f.kind == "zip");
    let archive = archives.next().context("Archive Python absente.")?;
    ensure!(
        archives.next().is_none()
            && archive
                .path
                .starts_with(&format!("Projets/{thread}/{edition}/"))
            && archive.size <= 2_000_000
            && turn.files.iter().filter(|f| f.kind == "code").count() == files.len(),
        "Cette édition Python est ambiguë ou trop volumineuse."
    );
    let path = policy::known_file(&state.root, archive)?;
    let mut zip = zip::ZipArchive::new(fs::File::open(path)?)?;
    ensure!(
        zip.len() == files.len(),
        "Le contenu de l’archive ne correspond pas aux sources."
    );
    for (name, body) in &files {
        let entry = zip.by_name(name)?;
        ensure!(
            entry.is_file() && !entry.is_symlink() && entry.size() == body.len() as u64,
            "Entrée Python invalide."
        );
        let mut bytes = Vec::new();
        entry.take(body.len() as u64 + 1).read_to_end(&mut bytes)?;
        ensure!(
            bytes == body.as_bytes(),
            "La source {name} diffère de l’archive."
        );
    }
    Ok(Import {
        folder: format!("Issou-Python-{}", &edition[..8]),
        thread: thread.into(),
        files,
    })
}

impl Import {
    pub(super) fn publish(self, state: &State, parent: &Path) -> Result<Project> {
        state.idle()?;
        ensure!(
            state.db.project(&self.thread)?.is_empty(),
            "Un projet est déjà associé à ce fil."
        );
        ensure!(
            parent.is_absolute() && parent.is_dir(),
            "Choisis un dossier de destination."
        );
        for dir in parent.ancestors() {
            policy::regular(dir)?;
        }
        let dest = policy::safe_join(parent, &self.folder)?;
        // La création est exclusive, même si un dossier vide porte déjà ce nom.
        fs::create_dir(&dest).with_context(||format!("Impossible de créer {}. Choisis un autre emplacement, aucun dossier existant n’est remplacé.",self.folder))?;
        let result = (|| -> Result<Project> {
            let project = Project::open(&state.root, &dest)?;
            let changes = self
                .files
                .iter()
                .map(|(path, body)| Change {
                    path: path.clone(),
                    revision: String::new(),
                    content: Some(body.clone()),
                })
                .collect();
            // Même journal de restauration et mêmes exclusions que dans l'éditeur.
            project.apply(&state.root, changes)?;
            for (name, body) in &self.files {
                ensure!(
                    project.read(name)?["content"].as_str() == Some(body.as_str()),
                    "Relecture de {name} impossible."
                );
            }
            state
                .db
                .bind_project(&self.thread, &project.id)
                .with_context(|| {
                    format!(
                        "Les sources sont dans {}. Rouvre ce dossier depuis le panneau Projet.",
                        self.folder
                    )
                })?;
            let _ = project.save_tabs(vec!["main.py".into()], "main.py".into());
            Ok(project)
        })();
        if result.is_err() {
            // Je ne supprime jamais un dossier non vide, y compris si quelqu'un
            // y a ajouté un fichier pendant la copie ou si la liaison a échoué.
            let _ = fs::remove_dir(&dest);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn edition(root: &Path) -> Result<(Arc<State>, Turn)> {
        let data = root.join("Profil");
        fs::create_dir(&data)?;
        let state = crate::app::tests::etat_test(&data)?;
        let mut t = Turn::new("".into(), "Un programme".into(), Mode::Dev, Model::Small);
        t.status = "done".into();
        let edition = platform::id();
        t.extra = json!({"edition":edition});
        let folder = format!("Projets/{}/{edition}", t.thread);
        let dir = policy::checked_dir(&data, &folder)?;
        let items = vec![
            (
                "main.py".to_string(),
                "print('été')\r\n".as_bytes().to_vec(),
            ),
            ("lib/test.py".to_string(), b"# essai".to_vec()),
        ];
        crate::archive::create(&items, &dir.join("sources.zip"))?;
        t.files.push(policy::record(
            &data,
            &format!("{folder}/sources.zip"),
            "zip",
        )?);
        for (name, body) in items {
            if let Some((part, _)) = name.rsplit_once('/') {
                policy::checked_dir(&dir, part)?;
            }
            policy::write_new(&dir.join(&name), &body)?;
            t.files
                .push(policy::record(&data, &format!("{folder}/{name}"), "code")?);
        }
        state.db.begin(&t, "")?;
        Ok((state, t))
    }

    #[test]
    fn import_sans_ecrasement_et_reouverture() -> Result<()> {
        let d = tempfile::tempdir()?;
        let (s, t) = edition(d.path())?;
        let dest = d.path().join("Dossier choisi");
        fs::create_dir(&dest)?;
        fs::write(dest.join("main.py"), "ancien")?;
        let load = || source(&s, &t.thread, &t.id);
        let collision = dest.join(load()?.folder);
        fs::create_dir(&collision)?;
        assert!(load()?.publish(&s, &dest).is_err());
        assert!(s.db.project(&t.thread)?.is_empty());
        fs::remove_dir(&collision)?;
        let p = load()?.publish(&s, &dest)?;
        assert_eq!(p.read("main.py")?["content"], "print('été')\r\n");
        assert_eq!(p.read("lib/test.py")?["content"], "# essai");
        assert!(!p.root.join("sources.zip").exists());
        assert_eq!(fs::read_to_string(dest.join("main.py"))?, "ancien");
        assert_eq!(Project::load(&s.root, &s.db.project(&t.thread)?)?.id, p.id);
        assert!(load()?.publish(&s, &dest).is_err());
        for item in &t.files {
            policy::known_file(&s.root, item)?;
        }
        Ok(())
    }

    #[test]
    fn import_refuse_fil_etranger_et_edition_alteree() -> Result<()> {
        let d = tempfile::tempdir()?;
        let (s, t) = edition(d.path())?;
        assert!(source(&s, &platform::id(), &t.id).is_err());
        let archive = policy::known_file(&s.root, &t.files[0])?;
        let original = fs::read(&archive)?;
        fs::write(&archive, b"archive invalide")?;
        assert!(source(&s, &t.thread, &t.id).is_err());
        fs::write(&archive, original)?;
        fs::write(policy::known_file(&s.root, &t.files[1])?, b"modification")?;
        assert!(source(&s, &t.thread, &t.id).is_err());
        assert!(s.db.project(&t.thread)?.is_empty());
        Ok(())
    }

    #[test]
    fn import_interrompu_avant_le_patch_preserve_le_dossier() -> Result<()> {
        let d = tempfile::tempdir()?;
        let (s, t) = edition(d.path())?;
        let mut pending = source(&s, &t.thread, &t.id)?;
        let dest = d.path().join("Destination");
        fs::create_dir(&dest)?;
        let child = dest.join(&pending.folder);
        pending
            .files
            .insert("secrets.txt".into(), "interdit".into());
        assert!(pending.publish(&s, &dest).is_err());
        assert!(!child.exists());
        assert!(s.db.project(&t.thread)?.is_empty());
        source(&s, &t.thread, &t.id)?.publish(&s, &dest)?;
        assert!(child.join("main.py").is_file());
        Ok(())
    }
}
