//! Un seul propriétaire par profil. L'interface et les conversations partagent
//! les mêmes révisions et repassent par le contrôle des droits à chaque lecture.
use super::{Entry, FOLDER, Selection, index::Index, store::Store, watch::Watch, writing};
use crate::storage::{Storage, Turn, valid_id};
use anyhow::{Context, Result, ensure};
use rusqlite::OptionalExtension;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex, Weak},
};
use tokio_util::sync::CancellationToken;

mod diagnostics;
mod lookup;
pub(in crate::knowledge) use lookup::prepare;
type Slot = Mutex<Option<Core>>;
static ACTIVE: LazyLock<Mutex<HashMap<PathBuf, Weak<Slot>>>> = LazyLock::new(Default::default);

#[derive(Clone)]
pub(crate) struct Library {
    root: PathBuf,
    db: Storage,
    inner: Arc<Slot>,
}

pub(super) struct Core {
    pub store: Store,
    watch: Option<Watch>,
    pub entries: Vec<Entry>,
    pub index: Option<Index>,
    dirty: bool,
    rebuild: bool,
    root: PathBuf,
    db: Storage,
}

impl Library {
    pub fn new(root: &Path, db: Storage) -> Self {
        let mut active = ACTIVE.lock().unwrap();
        active.retain(|_, v| v.strong_count() > 0);
        let inner = active.get(root).and_then(Weak::upgrade).unwrap_or_default();
        active.insert(root.to_owned(), Arc::downgrade(&inner));
        Self {
            root: root.to_owned(),
            db,
            inner,
        }
    }
    pub(super) fn with<T>(&self, force: bool, f: impl FnOnce(&mut Core) -> Result<T>) -> Result<T> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| anyhow::anyhow!("Catalogue interrompu. Relance IssouAI."))?;
        if guard.is_none() {
            let store = Store::open(&self.root)?;
            *guard = Some(Core {
                store,
                root: self.root.clone(),
                db: self.db.clone(),
                watch: Watch::new(&self.root.join(FOLDER)).ok(),
                entries: vec![],
                index: None,
                dirty: true,
                rebuild: true,
            });
        }
        let core = guard.as_mut().unwrap();
        core.refresh(force)?;
        f(core)
    }
    pub fn select_thread(&self, thread: &str, s: &Selection) -> Result<()> {
        save_choice(&self.db, "thread", thread, s)
    }
    pub fn prepare(&self, t: &mut Turn, cancel: &CancellationToken) -> Result<bool> {
        prepare(self, t, cancel)
    }
    pub fn warm(
        &self,
        cancel: &CancellationToken,
        mut progress: impl FnMut(usize, usize),
    ) -> Result<()> {
        self.with(false, |c| {
            if c.rebuild
                && !cancel.is_cancelled()
                && c.entries.iter().any(|e| !e.dir && e.rules.enabled)
            {
                c.sync_observed(cancel, &mut progress)?;
            }
            Ok(())
        })
    }
    pub fn refresh_export(&self, t: &mut Turn) {
        if t.memory.is_empty() {
            return;
        }
        let _ = self.with(false, |c| {
            let scope = c.scope(t)?;
            for p in &mut t.memory {
                if let Some(e) = c.entries.iter().find(|e| e.id == p.id && scope.permits(e))
                    && c.store.read(&e.id, &p.rev).is_ok()
                {
                    p.title = e.path.clone();
                }
            }
            Ok(())
        });
    }
    pub fn pending(&self, t: &mut Turn) {
        if t.proposal["status"] == "pending" && self.with(false, |c| writing::reload(c, t)).is_err()
        {
            t.proposal = Value::Null;
            t.answer="Cette proposition a expiré. Vérifie la fiche et ses droits avant de renouveler la demande.".into();
        }
    }
}

fn save_choice(db: &Storage, target: &str, key: &str, s: &Selection) -> Result<()> {
    ensure!(
        matches!(target, "thread" | "project") && valid_id(key),
        "Fil ou projet incorrect."
    );
    ensure!(
        matches!(s.mode.as_str(), "off" | "auto" | "custom")
            && s.ids.len() <= 10000
            && s.ids.iter().all(|id| valid_id(id)),
        "Sélection de mémoire incorrecte."
    );
    let k = format!("memory:{target}:{key}");
    if s.mode == "auto" {
        db.connect()?
            .execute("DELETE FROM config WHERE key=?1", [k])?;
    } else {
        db.connect()?.execute(
            "INSERT OR REPLACE INTO config VALUES(?1,?2)",
            [k, serde_json::to_string(s)?],
        )?;
    }
    Ok(())
}

fn choice(db: &Storage, target: &str, key: &str) -> Result<Selection> {
    if key.is_empty() {
        return Ok(Selection::default());
    }
    ensure!(valid_id(key), "Fil ou projet incorrect.");
    let value: Option<String> = db
        .connect()?
        .query_row(
            "SELECT value FROM config WHERE key=?1",
            [format!("memory:{target}:{key}")],
            |r| r.get(0),
        )
        .optional()?;
    Ok(value
        .map(|s| serde_json::from_str(&s))
        .transpose()?
        .unwrap_or_default())
}

pub(super) fn policy_tag(e: &Entry) -> String {
    format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&(&e.id, &e.path, &e.rules, e.pending)).unwrap())
    )
}

pub(super) struct Scope(Option<Vec<String>>);
impl Scope {
    pub fn permits(&self, e: &Entry) -> bool {
        e.rules.enabled
            && e.error.is_empty()
            && self.0.as_ref().is_none_or(|paths| {
                paths.iter().any(|p| {
                    p.is_empty()
                        || &e.path == p
                        || e.path.strip_prefix(p).is_some_and(|s| s.starts_with('/'))
                })
            })
    }
}
impl Core {
    fn refresh(&mut self, force: bool) -> Result<()> {
        match self.watch.as_mut().map(Watch::changes) {
            Some(Ok(paths)) => {
                for path in paths {
                    self.dirty = true;
                    self.store.invalidate(&path)
                }
            }
            _ => {
                self.watch = Watch::new(&self.root.join(FOLDER)).ok();
                self.dirty = true;
                self.store.invalidate("");
            }
        }
        if self.dirty || force {
            self.dirty = true;
            self.entries = self.store.scan()?;
            self.dirty = false;
            self.rebuild = true;
        }
        Ok(())
    }
    pub fn scope(&self, t: &Turn) -> Result<Scope> {
        let (_, s) = self.effective_selection(t)?;
        Ok(self.selected_scope(&s))
    }

    fn effective_selection(&self, t: &Turn) -> Result<(&'static str, Selection)> {
        let thread = choice(&self.db, "thread", &t.thread)?;
        if thread.mode != "auto" {
            return Ok(("thread", thread));
        }
        let project = choice(&self.db, "project", &t.checkpoint.project)?;
        Ok((
            if project.mode == "auto" {
                "auto"
            } else {
                "project"
            },
            project,
        ))
    }

    fn selected_scope(&self, s: &Selection) -> Scope {
        Scope(match s.mode.as_str() {
            "auto" => None,
            "custom" => Some(
                self.entries
                    .iter()
                    .filter(|e| e.dir && s.ids.contains(&e.id) && e.rules.enabled)
                    .map(|e| e.path.clone())
                    .collect(),
            ),
            _ => Some(vec![]),
        })
    }
    pub(super) fn sync(&mut self, cancel: &CancellationToken) -> Result<()> {
        self.sync_observed(cancel, &mut |_, _| {})
    }
    fn sync_observed(
        &mut self,
        cancel: &CancellationToken,
        progress: &mut dyn FnMut(usize, usize),
    ) -> Result<()> {
        if self.index.is_none() {
            self.index = Some(Index::open(&self.root.join("Mémoire interne"))?);
            self.rebuild = true;
        }
        if self.rebuild {
            self.index
                .as_mut()
                .unwrap()
                .sync(&self.store, &self.entries, cancel, progress)?;
            self.rebuild = false;
        } else {
            self.index.as_mut().unwrap().updated = 0;
        }
        Ok(())
    }
    pub fn mutate(&mut self, v: &Value) -> Result<Value> {
        self.dirty = true;
        let result = self.store.command(v)?;
        self.refresh(false)?;
        // La purge, le retrait et la désactivation doivent également retirer
        // les termes de l'index, même sans autre question dans cette session.
        if matches!(v["op"].as_str(), Some("purge" | "remove" | "rules"))
            && self
                .root
                .join("Mémoire interne/memoire-recherche.sqlite3")
                .exists()
        {
            self.sync(&CancellationToken::new())?;
        }
        Ok(result)
    }

    fn citation(&self, v: &Value) -> Result<Value> {
        let t = self.db.turn(field(v, "turn")?)?;
        let i = v["index"]
            .as_u64()
            .context("Numéro de référence manquant.")? as usize;
        let p = t.memory.get(i).context("Version indisponible")?;
        let scope = self.scope(&t)?;
        let e = self
            .entries
            .iter()
            .find(|e| e.id == p.id && !e.dir && scope.permits(e))
            .context("Version indisponible")?;
        let text = self.store.read(&e.id, &p.rev)?;
        let passage = text
            .get(p.first_byte..p.last_byte)
            .context("Version indisponible")?;
        let section = passage
            .lines()
            .take(1)
            .chain(text[..p.first_byte].lines().rev())
            .find_map(|s| {
                s.trim()
                    .strip_prefix('#')
                    .map(|s| s.trim_start_matches('#').trim())
            })
            .unwrap_or("");
        Ok(
            json!({"path":e.path,"section":section,"start":p.start,"end":p.end,"text":passage,"changed":p.rev!=e.rev}),
        )
    }
}

pub(super) fn field<'a>(v: &'a Value, k: &str) -> Result<&'a str> {
    v[k].as_str().with_context(|| format!("Champ absent · {k}"))
}

pub(crate) fn command(lib: &Library, v: &Value) -> Result<Value> {
    let op = field(v, "op")?;
    lib.with(op=="list",|c|{
        match op{
            "scope"|"select"=>{
                let thread=v["thread"].as_str().unwrap_or("");
                let project=v["project"].as_str().unwrap_or("");
                if op=="select" {
                    let target=field(v,"target")?;
                    let key=if target=="thread"{thread}else{project};
                    save_choice(&lib.db,target,key,&serde_json::from_value(v["selection"].clone())?)?;
                }
                Ok(json!({"selection":choice(&lib.db,"thread",thread)?,"projectSelection":choice(&lib.db,"project",project)?,
                  "entries":c.entries.iter().filter(|e|e.dir&&!e.id.is_empty()).collect::<Vec<_>>()}))
            }
            "list"=>Ok(json!({"entries":c.entries})),
            "open"=>{crate::desktop::directory(&lib.root.join(FOLDER))?;Ok(json!({}))},
            "read"=>{let rev=field(v,"rev")?;Ok(json!({"text":c.store.read(field(v,"id")?,rev)?,"rev":rev}))},
            "citation"=>c.citation(v),
            "search"=>{
                let q=field(v,"query")?;
                let needle=q.trim().to_lowercase();
                ensure!(!needle.is_empty() && needle.len()<=2048,"Recherche vide ou trop longue.");
                c.sync(&CancellationToken::new())?;
                let allowed=c.entries.iter().filter(|e|!e.dir && e.error.is_empty()).map(|e|(e.id.as_str(),e)).collect();
                let mut ids:Vec<_>=c.index.as_ref().unwrap().find(q,&allowed,&[],250,&CancellationToken::new())?.into_iter().map(|p|p.id).collect();
                // Le propriétaire peut rechercher ses propres dossiers désactivés.
                for e in c.entries.iter().filter(|e|!e.dir && !e.rules.enabled && e.error.is_empty()){
                    if c.store.read_current(&e.id,&e.rev).is_ok_and(|s|s.to_lowercase().contains(&needle)){ids.push(e.id.clone())}
                }
                Ok(json!({"ids":ids}))
            }
            "history"|"trash"=>c.store.command(v),
            _=>{
                ensure!(v.get("approved").is_none() && v.get("operation").is_none() && (v["origin"].is_null() || matches!(v["origin"].as_str(),Some("import"|"user"))),"Origine de commande invalide.");
                let mut r=c.mutate(v)?;
                r["entries"]=json!(c.entries);
                Ok(r)
            }
        }
    })
}

pub(crate) fn apply_proposal(lib: &Library, v: &Value) -> Result<Turn> {
    lib.with(true, |c| {
        let mut t = c.db.turn(field(v, "turn")?)?;
        ensure!(
            t.proposal["status"] == "pending",
            "Cette proposition n'est plus en attente."
        );
        if writing::completed(c, &mut t)? {
            c.db.update(&t)?;
            return Ok(t);
        }
        match field(v, "op")? {
            "approve" => writing::commit(c, &mut t, field(v, "text")?, true)?,
            "ignore" => {
                t.proposal = json!({"status":"ignored","path":t.proposal["path"]});
                t.answer = "Proposition écartée. La fiche reste inchangée.".to_owned();
            }
            _ => anyhow::bail!("Opération incorrecte."),
        }
        c.db.update(&t)?;
        Ok(t)
    })
}

pub(crate) fn revalidate(root: &Path, turn: &Turn) -> bool {
    if turn.memory.is_empty() {
        return true;
    }
    #[cfg(test)]
    if turn.memory.iter().all(|p| p.id.is_empty()) {
        return true;
    }
    let Some(inner) = ACTIVE.lock().ok().and_then(|a| a.get(root)?.upgrade()) else {
        return false;
    };
    let verify = || -> Result<()> {
        let mut slot = inner
            .lock()
            .map_err(|_| anyhow::anyhow!("Mémoire indisponible"))?;
        let c = slot.as_mut().context("Mémoire indisponible")?;
        c.refresh(false)?;
        let scope = c.scope(turn)?;
        let mut bodies = HashMap::new();
        for p in &turn.memory {
            let e = c
                .entries
                .iter()
                .find(|e| e.id == p.id && !e.dir && scope.permits(e))
                .context("Accès retiré")?;
            ensure!(
                e.rev == p.rev && policy_tag(e) == p.policy,
                "Fiche modifiée"
            );
            if !bodies.contains_key(&e.id) {
                bodies.insert(&e.id, c.store.read_current(&e.id, &p.rev)?);
            }
            ensure!(
                bodies[&e.id].get(p.first_byte..p.last_byte).is_some(),
                "Extrait invalide"
            );
        }
        Ok(())
    };
    verify().is_ok()
}
