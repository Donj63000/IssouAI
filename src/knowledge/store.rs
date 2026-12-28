//! Les documents de la bibliothèque restent des fichiers Windows ordinaires.
//! Le catalogue garde les identités, les droits et les révisions réellement observées.
//! Il ne dépend ni de l'index de recherche ni de la base des conversations.
use super::{Entry, FOLDER, MAX_BYTES, Rules};
use crate::{platform, policy, storage};
use anyhow::{Context, Result, bail, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::path::{Path, PathBuf};

mod catalog;
mod commands;
mod disk;
pub(super) use disk::check_regular;
mod journal;
mod scan;
#[cfg(test)]
mod tests;

type Tree = BTreeMap<String, Node>;
const DAY_MS: i64 = 86_400_000;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Node {
    id: String,
    path: String,
    dir: bool,
    identity: String,
    size: u64,
    modified: u64,
    created: u64,
    // Deux passages A → B → A ont le même texte mais pas la même révision.
    rev: String,
    hash: String,
    rules: Option<Rules>,
    pending: bool,
    error: String,
}

fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(p, _)| p)
}

fn within(path: &str, dir: &str) -> bool {
    dir.is_empty() || path == dir || path.strip_prefix(dir).is_some_and(|s| s.starts_with('/'))
}

fn effective(tree: &Tree, node: &Node) -> Rules {
    let mut current = node;
    let mut own = None;
    let mut enabled = true;
    loop {
        if let Some(r) = &current.rules {
            enabled &= r.enabled;
            own.get_or_insert(r);
        }
        enabled &= current.error.is_empty();
        if current.path.is_empty() {
            break;
        }
        let Some(next) = tree.get(parent(&current.path)).filter(|n| n.dir) else {
            enabled = false;
            break;
        };
        current = next;
    }
    let mut r = own.cloned().unwrap_or_default();
    r.enabled = enabled;
    if node.pending || !enabled {
        r.web = false;
        r.keywords = None;
        r.write = "read".to_owned();
    }
    r
}

impl Node {
    fn new(path: String, dir: bool) -> Self {
        Self {
            id: platform::id(),
            path,
            dir,
            rev: platform::id(),
            ..Default::default()
        }
    }

    fn entry(&self, tree: &Tree) -> Entry {
        Entry {
            id: self.id.clone(),
            path: self.path.clone(),
            dir: self.dir,
            rev: self.rev.clone(),
            rules: effective(tree, self),
            inherited: self.rules.is_none() && !self.path.is_empty(),
            pending: self.pending,
            size: self.size,
            error: self.error.clone(),
        }
    }

    fn check(&self, rev: &str) -> Result<()> {
        ensure!(
            self.error.is_empty(),
            "Élément indisponible. Actualise la mémoire."
        );
        ensure!(
            self.rev == rev,
            "Conflit de révision. Conserve ton brouillon et compare avec la version sur le disque."
        );
        Ok(())
    }
}

pub(super) struct Store {
    root: PathBuf,
    staging: PathBuf,
    db: Connection,
    tree: Tree,
    ids: HashMap<String, String>,
    invalid: HashSet<String>,
    // Je maintiens le verrou de profil tant que ce catalogue est utilisé.
    _lock: File,
    _profile: Vec<File>,
    #[cfg(test)]
    clock: Option<i64>,
}

impl Store {
    pub(super) fn open(root: &Path) -> Result<Self> {
        let profile = disk::pin_profile(root)?;
        let staging = policy::checked_dir(root, "Mémoire interne")?;
        let mut guards = profile;
        guards.push(disk::pin(&staging)?);
        let lock = disk::lock(&staging.join("verrou"))?;
        let library = policy::checked_dir(root, FOLDER)?;
        let db = catalog::open(&staging)?;
        let mut store = Store {
            root: library,
            staging,
            db,
            tree: Tree::new(),
            ids: HashMap::new(),
            invalid: HashSet::from([String::new()]),
            _lock: lock,
            _profile: guards,
            #[cfg(test)]
            clock: None,
        };
        store.reload()?;
        store.recover()?;
        Ok(store)
    }

    fn now(&self) -> i64 {
        #[cfg(test)]
        if let Some(now) = self.clock {
            return now;
        }
        chrono::Utc::now().timestamp_millis()
    }

    fn get(&self, id: &str) -> Result<&Node> {
        self.ids
            .get(id)
            .and_then(|path| self.tree.get(path))
            .context("Élément de mémoire introuvable.")
    }

    pub(super) fn invalidate(&mut self, path: &str) {
        let key = path.replace('\\', "/").to_lowercase();
        if key.is_empty() || self.invalid.len() > 4096 {
            self.invalid.clear();
            self.invalid.insert(String::new());
        } else if !self.invalid.contains("") {
            self.invalid.insert(key);
        }
    }

    pub(super) fn read_current(&self, id: &str, rev: &str) -> Result<String> {
        let node = self.get(id)?;
        node.check(rev)?;
        ensure!(!node.dir, "Ce dossier n’est pas une fiche.");
        let _guards = self.lock_parents(&node.path)?;
        disk::verify_file(&self.root.join(&node.path), node)
    }

    fn lock_parents(&self, path: &str) -> Result<Vec<File>> {
        let guards = disk::parents(&self.root, path)?;
        let mut name = parent(path);
        for dir in guards.iter().rev() {
            let node = self.tree.get(name).context("Dossier déplacé ou retiré.")?;
            ensure!(
                node.dir && node.error.is_empty() && node.identity == disk::identity(dir)?,
                "Le dossier a été remplacé. Actualise la mémoire pour vérifier les droits."
            );
            name = parent(name);
        }
        Ok(guards)
    }

    pub(super) fn read(&self, id: &str, rev: &str) -> Result<String> {
        ensure!(!rev.is_empty(), "Révision manquante.");
        if self.get(id).is_ok_and(|n| n.rev == rev) {
            self.read_current(id, rev)
        } else {
            catalog::body(&self.db, id, rev)
        }
    }
}
