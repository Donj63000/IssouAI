//! Le fil référence un projet. Seul le sélecteur Windows peut ajouter une racine.
mod import;
mod search;
use super::*;
use crate::{
    studio,
    workspace::{Change, Project},
};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::SyncSender,
};

#[derive(Default)]
pub(super) struct Workbench {
    full: Mutex<String>,
    dirty: AtomicBool,
    terminal: Mutex<Option<(String, SyncSender<String>, CancellationToken)>>,
}
impl Workbench {
    #[cfg(test)]
    pub(super) fn trial_full(&self, id: &str) {
        *self.full.lock().unwrap() = id.to_owned();
    }
    pub fn is_full(&self, id: &str) -> bool {
        !id.is_empty() && *self.full.lock().unwrap() == id
    }
    pub fn expire(&self, id: &str) {
        let mut grant = self.full.lock().unwrap();
        if grant.as_str() == id {
            grant.clear();
        }
    }
    pub fn close(&self) -> bool {
        !self.dirty.load(Ordering::Acquire) || rfd::MessageDialog::new()
        .set_title("Issou.AI · Modifications en attente")
        .set_description("Des fichiers du projet ont des modifications non enregistrées. Quitter et perdre ces modifications ?")
        .set_buttons(rfd::MessageButtons::YesNo).show()==rfd::MessageDialogResult::Yes
    }
}
fn event(v: &Value) -> Value {
    json!({"type":"workspace","op":v["op"],"thread":v["thread"].as_str().unwrap_or(""),"project":v["project"].as_str().unwrap_or("")})
}
impl State {
    pub(super) fn check_selection(&self, thread: &str, id: &str) -> Result<Project> {
        ensure!(
            !id.is_empty() && self.db.project(thread)? == id,
            "Ce projet n’est plus associé au fil."
        );
        Project::load(&self.root, id)
    }
    fn describe(&self, p: &Project, out: &mut Value) {
        out["project"] = json!(p.id);
        out["name"] = json!(p.name);
        out["level"] = json!(if self.workbench.is_full(&p.id) {
            "full"
        } else {
            &p.level
        });
        out["base_level"] = json!(p.level);
        out["grants"] = json!(
            p.grants
                .iter()
                .map(|g| json!({"id":g.id,"name":g.name}))
                .collect::<Vec<_>>()
        );
    }
    pub(super) fn project_action(self: &Arc<Self>, v: &Value) {
        let mut out = event(v);
        match self.project_op(v, &mut out) {
            Ok(false) => return,
            Ok(true) => out["success"] = json!(true),
            Err(e) => {
                out["error"] = json!(format!("{e:#}"));
                out["success"] = json!(false);
                out["done"] = json!(true);
            }
        }
        self.bridge.send(out);
    }
    pub(super) fn project_op(self: &Arc<Self>, v: &Value, out: &mut Value) -> Result<bool> {
        let op = field(v, "op")?;
        if op == "dirty" {
            self.workbench
                .dirty
                .store(v["dirty"] == true, Ordering::Release);
            return Ok(false);
        }
        let thread = v["thread"].as_str().unwrap_or("");
        let selected = self.db.project(thread)?;
        let id = v["project"].as_str().unwrap_or("");
        if matches!(op, "search" | "cancelSearch") {
            let ticket = v["ticket"]
                .as_u64()
                .context("Identifiant de recherche absent.")?;
            out["ticket"] = json!(ticket);
            ensure!(
                !id.is_empty() && id == selected,
                "Projet de recherche différent."
            );
            let key = format!("recherche:{id}:{ticket}");
            if op == "cancelSearch" {
                self.cancel(Some(&key));
            } else {
                self.idle()?;
                search::start(
                    self,
                    self.check_selection(thread, id)?,
                    field(v, "query")?,
                    key,
                    out.clone(),
                )?;
            }
            return Ok(false);
        }
        let path = v["path"].as_str().unwrap_or("");
        out["path"] = json!(path);
        if matches!(op, "stop" | "input") {
            let guard = self.workbench.terminal.lock().unwrap();
            let (pid, tx, token) = guard.as_ref().context("Le terminal est fermé.")?;
            ensure!(id == pid && !id.is_empty(), "Autre projet actif.");
            if op == "stop" {
                token.cancel()
            } else {
                let line = field(v, "content")?;
                ensure!(line.len() < 8192, "Entrée trop longue.");
                tx.try_send(line.to_string())
                    .context("Le terminal ne lit plus les entrées.")?;
            }
            return Ok(false);
        }
        if !matches!(op, "current" | "list" | "read" | "tabs") {
            self.idle()?;
        }
        if op == "close" {
            ensure!(id == selected, "Projet différent.");
            self.workbench.expire(id);
            self.db.bind_project(thread, "")?;
            out["project"] = json!("");
            return Ok(true);
        }
        if op == "current" && selected.is_empty() {
            out["project"] = json!("");
            return Ok(true);
        }
        let mut p = match op {
            "import" => {
                ensure!(
                    selected.is_empty() && id.is_empty(),
                    "Détache d’abord le projet actif."
                );
                let source = import::source(self, thread, field(v, "turn")?)?;
                let Some(parent) = rfd::FileDialog::new()
                    .set_title(format!("Créer {} dans ce dossier", source.folder))
                    .pick_folder()
                else {
                    out["cancelled"] = json!(true);
                    return Ok(true);
                };
                source.publish(self, &parent)?
            }
            "sample" if self.diagnostic => {
                let dir = self
                    .root
                    .parent()
                    .context("Dossier d’essai absent.")?
                    .join(format!("projet-{}", platform::id()));
                std::fs::create_dir(&dir)?;
                std::fs::create_dir(dir.join("src"))?;
                std::fs::write(
                    dir.join("src/calcul.rs"),
                    "pub fn convertir(c: f64) -> f64 { c * 1.8 + 32.0 }\n",
                )?;
                std::fs::write(
                    dir.join("Cargo.toml"),
                    "[package]\nname=\"temperature\"\nversion=\"0.1.0\"\n",
                )?;
                let p = Project::open(&self.root, &dir)?;
                self.db.bind_project(thread, &p.id)?;
                p
            }
            "open" | "new" => {
                let dialog = rfd::FileDialog::new();
                let picked = if op == "new" {
                    dialog
                        .set_title("Nom du nouveau dossier de projet")
                        .set_file_name("Mon projet")
                        .save_file()
                } else {
                    dialog.set_title("Ouvrir un projet local").pick_folder()
                };
                let Some(dir) = picked else {
                    out["cancelled"] = json!(true);
                    return Ok(true);
                };
                if op == "new" {
                    ensure!(
                        dir.file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(policy::leaf),
                        "Nom de projet invalide."
                    );
                    std::fs::create_dir(&dir)
                        .context("Impossible de créer le dossier. Choisis un nouveau nom.")?;
                }
                let p = Project::open(&self.root, &dir)?;
                self.workbench.expire(&selected);
                self.db.bind_project(thread, &p.id)?;
                p
            }
            "current" => Project::load(&self.root, &selected)?,
            _ => self.check_selection(thread, id)?,
        };
        let details = match op {
            "sample" | "open" | "new" | "current" | "import" => {
                out["patch"] = json!(p.last_patch(&self.root)?);
                // Un ancien index d’onglets endommagé ne doit pas bloquer le projet.
                let (tabs, focus) = p.open_tabs().unwrap_or_default();
                out["tabs"] = json!(tabs);
                out["focus"] = json!(focus);
                p.list("", 0)?
            }
            "tabs" => {
                p.save_tabs(
                    serde_json::from_value(v["tabs"].clone())?,
                    field(v, "focus")?.to_owned(),
                )?;
                return Ok(false);
            }
            "list" => {
                let offset = v["offset"].as_u64().unwrap_or(0).min(1_000_000) as usize;
                out["offset"] = json!(offset);
                p.list(path, offset)?
            }
            "read" => p.read(path)?,
            "save" => {
                let change = Change {
                    path: path.to_owned(),
                    revision: field(v, "revision")?.to_owned(),
                    content: Some(field(v, "content")?.to_owned()),
                };
                out["patch"] = json!(p.apply(&self.root, vec![change])?);
                p.read(path)?
            }
            "grant" => {
                if let Some(dir) = rfd::FileDialog::new()
                    .set_title("Dossier supplémentaire autorisé en lecture et écriture")
                    .pick_folder()
                {
                    self.workbench.expire(id);
                    p.grant(&self.root, &dir)?;
                }
                json!({})
            }
            "revoke" => {
                self.workbench.expire(id);
                p.revoke(&self.root, field(v, "grant")?)?;
                json!({})
            }
            "access" => {
                let level = field(v, "level")?;
                if level == "full" {
                    ensure!(rfd::MessageDialog::new().set_title("Accès Complet temporaire")
                        .set_description(format!("Autoriser les outils Windows pour « {} » le temps de la prochaine mission ou commande ? Les commandes hors isolation seront présentées pour accord.",p.name))
                        .set_buttons(rfd::MessageButtons::YesNo).show()==rfd::MessageDialogResult::Yes,"Accès Complet refusé.");
                    *self.workbench.full.lock().unwrap() = p.id.clone();
                } else {
                    self.workbench.expire(id);
                    p.set_level(&self.root, level)?;
                }
                json!({})
            }
            "run" => {
                let replay = if let Some(turn) = v["turn"].as_str() {
                    let t = self.db.turn(turn)?;
                    ensure!(
                        t.thread == thread
                            && t.checkpoint.project == p.id
                            && t.extra["verified"] == true
                            && v.get("command").is_none(),
                        "Résultat de projet non vérifié ou commande ambiguë."
                    );
                    Some(t)
                } else {
                    None
                };
                let command = if replay.is_some() {
                    "Essai du projet".to_owned()
                } else {
                    field(v, "command")?.to_owned()
                };
                self.start_terminal(p, command, out.clone(), replay)?;
                return Ok(false);
            }
            _ => bail!("Opération du projet inconnue."),
        };
        self.describe(&p, out);
        if let (Some(a), Some(b)) = (out.as_object_mut(), details.as_object()) {
            a.extend(b.clone());
        }
        Ok(true)
    }
    fn start_terminal(
        self: &Arc<Self>,
        p: Project,
        command: String,
        mut evt: Value,
        replay: Option<Turn>,
    ) -> Result<()> {
        ensure!(
            !command.is_empty() && command.len() <= 8000,
            "Commande invalide."
        );
        let key = platform::id();
        let token = self.reserve(&key, field(&evt, "thread")?)?;
        let (tx, rx) = std::sync::mpsc::sync_channel(16);
        *self.workbench.terminal.lock().unwrap() = Some((p.id.clone(), tx, token.clone()));
        let state = self.clone();
        let full = self.workbench.is_full(&p.id);
        tokio::spawn(async move {
            let template = evt.clone();
            let emit = state.bridge.clone();
            let stream = Arc::new(move |text: String| {
                let mut msg = template.clone();
                msg["output"] = json!(text);
                msg["done"] = json!(false);
                emit.send(msg)
            });
            let res = studio::manual(
                &state.root,
                &p,
                full,
                &command,
                &state.bridge,
                &key,
                &token,
                rx,
                stream,
                replay.as_ref(),
            )
            .await;
            state.workbench.terminal.lock().unwrap().take();
            state.workbench.expire(&p.id);
            state.release(&key);
            evt["done"] = json!(true);
            state.describe(&p, &mut evt);
            match res {
                Ok(code) => {
                    evt["success"] = json!(code == 0);
                    evt["output"] = json!(format!("\nCode de sortie {code}\n"));
                }
                Err(e) => {
                    evt["success"] = json!(false);
                    evt["error"] = json!(format!("{e:#}"));
                }
            }
            state.bridge.send(evt);
        });
        Ok(())
    }
}
