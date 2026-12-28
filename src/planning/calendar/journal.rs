//! La révision globale protège un aperçu. Une annulation vérifie seulement
//! les éléments touchés, puis les disponibilités de la période restaurée.
use super::*;
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};

pub(super) fn open(root: &Path) -> Result<Connection> {
    let mut db = Connection::open(crate::policy::safe_join(root, "planning.sqlite3")?)?;
    db.busy_timeout(std::time::Duration::from_secs(5))?;
    db.execute_batch(
        "PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL;",
    )?;
    let version: i64 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
    ensure!(
        version <= 1,
        "Cet agenda provient d’une version plus récente d’Issou.AI."
    );
    if version == 0 {
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS records(
            id TEXT PRIMARY KEY NOT NULL, version INTEGER NOT NULL, body TEXT);
            CREATE TABLE IF NOT EXISTS log(
            id TEXT PRIMARY KEY NOT NULL, revision INTEGER NOT NULL, at TEXT NOT NULL,
            fingerprint TEXT NOT NULL, receipt TEXT NOT NULL, delta TEXT NOT NULL,
            inverse_of TEXT, undone_by TEXT);
            CREATE INDEX IF NOT EXISTS by_revision ON log(revision DESC);
            CREATE TABLE IF NOT EXISTS previews(id TEXT PRIMARY KEY, digest TEXT NOT NULL);
            PRAGMA user_version=1;",
        )?;
        tx.commit()?;
    }
    Ok(db)
}

pub(super) fn revision(db: &Connection) -> Result<i64> {
    Ok(
        db.query_row("SELECT COALESCE(MAX(revision),0) FROM log", [], |row| {
            row.get(0)
        })?,
    )
}

pub(super) fn read(db: &Connection) -> Result<Agenda> {
    let mut state = Agenda::default();
    let mut q = db.prepare("SELECT id,body FROM records WHERE body IS NOT NULL")?;
    let mut rows = q.query([])?;
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        let body: String = row.get(1)?;
        let record = serde_json::from_str(&body)
            .context("Fiche de planning illisible. Disponibilités inconnues.")?;
        state.install(&id, Some(record))?;
    }
    Ok(state)
}

pub(super) fn history(db: &Connection, revision: i64, req: &Value) -> Result<Value> {
    // Je cherche aussi au-delà de la page courante. Une ancienne entrée
    // sans marqueur explicite ne doit jamais être prise pour un plan.
    let last_plan: Option<String> = db
        .query_row(
            "SELECT id FROM log WHERE inverse_of IS NULL AND undone_by IS NULL
         AND delta!='[]' AND json_extract(receipt,'$.planned')=1
         ORDER BY revision DESC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .optional()?;
    let before = req["before"].as_i64().unwrap_or(i64::MAX);
    let mut q = db.prepare(
        "SELECT id,at,receipt,undone_by IS NOT NULL,revision FROM log
        WHERE inverse_of IS NULL AND delta!='[]' AND revision<? ORDER BY revision DESC LIMIT 101",
    )?;
    let mut rows = q.query([before])?;
    let mut history = Vec::new();
    let mut more = false;
    while let Some(row) = rows.next()? {
        if history.len() == 100 {
            more = true;
            break;
        }
        let id: String = row.get(0)?;
        let receipt: Value = serde_json::from_str(&row.get::<_, String>(2)?)?;
        let mut item = json!({"id":id,"at":row.get::<_,String>(1)?,"summary":receipt["summary"],
            "undone":row.get::<_,bool>(3)?,"revision":row.get::<_,i64>(4)?});
        if req["id"] == id {
            item["changes"] = receipt["changes"].clone();
        }
        history.push(item);
    }
    Ok(json!({"history":history,"revision":revision,"more":more,"lastPlanId":last_plan}))
}

#[derive(Serialize, Deserialize)]
struct Delta {
    id: String,
    previous: i64,
    before: Option<Record>,
    after: Option<Record>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    split_from: Option<String>,
}

fn version(db: &Connection, id: &str) -> Result<i64> {
    Ok(db
        .query_row("SELECT version FROM records WHERE id=?", [id], |row| {
            row.get(0)
        })
        .optional()?
        .unwrap_or(0))
}

fn diff(db: &Connection, before: &Agenda, after: &Agenda) -> Result<Vec<Delta>> {
    let mut changed = BTreeSet::new();
    for (id, event) in &before.events {
        if Some(event) != after.events.get(id) {
            changed.insert(id.as_str());
        }
    }
    for (id, task) in &before.tasks {
        if Some(task) != after.tasks.get(id) {
            changed.insert(id.as_str());
        }
    }
    for id in after
        .events
        .keys()
        .filter(|id| !before.events.contains_key(*id))
        .chain(
            after
                .tasks
                .keys()
                .filter(|id| !before.tasks.contains_key(*id)),
        )
    {
        changed.insert(id);
    }
    if before.settings != after.settings {
        changed.insert("settings");
    }
    changed
        .into_iter()
        .map(|id| {
            Ok(Delta {
                id: id.to_owned(),
                previous: version(db, id)?,
                before: before.record(id),
                after: after.record(id),
                split_from: None,
            })
        })
        .collect()
}

fn inverse(
    db: &Connection,
    req: &Value,
    state: &mut Agenda,
) -> Result<(String, BTreeMap<String, i64>, Vec<String>)> {
    let filter = match req.get("id") {
        None => "",
        Some(v) => v
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .context("Identifiant d’annulation invalide.")?,
    };
    let (id, revision, body, legacy): (String, i64, String, bool) = db
        .query_row(
            "SELECT id,revision,delta,json_type(receipt,'$.planned') IS NULL
         FROM log WHERE inverse_of IS NULL AND undone_by IS NULL
         AND delta!='[]' AND (?1='' OR id=?1) ORDER BY revision DESC LIMIT 1",
            [filter],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?
        .context("Aucune modification à annuler.")?;
    let delta: Vec<Delta> = serde_json::from_str(&body)?;
    // Deux parties d'une série scindée s'annulent ensemble, sinon les
    // rendez-vous futurs apparaissent en double. Je fais de même pour une
    // tâche et ses blocs afin de conserver l'avancement saisi après le lot.
    let mut links = BTreeMap::<&str, Vec<&str>>::new();
    let mut changed = vec![];
    // Dans le premier format du journal, les moitiés d'une série n'étaient
    // pas reliées. Si une série a été écourtée et un événement créé dans
    // le même lot, je n'autorise qu'une annulation complète de ce lot.
    let possible_split = legacy
        && delta
            .iter()
            .any(|d| d.before.is_none() && matches!(d.after, Some(Record::Event(_))))
        && delta.iter().any(|d| {
            matches!((&d.before,&d.after),
            (Some(Record::Event(a)),Some(Record::Event(b))) if a.base.repeat!="none"
            && !b.base.until.is_empty() && (a.base.until.is_empty() || b.base.until<a.base.until))
        });
    for d in &delta {
        if version(db, &d.id)? != revision || state.record(&d.id) != d.after {
            changed.push(d.id.as_str());
        }
        let task = match d.after.as_ref().or(d.before.as_ref()) {
            Some(Record::Event(s)) if !s.base.task_id.is_empty() => Some(s.base.task_id.as_str()),
            _ => None,
        };
        if let Some(task) = task
            && version(db, task)? > revision
        {
            changed.push(task);
        }
        for related in [d.split_from.as_deref(), task].into_iter().flatten() {
            links.entry(&d.id).or_default().push(related);
            links.entry(related).or_default().push(&d.id);
        }
    }
    ensure!(
        !possible_split || changed.is_empty(),
        "Cette ancienne série a été retouchée. Une annulation partielle risquerait de dupliquer des rendez-vous."
    );
    let mut blocked = BTreeSet::<String>::new();
    while let Some(key) = changed.pop() {
        if blocked.insert(key.to_owned())
            && let Some(group) = links.get(key)
        {
            changed.extend(group.iter().copied());
        }
    }
    let mut restored = BTreeMap::new();
    let mut skipped = vec![];
    for d in delta {
        if blocked.contains(&d.id) {
            let current = state.record(&d.id);
            let item = describe(current.as_ref().or(d.after.as_ref()).or(d.before.as_ref()))?;
            skipped.push(item["title"].as_str().unwrap_or("Préférences").to_owned());
            continue;
        }
        state.install(&d.id, d.before)?;
        restored.insert(d.id, d.previous);
    }
    ensure!(
        skipped.is_empty() || req["partial"] == true || req["preview"] == true,
        "Annulation interrompue. Modification plus récente de « {} ». Rien n’a été écrasé.",
        skipped.join(" », « ")
    );
    ensure!(
        !restored.is_empty(),
        "Toutes les fiches concernées ont été retouchées. Je les conserve."
    );
    Ok((id, restored, skipped))
}

fn describe(value: Option<&Record>) -> Result<Value> {
    match value {
        Some(Record::Event(s)) => Ok(serde_json::to_value(&s.base)?),
        Some(Record::Task(t)) => Ok(serde_json::to_value(t)?),
        Some(Record::Settings(p)) => Ok(json!({"title":"Préférences","settings":p})),
        None => Ok(Value::Null),
    }
}

fn present(delta: &[Delta]) -> Result<Vec<Value>> {
    let mut result = vec![];
    for edit in delta {
        if let (Some(Record::Event(old)), Some(Record::Event(new))) = (&edit.before, &edit.after)
            && old.base == new.base
        {
            let days: BTreeSet<_> = old.exceptions.keys().chain(new.exceptions.keys()).collect();
            for d in days {
                if old.exceptions.get(d) != new.exceptions.get(d) {
                    result
                        .push(json!({"before":timeline::at(old,d)?,"after":timeline::at(new,d)?}));
                }
            }
        } else {
            result.push(json!({"before":describe(edit.before.as_ref())?,"after":describe(edit.after.as_ref())?}));
        }
    }
    Ok(result)
}

fn summary(changes: &[Value], undo: bool) -> String {
    let mut labels = vec![];
    for change in changes.iter().take(4) {
        let action = if change["before"].is_null() {
            "Ajout"
        } else if change["after"].is_null() {
            "Retrait"
        } else {
            "Modification"
        };
        let item = if change["after"].is_null() {
            &change["before"]
        } else {
            &change["after"]
        };
        let title = item["title"].as_str().unwrap_or("Préférences");
        let when = item["start"]
            .as_str()
            .map(|s| format!(" le {}", s.replace('T', " à ")))
            .unwrap_or_default();
        labels.push(format!("{action} de « {title} »{when}"));
    }
    if changes.len() > 4 {
        labels.push(format!("et {} autre(s) modification(s)", changes.len() - 4));
    }
    if changes.is_empty() {
        return "Aucun changement.".into();
    }
    let intro = if undo { "Retour en arrière. " } else { "" };
    format!("{intro}{}.", labels.join(". "))
}

fn fingerprint(body: &Value) -> String {
    format!("{:x}", Sha256::digest(body.to_string()))
}

pub(super) fn change(db: &Connection, rev: i64, req: &Value, now: Moment) -> Result<Value> {
    let undo = req["op"] == "undo";
    let preview = req["op"] == "preview" || req["preview"] == true;
    let request = field(req, "requestId")?;
    ensure!(
        (1..=128).contains(&request.len())
            && request
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_'),
        "Identifiant de modification incorrect."
    );
    let signature = fingerprint(&json!([
        undo,
        req["changes"],
        req["revision"],
        req["id"],
        req["partial"]
    ]));
    let prior: Option<(String, String)> = db
        .query_row(
            "SELECT fingerprint,receipt FROM log WHERE id=?",
            [request],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if let Some((saved, receipt)) = prior {
        ensure!(
            saved == signature && !preview,
            "Identifiant déjà utilisé pour une modification."
        );
        return Ok(serde_json::from_str(&receipt)?);
    }
    ensure!(
        req["revision"].as_i64() == Some(rev),
        "L’agenda a changé. Recharge les données et vérifie le nouvel aperçu."
    );
    let before = read(db)?;
    let mut after = before.clone();
    let mut effects = Effects::default();
    let mut skipped = vec![];
    let mut inverse_of = None;
    let mut versions = BTreeMap::new();
    if undo {
        let (original, restored, ignored) = inverse(db, req, &mut after)?;
        inverse_of = Some(original);
        versions = restored;
        skipped = ignored;
    } else {
        effects = commands(&mut after, req, request, now)?;
    }
    let mut delta = diff(db, &before, &after)?;
    for (source, created) in effects.splits {
        if let Some(tail) = delta.iter_mut().find(|d| d.id == created) {
            tail.split_from = Some(source);
        }
    }
    let touched = delta.iter().map(|d| d.id.clone()).collect();
    timeline::validate(&after, &touched)?;
    let changes = present(&delta)?;
    let next = if preview || delta.is_empty() {
        rev
    } else {
        rev + 1
    };
    let receipt = json!({"revision":next,"id":request,"summary":summary(&changes,undo),
        "changes":changes,"remaining":effects.remaining,"planned":effects.planned,
        "skipped":skipped,"preview":preview});
    // Un aperçu de répartition peut devenir caduc à minuit ou quand un créneau
    // commence. Je vérifie aussi le contenu recalculé avant de l'appliquer.
    let digest = fingerprint(&json!([
        undo,
        rev,
        req["id"],
        delta,
        receipt["planned"],
        receipt["remaining"],
        receipt["skipped"]
    ]));
    if preview {
        db.execute(
            "INSERT OR REPLACE INTO previews(id,digest) VALUES(?,?)",
            params![request, digest],
        )?;
        return Ok(receipt);
    }
    let approved: Option<String> = db
        .query_row("SELECT digest FROM previews WHERE id=?", [request], |r| {
            r.get(0)
        })
        .optional()?;
    if undo && !skipped.is_empty() {
        ensure!(
            approved.is_some(),
            "Relis l’annulation partielle avant de l’appliquer."
        );
    }
    if let Some(approved) = approved {
        ensure!(
            approved == digest,
            "La proposition a changé. Redemande un aperçu."
        );
    }
    for d in &delta {
        let body = d.after.as_ref().map(serde_json::to_string).transpose()?;
        let version = versions.get(&d.id).copied().unwrap_or(next);
        db.execute(
            "INSERT INTO records(id,version,body) VALUES(?1,?2,?3)
            ON CONFLICT(id) DO UPDATE SET version=?2,body=?3",
            params![d.id, version, body],
        )?;
        let stored: Option<String> =
            db.query_row("SELECT body FROM records WHERE id=?", [&d.id], |r| r.get(0))?;
        ensure!(
            body == stored,
            "Impossible de relire la modification. L’opération est annulée."
        );
    }
    if let Some(target) = &inverse_of {
        ensure!(
            db.execute(
                "UPDATE log SET undone_by=? WHERE id=? AND undone_by IS NULL",
                params![request, target]
            )? == 1,
            "Opération déjà annulée."
        );
    }
    db.execute("INSERT INTO log(id,revision,at,fingerprint,receipt,delta,inverse_of) VALUES(?,?,?,?,?,?,?)",
        params![request,next,iso(now),signature,receipt.to_string(),serde_json::to_string(&delta)?,inverse_of])?;
    if next != rev {
        db.execute("DELETE FROM previews", [])?;
    } else {
        db.execute("DELETE FROM previews WHERE id=?", [request])?;
    }
    Ok(receipt)
}
