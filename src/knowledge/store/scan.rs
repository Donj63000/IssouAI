//! Les notifications accélèrent la détection. Je refais aussi l'inventaire pour
//! les changements hors ligne, les renommages et les notifications perdues.
use super::*;
use std::os::windows::fs::MetadataExt;
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

struct Inventory<'a> {
    db: &'a Connection,
    old: &'a Tree,
    by_identity: HashMap<&'a str, &'a Node>,
    invalid: &'a HashSet<String>,
    fresh: Tree,
    used: HashSet<String>,
    warnings: Vec<Entry>,
    now: i64,
}

impl Inventory<'_> {
    fn record(&mut self, n: Node) -> Result<()> {
        ensure!(
            self.used.insert(n.id.clone()),
            "Deux éléments désignent le même fichier. Actualise la mémoire."
        );
        if self.old.get(&n.path) != Some(&n) {
            catalog::put(self.db, &n)?;
        }
        self.fresh.insert(n.path.clone(), n);
        Ok(())
    }

    fn same_parents(&self, before: &str, after: &str) -> bool {
        let mut path = parent(after);
        if parent(before) != path {
            return false;
        }
        loop {
            // Un dossier remplacé peut avoir exactement le même nom. Je vérifie
            // l'identité de tous les parents qui peuvent fournir des réglages.
            if self
                .old
                .get(path)
                .zip(self.fresh.get(path))
                .is_none_or(|(a, b)| a.identity != b.identity)
            {
                return false;
            }
            if path.is_empty() {
                return true;
            }
            path = parent(path);
        }
    }

    fn observed(&self, path: &str, identity: &str, dir: bool) -> Node {
        let existing = self
            .by_identity
            .get(identity)
            .copied()
            .filter(|n| n.dir == dir && !self.used.contains(&n.id));
        let mut node = existing
            .cloned()
            .unwrap_or_else(|| Node::new(path.to_owned(), dir));
        if path.is_empty() && existing.is_none() {
            // Recréer le dossier principal dans Windows ne réactive pas la mémoire.
            node.rules = self
                .old
                .get("")
                .and_then(|n| n.rules.clone())
                .filter(|r| !r.enabled);
        } else if !path.is_empty() && existing.is_some() && !self.same_parents(&node.path, path) {
            node.rules = None;
            node.pending = !dir;
        }
        node.path = path.to_owned();
        node.identity = identity.to_owned();
        node.error.clear();
        node
    }

    fn suspend(&mut self, path: &str, dir: bool, message: &str) -> Result<()> {
        // Un verrou temporaire ne doit pas devenir une suppression ou une
        // autorisation accordée à une nouvelle entrée portant le même nom.
        let mut found = false;
        let previous = self.old;
        let changed = !self.same_parents(path, path);
        let prefix = format!("{path}/");
        let children = previous
            .range(prefix.clone()..)
            .take_while(|(k, _)| k.starts_with(&prefix))
            .map(|(_, n)| n);
        for old in previous.get(path).into_iter().chain(children) {
            if self.used.contains(&old.id) {
                continue;
            }
            let mut n = old.clone();
            if changed {
                n.rules = None;
                n.pending = !n.dir;
            }
            n.error = message.to_owned();
            self.record(n)?;
            found = true;
        }
        if !found {
            let mut n = Node::new(path.to_owned(), dir);
            n.pending = !dir;
            n.error = message.to_owned();
            self.record(n)?;
        }
        Ok(())
    }

    fn file(
        &mut self,
        path: &str,
        absolute: &Path,
        meta: &fs::Metadata,
        force: bool,
    ) -> Result<()> {
        if !force
            && !self.invalid.contains(&path.to_lowercase())
            && let Some(n) = self.old.get(path)
            && !n.dir
            && n.error.is_empty()
            && !self.used.contains(&n.id)
            && n.size == meta.len()
            && n.created == meta.creation_time()
            && n.modified == meta.last_write_time()
        {
            return self.record(n.clone());
        }
        let mut snapshot = Node::default();
        let text = match disk::snapshot(absolute, &mut snapshot) {
            Ok(text) => text,
            Err(e) => return self.suspend(path, false, &e.to_string()),
        };
        let mut n = self.observed(path, &snapshot.identity, false);
        n.size = snapshot.size;
        n.modified = snapshot.modified;
        n.created = snapshot.created;
        if n.hash != snapshot.hash {
            n.hash = snapshot.hash;
            n.rev = platform::id();
            // Un contenu externe, même recopié dans une fiche déjà autorisée,
            // ne doit pas bénéficier automatiquement du Web ou de l'écriture.
            n.pending = true;
            catalog::version(self.db, &n, &text, self.now, "windows")?;
            catalog::trim(self.db, &n.id, effective(&self.fresh, &n).versions)?;
        }
        self.record(n)
    }

    fn directory(&mut self, path: &str, absolute: &Path, force: bool) -> Result<()> {
        let load = || -> Result<_> {
            let guard = disk::pin(absolute)?;
            let id = disk::identity(&guard)?;
            let entries = fs::read_dir(absolute)?.collect::<std::io::Result<Vec<_>>>()?;
            Ok((guard, id, entries))
        };
        let (_guard, identity, entries) = match load() {
            Ok(result) => result,
            Err(e) if path.is_empty() => return Err(e.context("Dossier de mémoire inaccessible.")),
            Err(e) => return self.suspend(path, true, &e.to_string()),
        };
        let n = self.observed(path, &identity, true);
        let force = force
            || self
                .old
                .get(path)
                .is_none_or(|old| old.identity != identity || !old.error.is_empty())
            || self.invalid.contains(&path.to_lowercase());
        self.record(n)?;
        for entry in entries {
            let name = entry.file_name();
            let relative = if path.is_empty() {
                name.to_string_lossy().to_string()
            } else {
                format!("{path}/{}", name.to_string_lossy())
            };
            if name.to_str().is_none() || policy::relative(&relative).is_err() {
                let mut n = Node::new(relative, false);
                n.error = "Nom de fichier incompatible ou chemin trop long.".into();
                self.warnings.push(n.entry(&self.fresh));
                continue;
            }
            let meta = match entry.metadata() {
                Ok(m) => m,
                Err(e) => {
                    self.suspend(&relative, false, &e.to_string())?;
                    continue;
                }
            };
            if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                self.suspend(&relative, meta.is_dir(), "Lien ou jonction refusé.")?;
            } else if meta.is_dir() {
                self.directory(&relative, &entry.path(), force)?;
            } else if disk::allowed(&relative) {
                self.file(&relative, &entry.path(), &meta, force)?;
            }
        }
        Ok(())
    }

    fn missing(&self) -> Result<()> {
        let mut removed = BTreeMap::<&str, &str>::new();
        for n in self.old.values() {
            if self.used.contains(&n.id) {
                continue;
            }
            let batch = removed.get(parent(&n.path)).copied().unwrap_or(&n.id);
            if n.dir && !n.path.is_empty() {
                removed.insert(&n.path, batch);
            }
            // La racine elle-même ne peut jamais être placée dans la corbeille.
            if n.path.is_empty() {
                self.db.execute("DELETE FROM nodes WHERE id=?1", [&n.id])?;
            } else {
                catalog::discard(
                    self.db,
                    n,
                    batch,
                    self.now,
                    effective(self.old, n).days,
                    "windows",
                )?;
            }
        }
        Ok(())
    }
}

impl Store {
    pub(in crate::knowledge) fn scan(&mut self) -> Result<Vec<Entry>> {
        self.recover()?;
        let now = self.now();
        let tx = self.db.transaction()?;
        let mut inventory = Inventory {
            db: &tx,
            old: &self.tree,
            by_identity: self
                .tree
                .values()
                .filter(|n| !n.identity.is_empty())
                .map(|n| (n.identity.as_str(), n))
                .collect(),
            invalid: &self.invalid,
            fresh: Tree::new(),
            used: HashSet::new(),
            warnings: Vec::new(),
            now,
        };
        inventory.directory("", &self.root, false)?;
        inventory.missing()?;
        catalog::expire(&tx, now)?;
        let Inventory {
            fresh, warnings, ..
        } = inventory;
        tx.commit()?;
        self.invalid.clear();
        self.ids = fresh
            .values()
            .map(|n| (n.id.clone(), n.path.clone()))
            .collect();
        self.tree = fresh;
        let mut entries = self
            .tree
            .values()
            .map(|n| n.entry(&self.tree))
            .collect::<Vec<_>>();
        entries.extend(warnings);
        Ok(entries)
    }
}
