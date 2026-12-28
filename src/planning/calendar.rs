//! L'agenda a sa propre base. Les fils et les rappels peuvent la relire sans charger Qwen.
mod data;
mod journal;
mod schedule;
#[cfg(test)]
mod tests;
mod timeline;

use anyhow::{Context, Result, bail, ensure};
use chrono::{
    Datelike, Duration, Local, NaiveDate as Date, NaiveDateTime as Moment, NaiveTime, TimeZone,
};
use data::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub fn run(root: &Path, req: &Value) -> Result<Value> {
    execute(root, req, Local::now().naive_local())
}

fn execute(root: &Path, req: &Value, now: Moment) -> Result<Value> {
    let op = field(req, "op")?;
    let mut db = journal::open(root)?;
    let write = matches!(op, "apply" | "undo" | "preview");
    let tx = db.transaction_with_behavior(if write {
        rusqlite::TransactionBehavior::Immediate
    } else {
        rusqlite::TransactionBehavior::Deferred
    })?;
    let rev = journal::revision(&tx)?;
    let result = match op {
        "history" => journal::history(&tx, rev, req)?,
        "list" | "free" => schedule::list(&journal::read(&tx)?, rev, req, now)?,
        "preview" | "apply" | "undo" => journal::change(&tx, rev, req, now)?,
        _ => bail!("Commande d’agenda inconnue."),
    };
    tx.commit()?;
    Ok(result)
}

fn field<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    v[key]
        .as_str()
        .with_context(|| format!("Champ {key} absent ou incorrect."))
}

fn change_id(request: &str, index: usize) -> String {
    use sha2::{Digest, Sha256};
    // Un aperçu et sa validation désignent les mêmes créations.
    let hash = Sha256::digest(format!("planning/{request}/{index}"));
    format!("{hash:x}")[..24].to_owned()
}

#[derive(Default)]
struct Effects {
    remaining: Vec<Value>,
    splits: Vec<(String, String)>,
    planned: bool,
}

fn commands(state: &mut Agenda, req: &Value, request: &str, now: Moment) -> Result<Effects> {
    let edits = req["changes"]
        .as_array()
        .context("Modifications absentes.")?;
    ensure!(
        (1..=1000).contains(&edits.len()),
        "Choisis de 1 à 1 000 modifications."
    );
    let mut effects = Effects::default();
    let mut ids = 0;
    let mut new_id = || {
        ids += 1;
        change_id(request, ids)
    };
    for edit in edits {
        match field(edit, "action")? {
            "save" | "delete" => timeline::edit(state, edit, &mut || {
                let created = new_id();
                if edit["scope"] == "following"
                    && let Some(origin) = edit["event"]["id"].as_str().filter(|s| !s.is_empty())
                {
                    effects.splits.push((origin.to_owned(), created.clone()));
                }
                created
            })?,
            "task" => {
                let mut task: Task =
                    serde_json::from_value(edit["task"].clone()).context("Tâche invalide.")?;
                if task.id.is_empty() {
                    task.id = new_id();
                    ensure!(
                        !state.tasks.contains_key(&task.id),
                        "Création déjà enregistrée."
                    );
                } else {
                    ensure!(state.tasks.contains_key(&task.id), "Tâche introuvable.");
                }
                if edit["task"].get("reminders").is_none() {
                    task.reminders = state.tasks.get(&task.id).map_or_else(
                        || state.settings.default_reminders.clone(),
                        |t| t.reminders.clone(),
                    );
                }
                task.check()?;
                state.tasks.insert(task.id.clone(), task);
            }
            "deleteTask" => {
                let id = field(edit, "id")?;
                ensure!(state.tasks.remove(id).is_some(), "Tâche introuvable.");
                state.events.retain(|_, s| s.base.task_id != id);
            }
            "settings" => {
                let mut old = serde_json::to_value(&state.settings)?;
                let changes = edit["settings"]
                    .as_object()
                    .context("Réglages invalides.")?;
                for (k, v) in changes {
                    old[k] = v.clone();
                }
                state.settings = serde_json::from_value(old).context("Réglages invalides.")?;
                state.settings.check()?;
            }
            "plan" => {
                // Ajouter une tâche sans réussir à lui trouver une place
                // ne constitue pas une réorganisation à annuler.
                let before = state.events.clone();
                effects.remaining = schedule::plan(state, edit, now, &mut new_id)?;
                effects.planned |= before != state.events;
            }
            _ => bail!("Action de planning inconnue."),
        }
    }
    Ok(effects)
}
