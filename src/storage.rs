//! Je conserve un échange par ligne et une copie du brouillon par conversation.
mod memory;

// La saisie et le brouillon utilisent la même borne en octets UTF-8.
pub const MAX_INPUT_BYTES: usize = 400_000;
use crate::{model::Model, platform::id};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Default, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Chat,
    Work,
    Dev,
}
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub gm: bool,
    pub model: Option<Model>,
    pub cpu: bool,
    pub context: u32,
    pub reduce_motion: bool,
    // Sans choix explicite, j’anime toute l’application. Les anciens profils
    // conservent leur réduction volontaire via reduce_motion.
    pub follow_system_motion: bool,
    pub web: bool,
    pub thinking: bool,
    pub last: String,
    pub mode: Mode,
    pub collapsed: bool,
}
impl Settings {
    pub fn clean(&mut self) {
        if !crate::preferences::valid_context(self.context) {
            self.context = 8192
        }
        if !valid_id(&self.last) {
            self.last.clear()
        }
    }
}
pub fn valid_id(s: &str) -> bool {
    s.len() == 24 && s.bytes().all(|c| c.is_ascii_hexdigit())
}
pub fn shorten(s: &str, n: usize) -> String {
    let mut result = s.chars().take(n).collect::<String>();
    if result.len() < s.len() {
        result.push('…')
    }
    result
}
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Source {
    pub title: String,
    pub url: String,
    pub excerpt: String,
    pub read: bool,
    pub provider: String,
}
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Artifact {
    pub name: String,
    pub path: String,
    pub size: u64,
    pub kind: String,
    pub sha: String,
}
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
#[serde(default)]
pub struct Turn {
    pub id: String,
    pub thread: String,
    pub mode: Mode,
    pub model: Model,
    pub input: String,
    pub answer: String,
    pub stamp: i64,
    pub status: String,
    pub info: String,
    pub sources: Vec<Source>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub memory: Vec<crate::knowledge::Passage>,
    #[serde(skip)]
    pub memory_terms: Vec<String>,
    #[serde(default)]
    pub local_only: bool,
    #[serde(skip_serializing_if = "Value::is_null")]
    pub proposal: Value,
    pub steps: Vec<String>,
    pub files: Vec<Artifact>,
    pub attachments: Vec<String>,
    pub web: bool,
    pub thinking: bool,
    pub extra: Value,
    pub activity: Vec<crate::mission::Activity>,
    #[serde(skip_serializing_if = "Value::is_null")]
    pub context_loaded: Value,
    pub checkpoint: crate::mission::Checkpoint,
    #[serde(skip)]
    pub(crate) clock: Option<std::time::Instant>,
}
impl Turn {
    // Le texte de la fiche consultée ne doit pas survivre dans les copies
    // de la proposition si son historique est ensuite purgé.
    fn stored_body(&self) -> Result<String> {
        if self.proposal["status"] == "pending" {
            let mut view = serde_json::to_value(self)?;
            if let Some(p) = view["proposal"].as_object_mut() {
                p.remove("before");
                p.remove("after");
            }
            return Ok(serde_json::to_string(&view)?);
        }
        Ok(serde_json::to_string(self)?)
    }

    pub fn new(thread: String, input: String, mode: Mode, model: Model) -> Self {
        Self {
            id: id(),
            thread: if thread.is_empty() { id() } else { thread },
            mode,
            model,
            input,
            stamp: chrono::Local::now().timestamp(),
            status: "running".into(),
            ..Default::default()
        }
    }
}

pub(crate) struct HistoryWindow {
    pub turns: Vec<Turn>,
    pub previous: bool,
    pub next: bool,
    pub latest_mode: Option<Mode>,
}

#[derive(Clone)]
pub struct Storage {
    path: PathBuf,
}
impl Storage {
    pub(crate) fn connect(&self) -> Result<Connection> {
        let db = Connection::open(&self.path)?;
        db.busy_timeout(std::time::Duration::from_secs(5))?;
        db.execute_batch("PRAGMA foreign_keys=ON;PRAGMA trusted_schema=OFF;")?;
        Ok(db)
    }
    pub fn open(root: &Path) -> Result<Self> {
        std::fs::create_dir_all(root)?;
        let store = Self {
            path: root.join("issou.sqlite3"),
        };
        let mut db = store.connect()?;
        db.execute_batch("PRAGMA journal_mode=WAL;PRAGMA synchronous=NORMAL;")?;
        let tx = db.transaction()?;
        let version: i64 = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
        ensure!(
            version <= 2,
            "La base de conversations provient d’une version plus récente."
        );
        if version < 1 {
            tx.execute_batch("CREATE TABLE threads(id TEXT PRIMARY KEY,title TEXT NOT NULL,updated INTEGER NOT NULL);
                CREATE TABLE turns(id TEXT PRIMARY KEY,thread TEXT NOT NULL REFERENCES threads(id) ON DELETE CASCADE,
                status TEXT NOT NULL, body TEXT NOT NULL);
                CREATE INDEX by_thread ON turns(thread);
                CREATE TABLE config(key TEXT PRIMARY KEY, value TEXT NOT NULL);
                PRAGMA user_version=1;")?;
        }
        if version < 2 {
            tx.execute_batch(
                "CREATE TABLE drafts(thread TEXT PRIMARY KEY, text TEXT NOT NULL);
                            ALTER TABLE threads ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0;
                            PRAGMA user_version=2;",
            )?;
        }
        tx.execute(
            "UPDATE turns SET status='interrupted' WHERE status IN ('running','waiting')",
            [],
        )?;
        tx.commit()?;
        Ok(store)
    }
    // La sélection du projet est indépendante des autorisations, qui sont vérifiées
    // à chaque utilisation. Les anciennes bases acceptent déjà les clés de configuration.
    pub fn bind_project(&self, thread: &str, project: &str) -> Result<()> {
        ensure!(
            (thread.is_empty() || valid_id(thread)) && (project.is_empty() || valid_id(project)),
            "Identifiant de projet ou de fil invalide."
        );
        self.connect()?.execute(
            "INSERT OR REPLACE INTO config VALUES (?1,?2)",
            params![format!("project:{thread}"), project],
        )?;
        Ok(())
    }
    pub fn project(&self, thread: &str) -> Result<String> {
        ensure!(thread.is_empty() || valid_id(thread), "Fil invalide.");
        Ok(self
            .connect()?
            .query_row(
                "SELECT value FROM config WHERE key=?1",
                [format!("project:{thread}")],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or_default())
    }
    // L’installateur consulte le choix précédent sans créer une base ni
    // interrompre une mission dans une application éventuellement ouverte.
    pub fn saved_model(data: &Path) -> Option<Model> {
        let db = Connection::open_with_flags(
            data.join("issou.sqlite3"),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .ok()?;
        let value: String = db
            .query_row("SELECT value FROM config WHERE key='settings'", [], |r| {
                r.get(0)
            })
            .ok()?;
        serde_json::from_str::<Settings>(&value).ok()?.model
    }
    pub fn settings(&self) -> Result<Settings> {
        let s: Option<String> = self
            .connect()?
            .query_row("SELECT value FROM config WHERE key='settings'", [], |r| {
                r.get(0)
            })
            .optional()?;
        let mut prefs = match s {
            Some(x) => serde_json::from_str::<Settings>(&x)?,
            None => Settings {
                web: true,
                thinking: true,
                ..Default::default()
            },
        };
        prefs.clean();
        Ok(prefs)
    }
    // Je ne remplace que des préférences JSON réellement illisibles.
    // Les erreurs SQLite (verrou, disque plein…) doivent remonter intactes.
    pub(crate) fn recover_settings(&self) -> Result<bool> {
        let mut db = self.connect()?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let raw: Option<String> = tx
            .query_row("SELECT value FROM config WHERE key='settings'", [], |r| {
                r.get(0)
            })
            .optional()?;
        let Some(raw) = raw else { return Ok(false) };
        if serde_json::from_str::<Settings>(&raw).is_ok() {
            return Ok(false);
        }
        tx.execute(
            "INSERT INTO config VALUES(?1,?2)",
            params![format!("settings.damaged.{}", id()), raw],
        )?;
        // Le moteur reste local jusqu’à ce que l’utilisateur réactive le Web.
        let safe = Settings {
            thinking: true,
            web: false,
            gm: false,
            ..Default::default()
        };
        tx.execute(
            "UPDATE config SET value=?1 WHERE key='settings'",
            [serde_json::to_string(&safe)?],
        )?;
        tx.commit()?;
        Ok(true)
    }
    pub fn save_settings(&self, prefs: &Settings) -> Result<()> {
        self.connect()?.execute(
            "INSERT OR REPLACE INTO config VALUES ('settings',?1)",
            [serde_json::to_string(prefs)?],
        )?;
        Ok(())
    }
    pub fn draft(&self, key: &str) -> Result<String> {
        Ok(self
            .connect()?
            .query_row("SELECT text FROM drafts WHERE thread=?1", [key], |r| {
                r.get(0)
            })
            .optional()?
            .unwrap_or_default())
    }
    pub fn save_draft(&self, key: &str, text: &str) -> Result<()> {
        ensure!(
            (key.is_empty() || valid_id(key)) && text.len() <= MAX_INPUT_BYTES,
            "Brouillon invalide ou trop long."
        );
        self.connect()?.execute(
            "INSERT OR REPLACE INTO drafts VALUES (?1,?2)",
            params![key, text],
        )?;
        Ok(())
    }
    pub fn begin(&self, t: &Turn, from: &str) -> Result<()> {
        ensure!(
            valid_id(&t.thread) && valid_id(&t.id) && !t.input.trim().is_empty(),
            "Conversation incorrecte."
        );
        ensure!(
            t.input.len() <= MAX_INPUT_BYTES,
            "Texte trop long pour cette conversation."
        );
        let mut db = self.connect()?;
        let tx = db.transaction()?;
        if from.is_empty() {
            let title = shorten(
                &t.input.split_whitespace().collect::<Vec<_>>().join(" "),
                66,
            );
            tx.execute(
                "INSERT INTO threads (id,title,updated) VALUES (?1,?2,?3)",
                params![t.thread, title, t.stamp],
            )?;
        } else {
            ensure!(
                from == t.thread
                    && tx.execute(
                        "UPDATE threads SET updated=?1 WHERE id=?2",
                        params![t.stamp, t.thread]
                    )? == 1,
                "Fil introuvable."
            );
        }
        if !t.checkpoint.parent.is_empty() {
            // Un clic retardé ne doit pas rejouer le travail, même après une reprise très courte.
            let linked: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM turns WHERE thread=?1 AND json_extract(body, '$.checkpoint.parent')=?2)",
                params![t.thread, t.checkpoint.parent],
                |r| r.get(0),
            )?;
            ensure!(
                !linked,
                "Mission déjà reprise. Consulte le dernier résultat de ce fil."
            );
        }
        tx.execute(
            "INSERT INTO turns VALUES (?1,?2,?3,?4)",
            params![t.id, t.thread, t.status, t.stored_body()?],
        )?;
        if !t.checkpoint.project.is_empty() {
            tx.execute(
                "INSERT OR REPLACE INTO config VALUES (?1,?2)",
                params![format!("project:{}", t.thread), t.checkpoint.project],
            )?;
        }
        if t.checkpoint.parent.is_empty() {
            tx.execute("DELETE FROM drafts WHERE thread=?1", [from])?;
        }
        tx.commit()?;
        Ok(())
    }
    pub fn update(&self, t: &Turn) -> Result<()> {
        ensure!(
            self.connect()?.execute(
                "UPDATE turns SET body=?1,status=?2 WHERE id=?3 AND thread=?4",
                params![t.stored_body()?, t.status, t.id, t.thread]
            )? == 1,
            "Échange introuvable."
        );
        Ok(())
    }
    fn decode(body: String, status: String) -> Result<Turn> {
        let mut t: Turn = serde_json::from_str(&body)?;
        t.status = status;
        if t.status == "interrupted" {
            t.info = if t.checkpoint.editor_pending {
                "Confirmation manquante. Vérifie la scène dans l’éditeur avant toute nouvelle opération."
            } else if t.checkpoint.pending_query {
                "Recherche interrompue. Aucun renvoi automatique."
            } else {
                "Interrompu à la fermeture. Aucune action n’a été rejouée."
            }.into();
            if !t.activity.is_empty() {
                t.finish_activity();
            }
        }
        Ok(t)
    }
    pub fn turn(&self, key: &str) -> Result<Turn> {
        let (body, status) = self
            .connect()?
            .query_row("SELECT body,status FROM turns WHERE id=?1", [key], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .context("Message introuvable")?;
        Self::decode(body, status)
    }
    pub fn history(&self, thread: &str, limit: usize) -> Result<Vec<Turn>> {
        let db = self.connect()?;
        let mut q = db.prepare(
            "SELECT body,status FROM turns WHERE thread=?1 ORDER BY rowid DESC LIMIT ?2",
        )?;
        let mut rows = q.query(params![thread, limit.clamp(1, 500) as i64])?;
        let mut result = Vec::new();
        while let Some(row) = rows.next()? {
            result.push(Self::decode(row.get(0)?, row.get(1)?)?)
        }
        result.reverse();
        Ok(result)
    }
    // Les curseurs sont des identifiants de tours du fil, jamais des offsets
    // fournis par l’interface. Une réponse ciblée reste visible au-delà de 500 tours.
    pub(crate) fn window(
        &self,
        thread: &str,
        anchor: &str,
        direction: &str,
    ) -> Result<HistoryWindow> {
        const PAGE: i64 = 100;
        let mut db = self.connect()?;
        let tx = db.transaction()?;
        let count: i64 = tx.query_row(
            "SELECT COUNT(*) FROM turns WHERE thread=?1",
            [thread],
            |r| r.get(0),
        )?;
        let latest = (count - PAGE).max(0);
        let mut limit = PAGE;
        let offset = if anchor.is_empty() {
            latest
        } else {
            ensure!(valid_id(anchor), "Identifiant de message invalide.");
            let row: i64 = tx
                .query_row(
                    "SELECT rowid FROM turns WHERE thread=?1 AND id=?2",
                    params![thread, anchor],
                    |r| r.get(0),
                )
                .context("Ce résultat ne figure plus dans la conversation.")?;
            let index: i64 = tx.query_row(
                "SELECT COUNT(*) FROM turns WHERE thread=?1 AND rowid<?2",
                params![thread, row],
                |r| r.get(0),
            )?;
            match direction {
                "before" if index > 0 => {
                    limit = PAGE.min(index);
                    index - limit
                }
                "after" if index + 1 < count => index + 1,
                "around" => (index - PAGE / 2).clamp(0, latest),
                _ => anyhow::bail!("Cette page de la conversation est indisponible."),
            }
        };
        let mut turns = Vec::new();
        let mut q = tx.prepare(
            "SELECT body,status FROM turns WHERE thread=?1 ORDER BY rowid LIMIT ?2 OFFSET ?3",
        )?;
        let mut rows = q.query(params![thread, limit, offset])?;
        while let Some(row) = rows.next()? {
            turns.push(Self::decode(row.get(0)?, row.get(1)?)?);
        }
        let next = offset + limit < count;
        let latest_mode = if next {
            let (body, status) = tx.query_row(
                "SELECT body,status FROM turns WHERE thread=?1 ORDER BY rowid DESC LIMIT 1",
                [thread],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            Some(Self::decode(body, status)?.mode)
        } else {
            turns.last().map(|t| t.mode)
        };
        Ok(HistoryWindow {
            turns,
            previous: offset > 0,
            next,
            latest_mode,
        })
    }
    pub fn list(&self, query: &str) -> Result<Vec<Value>> {
        let db = self.connect()?;
        let term = shorten(query.trim(), 128).to_lowercase();
        let mut q=db.prepare("SELECT id,title,updated,pinned FROM threads ORDER BY pinned DESC,updated DESC,rowid DESC")?;
        let mut rows = q.query([])?;
        let mut result = Vec::new();
        while let Some(r) = rows.next()? {
            let key: String = r.get(0)?;
            let title: String = r.get(1)?;
            let mut focus = None;
            if !term.is_empty() {
                let mut h =
                    db.prepare("SELECT id,body FROM turns WHERE thread=?1 ORDER BY rowid DESC")?;
                let mut hits = h.query([&key])?;
                while let Some(m) = hits.next()? {
                    let t: Turn = serde_json::from_str(&m.get::<_, String>(1)?)?;
                    if t.input.to_lowercase().contains(&term)
                        || t.answer.to_lowercase().contains(&term)
                    {
                        focus = Some(m.get::<_, String>(0)?);
                        break;
                    }
                }
                if focus.is_none() && !title.to_lowercase().contains(&term) {
                    continue;
                }
            }
            result.push(json!({"id":key,"focus":focus,"title":title,"stamp":r.get::<_,i64>(2)?,"pinned":r.get::<_,bool>(3)?}));
            if result.len() == 500 {
                break;
            }
        }
        Ok(result)
    }
    pub fn manage(&self, thread: &str, op: &str, title: &str) -> Result<()> {
        ensure!(valid_id(thread), "Fil invalide.");
        let mut db = self.connect()?;
        let tx = db.transaction()?;
        match op {
            "pin" => {
                tx.execute("UPDATE threads SET pinned=1-pinned WHERE id=?1", [thread])?;
            }
            "rename" => {
                ensure!(!title.trim().is_empty(), "Titre vide.");
                tx.execute(
                    "UPDATE threads SET title=?1 WHERE id=?2",
                    params![shorten(title.trim(), 120), thread],
                )?;
            }
            "delete" => {
                tx.execute("DELETE FROM threads WHERE id=?1", [thread])?;
                tx.execute(
                    "DELETE FROM config WHERE key=?1",
                    [format!("memory:thread:{thread}")],
                )?;
                tx.execute(
                    "DELETE FROM config WHERE key=?1",
                    [format!("project:{thread}")],
                )?;
                tx.execute("DELETE FROM drafts WHERE thread=?1", [thread])?;
            }
            _ => anyhow::bail!("Opération inconnue."),
        }
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn animations_par_defaut_et_choix_conserves() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let db = Storage::open(dir.path())?;
        let initial = db.settings()?;
        assert!(!initial.reduce_motion && !initial.follow_system_motion);
        for force in [false, true] {
            for reduce in [false, true] {
                let old = json!({"reduceMotion":reduce,"forceScene":force,"web":true});
                db.connect()?.execute(
                    "INSERT OR REPLACE INTO config VALUES ('settings',?1)",
                    [old.to_string()],
                )?;
                let prefs = db.settings()?;
                assert_eq!(prefs.reduce_motion, reduce);
                assert!(!prefs.follow_system_motion && prefs.web);
            }
        }
        for (off, system) in [(false, true), (true, false), (false, false)] {
            let prefs: Settings = serde_json::from_value(json!({
                "reduceMotion":off, "followSystemMotion":system
            }))?;
            db.save_settings(&prefs)?;
            let saved = Storage::open(dir.path())?.settings()?;
            assert_eq!(saved.reduce_motion, off);
            assert_eq!(saved.follow_system_motion, system);
        }
        Ok(())
    }
    #[test]
    fn reprendre_sans_rejouer() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let db = Storage::open(dir.path())?;
        db.save_draft("", "première ligne")?;
        let mut t = Turn::new("".into(), "L’été à Paris".into(), Mode::Work, Model::Small);
        db.begin(&t, "")?;
        assert!(db.begin(&t, "").is_err());
        assert_eq!(db.draft("")?, "");
        t.answer = "température très élevée".into();
        db.update(&t)?;
        db.save_draft(&t.thread, "Brouillon avec 😄")?;
        let db = Storage::open(dir.path())?;
        assert_eq!(db.history(&t.thread, 100)?[0].status, "interrupted");
        assert_eq!(db.list("ÉLEVÉE")?.len(), 1);
        assert_eq!(db.list("'%")?.len(), 0);
        db.manage(&t.thread, "rename", "工作")?;
        db.manage(&t.thread, "pin", "")?;
        assert_eq!(db.list("")?[0]["pinned"], true);
        assert!(db.draft(&t.thread)?.contains("😄"));
        db.manage(&t.thread, "delete", "")?;
        assert!(db.turn(&t.id).is_err());
        assert!(db.draft(&t.thread)?.is_empty());
        Ok(())
    }
    #[test]
    fn recherche_et_navigation_sur_cinq_cent_un_tours() -> Result<()> {
        let d = tempfile::tempdir()?;
        let db = Storage::open(d.path())?;
        let mut t = Turn::new("".into(), "Titre".into(), Mode::Chat, Model::Small);
        t.answer = "Cible-no1.".into();
        db.begin(&t, "")?;
        db.save_draft(&t.thread, "À garder")?;
        let mut conn = db.connect()?;
        let tx = conn.transaction()?;
        for i in 2..=501 {
            let mut next = Turn::new(
                t.thread.clone(),
                "Question".into(),
                Mode::Work,
                Model::Small,
            );
            next.answer = format!("Cible-no{i}.");
            tx.execute(
                "INSERT INTO turns VALUES (?1,?2,'done',?3)",
                params![next.id, next.thread, next.stored_body()?],
            )?;
        }
        tx.commit()?;
        for i in [1, 500, 501] {
            let q = format!("Cible-no{i}.");
            let res = db.list(&q)?;
            let id = res[0]["focus"].as_str().unwrap();
            let page = db.window(&t.thread, id, "around")?;
            assert!(page.turns.iter().any(|t| t.id == id && t.answer == q));
            assert_eq!(page.latest_mode, Some(Mode::Work));
            assert!(db.window(&crate::platform::id(), id, "around").is_err());
        }
        let mut page = db.window(&t.thread, &t.id, "around")?;
        let mut count = page.turns.len();
        while page.next {
            page = db.window(&t.thread, &page.turns.last().unwrap().id, "after")?;
            count += page.turns.len();
        }
        assert_eq!(count, 501);
        assert!(page.previous);
        let back = db.window(&t.thread, &page.turns[0].id, "before")?;
        assert_eq!(back.turns.last().unwrap().answer, "Cible-no500.");
        assert_eq!(db.draft(&t.thread)?, "À garder");
        Ok(())
    }
    #[test]
    fn migration_sur_copie() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let source = dir.path().join("copie.sqlite");
        let db = Connection::open(&source)?;
        db.execute_batch(
            "CREATE TABLE threads(id TEXT PRIMARY KEY,title TEXT,updated INTEGER);
            INSERT INTO threads VALUES('id','À garder',123);
            CREATE TABLE turns(id TEXT,thread TEXT,status TEXT,body TEXT);
            PRAGMA user_version=1;",
        )?;
        drop(db);
        std::fs::copy(&source, dir.path().join("issou.sqlite3"))?;
        let db = Storage::open(dir.path())?;
        assert_eq!(db.list("")?[0]["title"], "À garder");
        assert_eq!(db.draft("")?, "");
        Ok(())
    }
}
