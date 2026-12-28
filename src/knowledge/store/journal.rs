//! Je prépare les octets hors de la bibliothèque, puis j'inscris l'opération
//! avant la première modification visible. Une reprise constate ce qui a été
//! publié sur le disque. Elle ne rejoue jamais une écriture du modèle.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Kind {
    New,
    Save,
    Copy,
    Move,
    Remove,
    Restore,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Plan {
    pub kind: Kind,
    pub before: Vec<Node>,
    pub after: Vec<Node>,
    pub origin: String,
    pub operation: String,
    pub request: String,
    token: String,
    stamp: i64,
    days: u32,
}

impl Plan {
    pub(super) fn new(kind: Kind, before: Vec<Node>, after: Vec<Node>, origin: &str) -> Self {
        Self {
            kind,
            before,
            after,
            origin: origin.to_owned(),
            operation: String::new(),
            request: String::new(),
            token: platform::id(),
            stamp: 0,
            days: 30,
        }
    }

    fn result(&self) -> Value {
        if let Some(node) = self.after.first() {
            json!({"id": node.id, "rev": node.rev})
        } else {
            json!({})
        }
    }

    fn staged(&self) -> bool {
        matches!(
            self.kind,
            Kind::New | Kind::Copy | Kind::Restore | Kind::Save
        )
    }

    fn backup(&self) -> bool {
        matches!(self.kind, Kind::Save | Kind::Remove)
    }

    fn temporary(&self, store: &Store, backup: bool) -> PathBuf {
        let suffix = if backup { "avant" } else { "nouveau" };
        store.staging.join(format!("{}.{suffix}", self.token))
    }

    fn check(&self) -> Result<()> {
        ensure!(
            storage::valid_id(&self.token),
            "Journal de mémoire invalide."
        );
        for group in [&self.before, &self.after] {
            for n in group {
                policy::relative(&n.path)?;
                ensure!(
                    within(&n.path, &group[0].path)
                        && (n.dir || disk::allowed(&n.path))
                        && storage::valid_id(&n.id)
                        && n.error.is_empty(),
                    "Élément du journal incompatible."
                );
            }
        }
        ensure!(
            (!self.before.is_empty() || matches!(self.kind, Kind::New | Kind::Restore))
                && (!self.after.is_empty() || self.kind == Kind::Remove)
                && (self.kind != Kind::Copy || self.before.len() == self.after.len()),
            "Journal de mémoire incomplet."
        );
        Ok(())
    }

    fn stage(&mut self, store: &Store, text: Option<&str>) -> Result<()> {
        if !self.staged() {
            return Ok(());
        }
        let base = self.temporary(store, false);
        ensure!(
            !disk::exists(&base)?,
            "Une copie de préparation existe déjà."
        );
        let top = self.after[0].path.clone();
        let mut guards = Vec::new();
        for (i, n) in self.after.iter_mut().enumerate() {
            let at = placed(&base, &top, &n.path);
            if n.dir {
                fs::create_dir(&at)?;
                let dir = disk::pin(&at)?;
                n.identity = disk::identity(&dir)?;
                guards.push(dir);
            } else {
                let body = match self.kind {
                    Kind::Copy => disk::verified_text(&store.root, &self.before[i])?,
                    Kind::Restore => catalog::body(&store.db, &n.id, &n.rev)?,
                    _ => text.context("Texte de la fiche manquant.")?.to_owned(),
                };
                disk::validate(body.as_bytes())?;
                policy::write_new(&at, body.as_bytes())?;
                ensure!(
                    disk::snapshot(&at, n)? == body,
                    "La copie de préparation ne correspond pas à la fiche."
                );
                n.rev = platform::id();
            }
        }
        Ok(())
    }

    fn publish(&self, store: &Store) -> Result<()> {
        let mut guards = Vec::new();
        for n in self.before.first().into_iter().chain(self.after.first()) {
            guards.extend(store.lock_parents(&n.path)?);
        }
        if let Some(old) = self.before.first() {
            let path = store.root.join(&old.path);
            check_group(&path, &self.before)?;
            if self.backup() {
                let backup = self.temporary(store, true);
                policy::publish(&path, &backup)?;
                check_group(&backup, &self.before)?;
            }
        }
        if let Some(new) = self.after.first() {
            let from = if self.kind == Kind::Move {
                store.root.join(&self.before[0].path)
            } else {
                self.temporary(store, false)
            };
            // MoveFileW refuse de remplacer un homonyme apparu entre-temps.
            policy::publish(&from, &store.root.join(&new.path))?;
        }
        Ok(())
    }

    fn commit(&self, store: &mut Store) -> Result<()> {
        let _guards = if let Some(new) = self.after.first() {
            let guards = store.lock_parents(&new.path)?;
            check_group(&store.root.join(&new.path), &self.after)?;
            guards
        } else {
            check_group(&self.temporary(store, true), &self.before)?;
            Vec::new()
        };
        let tx = store.db.transaction()?;
        if self.kind == Kind::Remove {
            let batch = &self.before[0].id;
            for old in &self.before {
                catalog::discard(&tx, old, batch, self.stamp, self.days, &self.origin)?;
            }
        }
        if self.kind == Kind::Restore {
            tx.execute("DELETE FROM trash WHERE batch=?1", [&self.after[0].id])?;
        }
        let mut folders = BTreeMap::new();
        for n in &self.after {
            catalog::put(&tx, n)?;
            let settings = n
                .rules
                .clone()
                .or_else(|| folders.get(parent(&n.path)).cloned())
                .or_else(|| {
                    store
                        .tree
                        .get(parent(&n.path))
                        .map(|d| effective(&store.tree, d))
                })
                .unwrap_or_default();
            if n.dir {
                folders.insert(n.path.clone(), settings);
            } else if self.kind != Kind::Move {
                let text = disk::verified_text(&store.root, n)?;
                catalog::version(&tx, n, &text, self.stamp, &self.origin)?;
                catalog::trim(&tx, &n.id, settings.versions)?;
            }
        }
        if !self.operation.is_empty() {
            let n = self.after.first().context("Cible d’écriture absente.")?;
            tx.execute(
                "INSERT INTO receipts(operation,request,id,rev) VALUES(?1,?2,?3,?4)",
                params![self.operation, self.request, n.id, n.rev],
            )?;
            tx.execute(
                "DELETE FROM write_targets WHERE operation=?1",
                [&self.operation],
            )?;
        }
        tx.execute("UPDATE journal SET done=1 WHERE id=1", [])?;
        tx.commit()?;
        Ok(())
    }

    fn published(&self, store: &Store) -> Result<bool> {
        if let Some(new) = self.after.first() {
            let _guard = store.lock_parents(&new.path)?;
            let path = store.root.join(&new.path);
            if !disk::exists(&path)? {
                return Ok(false);
            }
            // Une édition externe peut avoir pris la place de l'ancienne fiche.
            // Dans ce cas l'inventaire Windows décidera de sa nouvelle révision.
            Ok(check_group(&path, &self.after).is_ok())
        } else {
            let backup = self.temporary(store, true);
            Ok(disk::exists(&backup)? && check_group(&backup, &self.before).is_ok())
        }
    }

    fn cleanup(&self, store: &Store, committed: bool) -> Result<()> {
        if self.backup() {
            let backup = self.temporary(store, true);
            if disk::exists(&backup)? {
                let old = &self.before[0];
                if !committed {
                    let _guard = store.lock_parents(&old.path)?;
                    let source = store.root.join(&old.path);
                    if !disk::exists(&source)? {
                        // La sauvegarde reste l'original, même si Windows a modifié
                        // ses octets juste avant le déplacement.
                        policy::publish(&backup, &source)?;
                    }
                }
                remove_known(&backup, &self.before)?;
            }
        }
        if self.staged() {
            remove_known(&self.temporary(store, false), &self.after)?;
        }
        store.db.execute("DELETE FROM journal WHERE id=1", [])?;
        Ok(())
    }
}

fn placed(base: &Path, root: &str, path: &str) -> PathBuf {
    if path == root {
        base.to_owned()
    } else {
        base.join(&path[root.len() + 1..])
    }
}

// Un répertoire peut également contenir des photos ou des fichiers temporaires
// étrangers. Je refuse de les déplacer ou de les supprimer avec les fiches.
fn check_group(base: &Path, nodes: &[Node]) -> Result<()> {
    let top = &nodes[0].path;
    let expected: HashSet<_> = nodes.iter().map(|n| n.path.as_str()).collect();
    let mut guards = Vec::new();
    for n in nodes {
        let at = placed(base, top, &n.path);
        if n.dir {
            let guard = disk::pin(&at)?;
            ensure!(
                disk::identity(&guard)? == n.identity,
                "Le dossier a été remplacé dans Windows."
            );
            guards.push(guard);
            for item in fs::read_dir(at)? {
                let name = item?
                    .file_name()
                    .into_string()
                    .map_err(|_| anyhow::anyhow!("Nom de fichier incompatible."))?;
                ensure!(
                    expected.contains(format!("{}/{name}", n.path).as_str()),
                    "Ce dossier contient des fichiers inconnus ou non pris en charge. Actualise-le ou déplace-les dans Windows."
                );
            }
        } else {
            disk::verify_file(&at, n)?;
        }
    }
    Ok(())
}

fn remove_known(base: &Path, nodes: &[Node]) -> Result<()> {
    if !disk::exists(base)? {
        return Ok(());
    }
    let top = &nodes[0].path;
    for n in nodes.iter().rev() {
        let at = placed(base, top, &n.path);
        let _locks = if &n.path != top {
            match disk::parents(base, &n.path[top.len() + 1..]) {
                Ok(locks) => locks,
                // Une reprise peut avoir déjà terminé tout le sous-dossier.
                Err(e)
                    if e.downcast_ref::<std::io::Error>()
                        .is_some_and(|io| io.kind() == std::io::ErrorKind::NotFound) =>
                {
                    continue;
                }
                Err(e) => return Err(e),
            }
        } else {
            Vec::new()
        };
        if !disk::exists(&at)? {
            continue;
        }
        if n.dir {
            ensure!(
                disk::identity(&disk::pin(&at)?)? == n.identity,
                "Le dossier temporaire a changé."
            );
            fs::remove_dir(at)?;
        } else {
            disk::verify_file(&at, n)?;
            fs::remove_file(at)?;
        }
    }
    Ok(())
}

impl Store {
    pub(super) fn recover(&mut self) -> Result<()> {
        let row: Option<(String, bool)> = self
            .db
            .query_row("SELECT plan,done FROM journal WHERE id=1", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?;
        if let Some((raw, done)) = row {
            let plan: Plan = serde_json::from_str(&raw)?;
            plan.check()?;
            let committed = done || plan.published(self)?;
            if committed && !done {
                plan.commit(self)?;
            }
            plan.cleanup(self, committed)?;
            self.reload()?;
            self.invalidate("");
        }
        Ok(())
    }

    pub(super) fn execute(&mut self, mut plan: Plan, text: Option<&str>) -> Result<Value> {
        plan.check()?;
        plan.stamp = self.now();
        if plan.kind == Kind::Remove {
            plan.days = plan
                .before
                .iter()
                .map(|n| effective(&self.tree, n).days)
                .max()
                .unwrap_or(30);
        }
        let prepare = plan.stage(self, text).and_then(|_| {
            self.db.execute(
                "INSERT INTO journal(id,plan,done) VALUES(1,?1,0)",
                [serde_json::to_string(&plan)?],
            )?;
            Ok(())
        });
        if let Err(e) = prepare {
            if plan.staged() {
                let _ = remove_known(&plan.temporary(self, false), &plan.after);
            }
            return Err(e.context("Préparation impossible. L’original n’a pas été modifié."));
        }
        if let Err(e) = plan.publish(self) {
            self.recover()?;
            return Err(e.context(
                "Conflit de sauvegarde. Conserve ton brouillon et actualise la mémoire.",
            ));
        }
        plan.commit(self)?;
        plan.cleanup(self, true)?;
        self.reload()?;
        Ok(plan.result())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coupure_aux_etapes_du_remplacement() -> Result<()> {
        for phase in 0..=3 {
            let dir = tempfile::tempdir()?;
            let mut store = Store::open(dir.path())?;
            store.scan()?;
            let path = "Essai.txt";
            let old = store.command(&json!({"op":"save","path":path,"text":"avant"}))?;
            let node = store.get(old["id"].as_str().unwrap())?.clone();
            let mut p = Plan::new(Kind::Save, vec![node.clone()], vec![node], "user");
            p.stage(&store, Some("après"))?;
            store.db.execute(
                "INSERT INTO journal(id,plan,done) VALUES(1,?1,0)",
                [serde_json::to_string(&p)?],
            )?;
            // Je ferme le profil avant le premier déplacement, entre les deux
            // renommages, après la publication, puis après la transaction SQLite.
            if phase == 1 {
                policy::publish(&store.root.join(path), &p.temporary(&store, true))?;
            }
            if phase >= 2 {
                p.publish(&store)?;
            }
            if phase == 3 {
                p.commit(&mut store)?;
            }
            drop(store);
            for _ in 0..2 {
                let mut store = Store::open(dir.path())?;
                let entries = store.scan()?;
                let file = entries.iter().find(|e| e.path == path).unwrap();
                assert_eq!(file.id, old["id"].as_str().unwrap(), "phase {phase}");
                assert_eq!(
                    store.read_current(&file.id, &file.rev)?,
                    if phase >= 2 { "après" } else { "avant" }
                );
                assert_eq!(
                    store.history(&file.id)?["items"].as_array().unwrap().len(),
                    if phase >= 2 { 2 } else { 1 }
                );
                assert!(
                    !p.temporary(&store, true).exists() && !p.temporary(&store, false).exists()
                );
            }
        }
        Ok(())
    }

    #[test]
    fn reprise_du_nettoyage_d_un_sous_dossier_deja_retire() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut store = Store::open(dir.path())?;
        let path = "Menus/Été/Recette.txt";
        fs::create_dir_all(store.root.join("Menus/Été"))?;
        fs::write(store.root.join(path), "Farine")?;
        store.scan()?;
        let branch = store
            .tree
            .values()
            .filter(|n| within(&n.path, "Menus"))
            .cloned()
            .collect();
        let mut plan = Plan::new(Kind::Remove, branch, Vec::new(), "user");
        plan.stamp = store.now();
        store.db.execute(
            "INSERT INTO journal(id,plan,done) VALUES(1,?1,0)",
            [serde_json::to_string(&plan)?],
        )?;
        plan.publish(&store)?;
        plan.commit(&mut store)?;
        let backup = plan.temporary(&store, true);
        fs::remove_file(backup.join("Été/Recette.txt"))?;
        fs::remove_dir(backup.join("Été"))?;
        drop(store);

        let mut store = Store::open(dir.path())?;
        store.scan()?;
        assert!(!backup.exists());
        let root = &plan.before[0];
        store.command(&json!({"op":"restore","id":root.id,"rev":root.rev}))?;
        assert_eq!(fs::read_to_string(store.root.join(path))?, "Farine");
        Ok(())
    }

    #[test]
    fn erreur_de_stockage_et_reprise_sans_double_ecriture() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut store = Store::open(dir.path())?;
        store.scan()?;
        let create = json!({"op":"save","path":"Essai.md","text":"texte","operation":"creation-1"});
        // J'injecte une erreur d'écriture dans la base du test, sans remplir le disque.
        store.db.execute_batch(
            "CREATE TEMP TRIGGER echec BEFORE INSERT ON journal
            BEGIN SELECT RAISE(ABORT,'espace insuffisant'); END;",
        )?;
        assert!(store.command(&create).is_err());
        assert!(!store.root.join("Essai.md").exists());
        store.db.execute_batch(
            "DROP TRIGGER echec;
            CREATE TEMP TRIGGER echec BEFORE INSERT ON versions
            BEGIN SELECT RAISE(ABORT,'espace insuffisant'); END;",
        )?;
        assert!(store.command(&create).is_err());
        assert_eq!(fs::read_to_string(store.root.join("Essai.md"))?, "texte");
        drop(store);
        let mut store = Store::open(dir.path())?;
        store.scan()?;
        let result = store.command(&create)?;
        assert_eq!(
            store.history(result["id"].as_str().unwrap())?["items"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        Ok(())
    }
}
