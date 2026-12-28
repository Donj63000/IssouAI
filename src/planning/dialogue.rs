//! Je ne recopie jamais le planning dans un fil Chat. Les identifiants de ce
//! journal ne sont exploitables que par les outils locaux ci-dessous.
mod appointment;
mod followup;
mod interpret;
#[cfg(test)]
mod tests;
mod tools;

use super::{calendar, reminders};
use crate::{
    agent::Brain,
    platform,
    storage::{shorten, valid_id},
};
use anyhow::{Context, Result, bail, ensure};
use chrono::{Local, NaiveDate};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::path::Path;
use tokio_util::sync::CancellationToken;

fn db(root: &Path) -> Result<Connection> {
    let db = Connection::open(crate::policy::safe_join(
        root,
        "planning-dialogues.sqlite3",
    )?)?;
    db.busy_timeout(std::time::Duration::from_secs(4))?;
    db.execute_batch("PRAGMA foreign_keys=ON;PRAGMA trusted_schema=OFF;
        CREATE TABLE IF NOT EXISTS discussions(
         id TEXT PRIMARY KEY, title TEXT NOT NULL DEFAULT 'Nouvel échange',
         draft TEXT NOT NULL DEFAULT '', state TEXT NOT NULL DEFAULT '{}', touched INTEGER NOT NULL);
        CREATE TABLE IF NOT EXISTS exchanges(
         seq INTEGER PRIMARY KEY, thread TEXT NOT NULL REFERENCES discussions(id) ON DELETE CASCADE,
         dialogue TEXT NOT NULL);
        CREATE INDEX IF NOT EXISTS by_dialogue ON exchanges(thread,seq);")?;
    Ok(db)
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}
fn items<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v[k].as_array().map(Vec::as_slice).unwrap_or_default()
}
fn now() -> i64 {
    Local::now().timestamp_millis()
}
fn state(db: &Connection, key: &str) -> Result<Value> {
    let raw: String = db
        .query_row("SELECT state FROM discussions WHERE id=?", [key], |r| {
            r.get(0)
        })
        .context("Ce fil de planning est fermé.")?;
    Ok(serde_json::from_str(&raw)?)
}
fn load(db: &Connection, key: &str) -> Result<Value> {
    let state = state(db, key)?;
    let draft: String = db.query_row("SELECT draft FROM discussions WHERE id=?", [key], |r| {
        r.get(0)
    })?;
    let threads = db
        .prepare("SELECT id,title FROM discussions ORDER BY touched DESC,rowid DESC")?
        .query_map([], |r| {
            Ok(json!({"id":r.get::<_,String>(0)?,"title":r.get::<_,String>(1)?}))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut turns = vec![];
    for row in db
        .prepare("SELECT dialogue FROM exchanges WHERE thread=? ORDER BY seq DESC LIMIT 100")?
        .query_map([key], |r| r.get::<_, String>(0))?
    {
        turns.push(serde_json::from_str::<Value>(&row?)?);
    }
    turns.reverse();
    Ok(
        json!({"thread":key,"threads":threads,"draft":draft,"turns":turns,
        "pending":state["pending"],"token":state["token"],"day":state["day"],"to":state["to"],"today":Local::now().date_naive().to_string()}),
    )
}

fn remember(root: &Path, key: &str, text: &str, answer: &str, mut next: Value) -> Result<Value> {
    let mut db = db(root)?;
    let tx = db.transaction()?;
    next["token"] = json!(platform::id());
    let turn = json!({"input":text,"answer":answer,"at":now()});
    tx.execute(
        "INSERT INTO exchanges(thread,dialogue) VALUES(?,?)",
        params![key, turn.to_string()],
    )?;
    // L’envoi retire les espaces extérieurs. Je conserve uniquement un brouillon
    // différent, par exemple un texte déjà commencé pendant la réponse.
    let draft: String = tx.query_row("SELECT draft FROM discussions WHERE id=?", [key], |r| {
        r.get(0)
    })?;
    tx.execute(
        "UPDATE discussions SET state=?1,touched=?2,draft=?3,
        title=CASE WHEN title='Nouvel échange' THEN ?4 ELSE title END WHERE id=?5",
        params![
            next.to_string(),
            now(),
            if draft.trim() == text { "" } else { &draft },
            shorten(text, 48),
            key
        ],
    )?;
    tx.commit()?;
    load(&db, key)
}

pub(crate) fn sessions(root: &Path, req: &Value) -> Result<Value> {
    let mut conn = db(root)?;
    let mut key = s(req, "thread").to_owned();
    ensure!(
        key.is_empty() || valid_id(&key),
        "Fil de planning invalide."
    );
    match s(req, "op") {
        "draft" => {
            let text = s(req, "text");
            ensure!(text.len() <= 32768, "Brouillon trop long.");
            conn.execute(
                "UPDATE discussions SET draft=? WHERE id=?",
                params![text, key],
            )?;
            return Ok(json!({}));
        }
        "confirm" | "refuse" => {
            let p = state(&conn, &key)?;
            let proposal = &p["pending"];
            ensure!(
                proposal.is_object() && s(proposal, "id") == s(req, "proposal"),
                "Cette proposition a été remplacée ou traitée."
            );
            let accepted = req["op"] == "confirm";
            let mut next = p.clone();
            next["pending"] = Value::Null;
            let response = if accepted {
                let mut cmd = proposal["request"].clone();
                if cmd["op"] != "undo" {
                    cmd["op"] = json!("apply");
                }
                let receipt = calendar::run(root, &cmd)?;
                tools::receipt(&receipt, &mut next)
            } else {
                "Proposition refusée. Ton agenda reste inchangé.".to_owned()
            };
            let text = req["decisionText"]
                .as_str()
                .unwrap_or_else(|| text_for_decision(accepted));
            next["previous"] = json!(text);
            next["answer"] = json!(shorten(&response, 650));
            return remember(root, &key, text, &response, next);
        }
        "deleteThread" => {
            conn.execute("DELETE FROM discussions WHERE id=?", [&key])?;
            key.clear();
        }
        "session" | "newThread" => {}
        _ => bail!("Opération de dialogue inconnue."),
    }
    let tx = conn.transaction()?;
    if key.is_empty() {
        key = tx
            .query_row(
                "SELECT id FROM discussions ORDER BY touched DESC,rowid DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or_default();
    }
    if key.is_empty() || req["op"] == "newThread" {
        key = platform::id();
        tx.execute(
            "INSERT INTO discussions(id,touched) VALUES(?,?)",
            params![key, now()],
        )?;
    } else {
        tx.execute(
            "UPDATE discussions SET touched=? WHERE id=?",
            params![now(), key],
        )?;
    }
    tx.commit()?;
    load(&conn, &key)
}
fn text_for_decision(accepted: bool) -> &'static str {
    if accepted {
        "Je confirme."
    } else {
        "Je refuse."
    }
}

// Un accord est un message utilisateur explicite et ne peut pas être produit par Qwen.
fn normalized(text: &str) -> String {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|v| !v.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}
pub(crate) fn immediate(root: &Path, req: &Value, diagnostic: bool) -> Result<Option<Value>> {
    let key = s(req, "thread");
    let text = s(req, "text").trim();
    ensure!(
        !text.is_empty() && text.chars().count() <= 3500,
        "Écris une demande de 1 à 3 500 caractères."
    );
    let input = normalized(text);
    let mut st = state(&db(root)?, key)?;
    ensure!(
        s(&st, "token") == s(req, "token"),
        "Le dialogue a changé. Recharge le fil."
    );
    // Une réponse à un rappel reste liée à ce rappel. Un « oui » ne peut pas
    // approuver en parallèle une suppression en attente dans la conversation.
    let replying = !s(req, "alertId").is_empty();
    let today = Local::now().date_naive();
    if !replying && let Some(decoded) = appointment::interpret(text, &st, today)? {
        return finish(root, key, text, &decoded, &st, st.clone(), today).map(Some);
    }
    if !replying && st["pending"].is_object() && !text.contains('?') {
        let confirm = matches!(
            input.as_str(),
            "oui"
                | "oui applique"
                | "oui applique ces changements"
                | "je confirme"
                | "confirme"
                | "valide"
                | "je valide"
                | "appliquer"
                | "applique"
                | "oui je confirme"
                | "oui vas y"
                | "vas y"
                | "oui fais ça"
                | "d accord applique"
                | "parfait applique ça"
        );
        let decline = matches!(
            input.as_str(),
            "non"
                | "refuse"
                | "je refuse"
                | "annule"
                | "annuler"
                | "non merci"
                | "oublie"
                | "laisse tomber"
        );
        if confirm || decline {
            ensure!(
                s(req, "proposal") == s(&st["pending"], "id"),
                "Relis le nouvel aperçu avant de confirmer."
            );
            return sessions(root,&json!({"op":if confirm{"confirm"}else{"refuse"},"thread":key,"proposal":req["proposal"],"decisionText":text})).map(Some);
        }
    }
    if !replying
        && matches!(
            input.as_str(),
            "annule la dernière modification"
                | "annule la dernière action"
                | "annule le dernier changement"
                | "annule la dernière réorganisation"
                | "annule ça"
                | "reviens en arrière"
                | "annule"
                | "annuler"
        )
    {
        let history = calendar::run(root, &json!({"op":"history"}))?;
        ctx_clear_duration(&mut st);
        let id = platform::id();
        let mut cmd =
            json!({"op":"undo","revision":history["revision"],"requestId":id,"preview":true});
        if input == "annule la dernière réorganisation" {
            cmd["id"] = json!(history["lastPlanId"].as_str().context(
                "Aucune réorganisation identifiable à annuler. Vérifie l’historique du planning."
            )?);
        }
        let preview = calendar::run(root, &cmd)?;
        cmd["preview"] = json!(false);
        cmd["partial"] = json!(!items(&preview, "skipped").is_empty());
        let summary = tools::describe(&preview);
        st["pending"] = json!({"id":id,"request":cmd,"summary":summary,"preview":preview});
        return remember(
            root,
            key,
            text,
            &format!("Voici le retour en arrière proposé.\n{summary}\nTu confirmes ?"),
            st,
        )
        .map(Some);
    }
    if let Some(answer) = followup::notice(root, req, &input, &mut st, diagnostic)? {
        ctx_clear_duration(&mut st);
        st["pending"] = Value::Null;
        st["previous"] = json!(text);
        st["answer"] = json!(shorten(&answer, 650));
        return remember(root, key, text, &answer, st).map(Some);
    }
    if !replying
        && let Some(decoded) =
            followup::interpret(text, &st, today)?.or(followup::simple(text, today)?)
    {
        return finish(
            root,
            key,
            text,
            &decoded,
            &st,
            st.clone(),
            Local::now().date_naive(),
        )
        .map(Some);
    }
    Ok(None)
}

pub(crate) async fn ask(
    root: &Path,
    req: &Value,
    brain: &impl Brain,
    cancel: &CancellationToken,
) -> Result<Value> {
    let key = s(req, "thread");
    let text = s(req, "text").trim();
    let original = state(&db(root)?, key)?;
    let mut ctx = original.clone();
    let today = Local::now().date_naive();
    if !s(req, "alertId").is_empty() {
        let current = reminders::linked_item(root, s(req, "alertId"))?;
        ctx["refs"] = json!([tools::reference(&current["item"])]);
        ctx["revision"] = current["revision"].clone();
        ctx["answer"] = json!(format!(
            "Réponse au rappel de {}",
            tools::line(&current["item"])
        ));
        ctx["pending"] = Value::Null;
    }
    let decoded = match followup::interpret(text, &ctx, today)? {
        Some(intent) => intent,
        None => {
            let facts = interpret::facts(root, &ctx, text, today)?;
            interpret::decode(brain, text, &ctx, &facts, today, cancel).await?
        }
    };
    ensure!(!cancel.is_cancelled(), "Demande annulée.");
    finish(root, key, text, &decoded, &original, ctx, today)
}

fn finish(
    root: &Path,
    key: &str,
    text: &str,
    decoded: &Value,
    original: &Value,
    mut ctx: Value,
    today: NaiveDate,
) -> Result<Value> {
    let live = state(&db(root)?, key)?;
    ensure!(
        &live == original,
        "La conversation a changé. Redemande-moi le changement."
    );
    ctx_clear_duration(&mut ctx);
    let result = match appointment::ask_duration(decoded, &mut ctx) {
        Some(question) => Ok(question),
        None => tools::execute(root, text, decoded, &mut ctx, today),
    };
    let answer = match result {
        Ok(msg) => msg,
        Err(e) => {
            ctx = live;
            ctx_clear_duration(&mut ctx);
            ctx["pending"] = Value::Null;
            format!("Je n’ai pas pu terminer cette demande. {e:#}")
        }
    };
    ctx["previous"] = json!(shorten(text, 650));
    ctx["answer"] = json!(shorten(&answer, 650));
    remember(root, key, text, &answer, ctx)
}

fn ctx_clear_duration(ctx: &mut Value) {
    if let Some(fields) = ctx.as_object_mut() {
        fields.remove("awaitingDuration");
    }
}
