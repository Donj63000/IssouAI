//! Je garde le planning indépendant du stockage des autres modes et de leurs outils Web.
pub mod calendar;
pub(crate) mod dialogue;
pub mod reminders;
pub mod voice;

use anyhow::{Context, Result, bail};
use chrono::{Duration, Local};
use serde_json::{Value, json};
use std::path::Path;

pub(crate) fn command(root: &Path, req: &Value, diagnostic: bool) -> Result<Value> {
    let op = req["op"]
        .as_str()
        .context("Commande de planning manquante.")?;
    match op {
        "open" => {
            let today = Local::now().date_naive();
            let data = calendar::run(
                root,
                &json!({"op":"list","from":today.to_string(),"to":today.to_string()}),
            )?;
            let mut session = dialogue::sessions(root, &json!({"op":"session"}))?;
            session["settings"] = data["settings"].clone();
            let marker = root.join("planning-active");
            session["first"] = json!(!marker.exists());
            if !marker.exists() {
                std::fs::File::create_new(marker)?;
            }
            Ok(session)
        }
        "session" | "newThread" | "deleteThread" | "draft" | "confirm" | "refuse" => {
            dialogue::sessions(root, req)
        }
        "list" | "history" | "preview" | "apply" | "undo" | "free" => calendar::run(root, req),
        "inbox" | "ack" | "snooze" | "previewSound" | "stopSound" => {
            reminders::run(root, req, diagnostic)
        }
        "voiceStatus" | "speak" | "listen" | "voiceStop" => voice::run(req, diagnostic),
        _ => bail!("Commande inconnue dans le Planning."),
    }
}

pub(crate) fn tick(root: &Path, diagnostic: bool) -> Result<Value> {
    let today = Local::now().date_naive();
    let mut agenda = calendar::run(
        root,
        &json!({"op":"list","from":(today-Duration::days(1)).to_string(),
        "to":(today+Duration::days(32)).to_string()}),
    )?;
    agenda["op"] = json!("tick");
    reminders::run(root, &agenda, diagnostic)
}
