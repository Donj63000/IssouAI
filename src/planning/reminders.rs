//! Je garde les rappels à part des conversations et du modèle. La fenêtre et
//! le réveil Windows partagent les mêmes reçus, même après un redémarrage.
mod native;
mod sound;
#[cfg(test)]
mod tests;

use anyhow::{Context, Result, bail, ensure};
use chrono::{Duration, Local, NaiveDate, NaiveDateTime as Moment, NaiveTime, TimeZone, Timelike};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub use native::background_entry;
pub(crate) use native::{identify_shortcut, unregister};

const DATE: &str = "%Y-%m-%d";
const FORMAT: &str = "%Y-%m-%dT%H:%M";
const PRECISE: &str = "%Y-%m-%dT%H:%M:%S";

fn open(root: &Path) -> Result<Connection> {
    let db = Connection::open(crate::policy::safe_join(root, "planning-rappels.sqlite3")?)?;
    db.busy_timeout(std::time::Duration::from_secs(5))?;
    db.execute_batch(
        "PRAGMA trusted_schema=OFF;
         CREATE TABLE IF NOT EXISTS status(k TEXT PRIMARY KEY, v TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS closed(id TEXT PRIMARY KEY);
         CREATE TABLE IF NOT EXISTS notices(
            id TEXT PRIMARY KEY, at TEXT NOT NULL, payload TEXT NOT NULL,
            acknowledged INTEGER NOT NULL DEFAULT 0, pending INTEGER NOT NULL DEFAULT 0
         );
         CREATE INDEX IF NOT EXISTS by_delivery ON notices(pending,at);",
    )?;
    Ok(db)
}

fn get(db: &Connection, key: &str) -> Result<String> {
    Ok(db
        .query_row("SELECT v FROM status WHERE k=?1", [key], |r| r.get(0))
        .optional()?
        .unwrap_or_default())
}

fn set(db: &Connection, key: &str, value: &str) -> Result<()> {
    db.execute(
        "INSERT INTO status(k,v) VALUES(?1,?2)
        ON CONFLICT(k) DO UPDATE SET v=excluded.v WHERE v<>excluded.v",
        [key, value],
    )?;
    Ok(())
}

fn stamp(t: Moment) -> String {
    t.format(FORMAT).to_string()
}
fn precise(t: Moment) -> String {
    t.format(PRECISE).to_string()
}
fn minute(t: Moment) -> Moment {
    t.date().and_hms_opt(t.hour(), t.minute(), 0).unwrap()
}
fn parse(s: &str) -> Result<Moment> {
    Ok(Moment::parse_from_str(s, FORMAT)?)
}
fn time(s: &str) -> Result<NaiveTime> {
    Ok(NaiveTime::parse_from_str(s, "%H:%M")?)
}
fn text<'a>(item: &'a Value, key: &str) -> &'a str {
    item[key].as_str().unwrap_or_default()
}
fn enabled(settings: &Value, key: &str) -> bool {
    settings[key].as_bool().unwrap_or(true)
}
fn quiet(settings: &Value, at: NaiveTime) -> bool {
    if !enabled(settings, "quiet") {
        return false;
    }
    let start =
        time(text(settings, "quietStart")).unwrap_or(NaiveTime::from_hms_opt(22, 0, 0).unwrap());
    let end = time(text(settings, "quietEnd")).unwrap_or(NaiveTime::from_hms_opt(7, 0, 0).unwrap());
    if start <= end {
        start <= at && at < end
    } else {
        at >= start || at < end
    }
}
fn key(parts: &Value) -> String {
    format!("{:x}", Sha256::digest(parts.to_string()))[..24].to_owned()
}
// « 24 h avant » est une durée réelle, « la veille à 18 h » est une
// consigne à l'heure locale. Elles peuvent diverger au changement d'heure.
fn shift(start: Moment, delta: Duration) -> Result<Moment> {
    for offset in 0..=180 {
        if let Some(t) = Local
            .from_local_datetime(&(start + Duration::minutes(offset)))
            .earliest()
        {
            return t
                .checked_add_signed(delta)
                .map(|d| d.naive_local())
                .context("Date de rappel invalide.");
        }
    }
    bail!("Heure de rappel indisponible sur ce fuseau.")
}
pub(super) fn deadline(start: Moment, rule: &Value) -> Result<Moment> {
    let clock = text(rule, "time");
    if !clock.is_empty() {
        return shift(
            start
                .date()
                .pred_opt()
                .context("Date de rappel invalide.")?
                .and_time(time(clock)?),
            Duration::zero(),
        );
    }
    let n = rule["minutes"]
        .as_i64()
        .context("Délai du rappel absent.")?;
    ensure!(
        (0..=43200).contains(&n),
        "Délai en dehors des 30 jours prévus."
    );
    shift(start, -Duration::minutes(n))
}

#[derive(Default)]
struct Agenda {
    // La clé de l’occurrence et l’horaire de départ permettent d’invalider
    // aussi un report lorsque son rendez-vous est déplacé ou retiré.
    by_id: BTreeMap<String, Value>,
}

impl Agenda {
    fn add(&mut self, parts: Value, mut v: Value, at: Moment) {
        let id = key(&parts);
        v["id"] = json!(id);
        v["at"] = json!(stamp(at));
        v["read"] = json!(false);
        self.by_id.insert(id, v);
    }
    fn item(&mut self, item: &Value, start: Moment, task: bool) -> Result<()> {
        for rule in item["reminders"].as_array().into_iter().flatten() {
            let mode = text(rule, "type");
            ensure!(
                matches!(mode, "windows" | "bubble" | "alarm"),
                "Type de rappel inconnu."
            );
            let at = deadline(start, rule)?;
            let title = text(item, "title");
            let verb = if task { "Échéance" } else { "Début" };
            let message = if mode == "bubble" {
                let context = if task {
                    "Ta tâche arrive à échéance"
                } else {
                    "Tu as rendez-vous"
                };
                format!(
                    "{context} le {} à {}.",
                    start.format("%d/%m"),
                    start.format("%H h %M")
                )
            } else {
                format!(
                    "{verb} le {} à {}.",
                    start.format("%d/%m"),
                    start.format("%H h %M")
                )
            };
            let mut alert = json!({
                "type":mode, "title":title, "start":stamp(start),
                "message":message
            });
            if task {
                alert["taskId"] = item["id"].clone();
            } else {
                alert["eventId"] = item["id"].clone();
                alert["occurrence"] = item["occurrence"].clone();
            }
            self.add(
                json!([
                    item["id"],
                    task,
                    item["occurrence"],
                    stamp(start),
                    stamp(at),
                    mode
                ]),
                alert,
                at,
            );
        }
        Ok(())
    }

    fn load(req: &Value, today: NaiveDate) -> Result<Self> {
        let settings = &req["settings"];
        let tasks = req["tasks"]
            .as_array()
            .context("Liste des tâches manquante.")?;
        let events = req["events"]
            .as_array()
            .context("Liste des événements manquante.")?;
        let done = tasks
            .iter()
            .filter(|t| t["done"] == true)
            .map(|t| text(t, "id"))
            .collect::<BTreeSet<_>>();
        let mut schedule = Self::default();
        let mut items = Vec::new();
        let mut assigned = BTreeSet::new();
        for event in events {
            let task = text(event, "taskId");
            if !task.is_empty() {
                if done.contains(task) {
                    continue;
                }
                assigned.insert(task);
            }
            let start = parse(text(event, "start"))?;
            schedule.item(event, start, false)?;
            items.push((start, event));
        }
        items.sort_by_key(|(start, _)| *start);
        for task in tasks {
            if task["done"] == true
                || text(task, "due").is_empty()
                || assigned.contains(text(task, "id"))
                || task["reservedMinutes"].as_i64().unwrap_or(0) > 0
            {
                continue;
            }
            let date = NaiveDate::parse_from_str(text(task, "due"), DATE)?;
            if date < today - Duration::days(1) || date > today + Duration::days(32) {
                continue;
            }
            let end = time(text(settings, "dayEnd"))
                .unwrap_or(NaiveTime::from_hms_opt(20, 0, 0).unwrap());
            schedule.item(task, date.and_time(end), true)?;
        }
        for offset in -1..=1 {
            let date = today + Duration::days(offset);
            for (mode, title) in [("morning", "Ma journée"), ("evening", "Bilan du soir")] {
                let clock = text(settings, mode);
                if clock.is_empty() {
                    continue;
                }
                let at = shift(date.and_time(time(clock)?), Duration::zero())?;
                let message = summary(mode, date, &items, tasks);
                schedule.add(
                    json!([mode, date.to_string()]),
                    json!({"type":mode,"title":title,"message":message}),
                    at,
                );
            }
        }
        Ok(schedule)
    }
}

fn summary(mode: &str, date: NaiveDate, events: &[(Moment, &Value)], tasks: &[Value]) -> String {
    let day = date.to_string();
    let mut due = tasks
        .iter()
        .filter(|t| {
            t["done"] != true && !text(t, "due").is_empty() && text(t, "due") <= day.as_str()
        })
        .collect::<Vec<_>>();
    due.sort_by_key(|t| {
        (
            std::cmp::Reverse(t["priority"].as_i64().unwrap_or(1)),
            text(t, "due"),
        )
    });
    let overdue = due
        .iter()
        .take(3)
        .map(|t| text(t, "title"))
        .collect::<Vec<_>>()
        .join(", ");
    let mut lines = Vec::new();
    if mode == "morning" {
        let appointments = events
            .iter()
            .filter(|(start, _)| start.date() == date)
            .collect::<Vec<_>>();
        if appointments.is_empty() {
            lines.push("Aucun engagement prévu aujourd’hui.".to_string());
        }
        for (start, event) in appointments.iter().take(4) {
            lines.push(format!(
                "{} · {}",
                start.format("%H h %M"),
                text(event, "title")
            ));
        }
        if appointments.len() > 4 {
            lines.push(format!("Et {} autres engagements.", appointments.len() - 4));
        }
    } else {
        let finished = tasks
            .iter()
            .filter(|t| t["done"] == true && text(t, "due") == day)
            .count();
        let remaining: i64 = tasks
            .iter()
            .filter(|t| t["done"] != true)
            .filter_map(|t| t["remainingMinutes"].as_i64())
            .sum();
        lines.push(format!(
            "Tâches du jour terminées : {finished}. Temps restant à placer : {remaining} min."
        ));
    }
    if !overdue.is_empty() {
        lines.push(format!(
            "À traiter en priorité ({}) : {overdue}.",
            due.len()
        ));
    }
    lines.join(" ")
}

fn inbox(db: &Connection) -> Result<Value> {
    let mut stmt=db.prepare("SELECT payload,acknowledged FROM notices WHERE pending=0 ORDER BY at DESC,rowid DESC LIMIT 200")?;
    let mut rows = stmt.query([])?;
    let mut alerts = Vec::new();
    while let Some(row) = rows.next()? {
        let mut card: Value = serde_json::from_str(&row.get::<_, String>(0)?)?;
        card["read"] = json!(row.get::<_, bool>(1)?);
        alerts.push(card);
    }
    Ok(json!({"alerts":alerts,"warning":get(db,"warning")?}))
}

/// La conversation ne reçoit que la fiche attachée au reçu sélectionné.
/// Je relis sa version actuelle, même si le contrôle périodique n'a pas
/// encore constaté le déplacement ou la suppression d'une occurrence.
pub(super) fn linked_item(root: &Path, id: &str) -> Result<Value> {
    const STALE: &str =
        "Le rappel a changé ou n’est plus disponible. Rouvre le centre de notifications.";
    ensure!(crate::storage::valid_id(id), "{STALE}");
    let (payload, read): (String, bool) = open(root)?
        .query_row(
            "SELECT payload,acknowledged FROM notices WHERE id=?1 AND pending=0",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?
        .context(STALE)?;
    let mut alert: Value = serde_json::from_str(&payload)?;
    ensure!(alert["id"] == id, "{STALE}");
    alert["read"] = json!(read);
    let (collection, field) = match (alert["eventId"].is_string(), alert["taskId"].is_string()) {
        (true, false) => ("events", "eventId"),
        (false, true) => ("tasks", "taskId"),
        _ => bail!(
            "Cette synthèse ne désigne pas une seule fiche. Précise le rendez-vous ou la tâche."
        ),
    };
    // Pour une exception déplacée la date d'origine reste son identifiant.
    // Le jour où elle est effectivement visible est porté par « start ».
    let day = parse(text(&alert, "start"))?.date();
    let data = super::calendar::run(
        root,
        &json!({
            "op":"list","from":day.to_string(),"to":day.to_string()
        }),
    )?;
    let schedule = Agenda::load(&data, day)?;
    let current = schedule.by_id.get(id).context(STALE)?;
    ensure!(
        [field, "occurrence", "start", "type"]
            .iter()
            .all(|&k| current[k] == alert[k]),
        "{STALE}"
    );
    let item = data[collection]
        .as_array()
        .context(STALE)?
        .iter()
        .find(|item| {
            item["id"] == current[field]
                && item["occurrence"] == current["occurrence"]
                && (field == "taskId" || item["start"] == current["start"])
        })
        .context(STALE)?;
    Ok(json!({"revision":data["revision"],"item":item,"alert":alert}))
}

fn update(db: &mut Connection, req: &Value, now: Moment, native: bool) -> Result<Value> {
    let id = text(req, "id");
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let until = if text(req, "op") == "ack" {
        ensure!(
            tx.execute(
                "UPDATE notices SET acknowledged=1 WHERE id=?1 AND pending=0",
                [id]
            )? == 1,
            "Rappel introuvable."
        );
        None
    } else {
        let delay = req["minutes"]
            .as_i64()
            .context("Précise un délai en minutes.")?;
        ensure!(
            (1..=1440).contains(&delay),
            "Le report doit durer entre une minute et un jour."
        );
        // Le rendez-vous est défini à la minute, le report part de l'instant
        // du clic. Un clic à 14 h 30 min 59 s doit laisser toute la minute.
        let start = if now.nanosecond() == 0 {
            now
        } else {
            now.with_nanosecond(0)
                .context("Heure de report invalide.")?
                + Duration::seconds(1)
        };
        let at = shift(start, Duration::minutes(delay))?;
        ensure!(
            tx.execute(
                "UPDATE notices SET at=?1,pending=1,acknowledged=0 WHERE id=?2 AND pending=0",
                params![precise(at), id]
            )? == 1,
            "Ce rappel est introuvable ou déjà reporté."
        );
        Some(stamp(at))
    };
    // Le dialogue peut aussi acquitter ou reporter une alerte. La fenêtre
    // recevra le retrait même si la commande est arrivée par un autre écran.
    tx.execute("INSERT OR IGNORE INTO closed(id) VALUES(?1)", [id])?;
    tx.execute("DELETE FROM status WHERE k='open' AND v=?1", [id])?;
    tx.commit()?;
    if native {
        sound::stop();
        let _ = native::dismiss(id);
    }
    let mut result = inbox(db)?;
    if let Some(at) = until {
        result["snoozedUntil"] = json!(at);
    }
    Ok(result)
}

struct Batch {
    visible: Vec<Value>,
    dismiss: Vec<String>,
    next: Option<Moment>,
    open_id: String,
    inbox_changed: bool,
}

fn collect(db: &mut Connection, req: &Value, now: Moment, background: bool) -> Result<Batch> {
    let settings = &req["settings"];
    let mut agenda = Agenda::load(req, now.date())?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut batch = Batch {
        visible: vec![],
        dismiss: vec![],
        next: None,
        open_id: String::new(),
        inbox_changed: false,
    };
    if !background {
        batch.open_id = get(&tx, "open")?;
        if !batch.open_id.is_empty() {
            set(&tx, "open", "")?;
        }
    }
    let last = parse(&get(&tx, "last")?)
        .unwrap_or_else(|_| minute(now))
        .min(now);
    let since = last.max(now - Duration::days(1));
    let today_before = stamp((now - Duration::days(1)).date().and_time(NaiveTime::MIN));
    let mut known = BTreeSet::new();
    let mut reports = BTreeMap::new();
    {
        let mut stmt =
            tx.prepare("SELECT id,at,pending,payload FROM notices WHERE at>=?1 OR pending=1")?;
        let mut rows = stmt.query([&today_before])?;
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            let at: String = row.get(1)?;
            let pending: bool = row.get(2)?;
            if !agenda.by_id.contains_key(&id) {
                let old: Value = serde_json::from_str(&row.get::<_, String>(3)?)?;
                let source = old["start"].as_str().unwrap_or_else(|| text(&old, "at"));
                // Un reçu historique ou une synthèse peut être reporté
                // volontairement, sans devoir rouvrir l'ancien agenda.
                if old["missed"] == true
                    || source < today_before.as_str()
                    || (old["snoozed"] == true && old["start"].is_null())
                {
                    if pending {
                        agenda.by_id.insert(id.clone(), old);
                    }
                } else {
                    batch.dismiss.push(id.clone());
                }
            }
            if let Some(alert) = agenda.by_id.get_mut(&id) {
                if pending {
                    // Les anciens reports, enregistrés à la minute, restent lisibles.
                    let when = Moment::parse_from_str(&at, PRECISE).or_else(|_| parse(&at))?;
                    reports.insert(id, when);
                    alert["at"] = json!(stamp(when));
                    alert["snoozed"] = json!(true);
                } else {
                    known.insert(id);
                }
            }
        }
    }
    for id in &batch.dismiss {
        tx.execute("DELETE FROM notices WHERE id=?1", [id])?;
    }
    if !background {
        let mut closed = tx.prepare("SELECT id FROM closed")?;
        for id in closed.query_map([], |r| r.get::<_, String>(0))? {
            batch.dismiss.push(id?);
        }
        tx.execute("DELETE FROM closed", [])?;
        batch.dismiss.sort_unstable();
        batch.dismiss.dedup();
        if !batch.open_id.is_empty()
            && (batch.dismiss.contains(&batch.open_id)
                || !tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM notices WHERE id=?1 AND pending=0)",
                    [&batch.open_id],
                    |row| row.get::<_, bool>(0),
                )?)
        {
            batch.open_id.clear();
        }
    }
    let mut missed = 0;
    for (id, alert) in agenda.by_id {
        if known.contains(&id) {
            continue;
        }
        let at = match reports.get(&id) {
            Some(when) => *when,
            None => parse(text(&alert, "at"))?,
        };
        if at > now {
            if !quiet(settings, at.time()) && can_notify(&alert, settings, true) {
                batch.next = Some(batch.next.map_or(at, |n| n.min(at)));
            }
            continue;
        }
        if at < since && alert["snoozed"] != true {
            continue;
        }
        let inserted = tx.execute(
            "INSERT INTO notices(id,at,payload) VALUES(?1,?2,?3)
            ON CONFLICT(id) DO UPDATE SET at=excluded.at,pending=0,payload=excluded.payload WHERE pending=1",
            params![id, stamp(at), alert.to_string()],
        )?;
        batch.inbox_changed |= inserted > 0;
        if inserted == 0
            || quiet(settings, at.time())
            || quiet(settings, now.time())
            || (background && !can_notify(&alert, settings, true))
        {
            continue;
        }
        if now - at >= Duration::minutes(2) {
            missed += 1;
        } else {
            batch.visible.push(alert);
        }
    }
    if missed > 0 {
        let id = key(&json!(["missed", stamp(now)]));
        let alert = json!({"id":id,"type":"bubble","at":stamp(now),"title":"Rappels passés",
            "message":format!("{missed} rappel(s) à consulter dans le centre de notifications."),
            "missed":true,"read":false});
        if tx.execute(
            "INSERT OR IGNORE INTO notices(id,at,payload) VALUES(?1,?2,?3)",
            params![id, stamp(now), alert.to_string()],
        )? == 1
        {
            batch.visible.push(alert);
        }
    }
    if last.date() != now.date() {
        tx.execute(
            "DELETE FROM notices WHERE at<?1 AND pending=0",
            [stamp(now - Duration::days(90))],
        )?;
    }
    if get(&tx, "last")? != stamp(now) {
        set(&tx, "last", &stamp(now))?;
    }
    tx.commit()?;
    Ok(batch)
}

fn can_notify(card: &Value, settings: &Value, background: bool) -> bool {
    enabled(settings, "windows")
        && (matches!(text(card, "type"), "windows" | "morning" | "evening")
            || (background && enabled(settings, "fallback")))
}

fn volume(v: &Value) -> u8 {
    v["volume"].as_u64().unwrap_or(70).min(100) as u8
}

fn tick(
    db: &mut Connection,
    req: &Value,
    now: Moment,
    native: bool,
    background: bool,
) -> Result<Value> {
    let mut batch = collect(db, req, now, background)?;
    let mut warning = String::new();
    let s = &req["settings"];
    if native {
        if let Err(e) = native::schedule(db, s, now, batch.next) {
            warning = format!("Rappels après fermeture indisponibles. {e:#}");
        }
        for id in &batch.dismiss {
            let _ = native::dismiss(id);
        }
        let mut sent = BTreeSet::new();
        let mut play = false;
        let mut alarm = false;
        for card in &mut batch.visible {
            let show = can_notify(card, s, background) || (background && card["missed"] == true);
            let event_id = card["eventId"]
                .as_str()
                .or_else(|| card["taskId"].as_str())
                .unwrap_or_else(|| text(card, "id"));
            if show
                && sent.insert((
                    event_id.to_owned(),
                    text(card, "start").to_owned(),
                    text(card, "at").to_owned(),
                ))
            {
                match native::toast(
                    card,
                    enabled(s, "private"),
                    background && card["missed"] != true && enabled(s, "sound") && volume(s) > 0,
                ) {
                    Ok(()) => card["nativeShown"] = json!(true),
                    Err(e) => warning = format!("Notification Windows indisponible. {e:#}"),
                }
            }
            if card["missed"] != true && !background {
                play = true;
                alarm |= card["type"] == "alarm";
            }
        }
        if play && enabled(s, "sound") {
            sound::ring(volume(s), alarm);
        }
    }
    set(db, "warning", &warning)?;
    let mut result = json!({"alerts":batch.visible,"dismiss":batch.dismiss,"inboxChanged":batch.inbox_changed,"warning":warning});
    if !batch.open_id.is_empty() {
        result["openId"] = json!(batch.open_id);
    }
    Ok(result)
}

pub fn run(root: &Path, req: &Value, diagnostic: bool) -> Result<Value> {
    let now = Local::now().naive_local();
    let live = !diagnostic
        && !cfg!(test)
        && crate::model::local_data()
            .as_deref()
            .is_ok_and(|p| p == root)
        && root.join("planning-active").is_file();
    match text(req, "op") {
        "tick" => tick(&mut open(root)?, req, now, live, false),
        "inbox" => inbox(&open(root)?),
        "ack" | "snooze" => update(&mut open(root)?, req, now, live),
        "previewSound" | "stopSound" => {
            if live {
                if req["op"] == "stopSound" {
                    sound::stop();
                } else {
                    sound::ring(volume(req), req["type"] == "alarm");
                }
            }
            Ok(json!({"ok":true}))
        }
        _ => bail!("Commande de rappel inconnue."),
    }
}
