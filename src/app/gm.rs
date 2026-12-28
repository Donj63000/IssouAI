//! Un seul registre pour la palette, le panneau et les raccourcis du chat.
//! Les opérations longues gardent le créneau de mission jusqu’à la fin effective.
use super::*;
use crate::{
    gm::{Share, Snapshot},
    gm_engine, gm_inspect,
    runtime::Status,
};
use std::{
    collections::VecDeque,
    sync::atomic::{AtomicU64, Ordering},
    time::Instant,
};
mod diagnostic;
mod maintenance;
#[cfg(test)]
mod tests;

#[derive(Default)]
pub(super) struct Session {
    recent: Mutex<VecDeque<String>>,
    preview: Mutex<Option<(String, String)>>,
    epoch: AtomicU64,
}

#[derive(Clone, Copy, serde::Serialize)]
struct Command {
    op: &'static str,
    label: &'static str,
    keywords: &'static str,
    section: &'static str,
    sensitive: bool,
    exclusive: bool,
}
fn catalog() -> Vec<Command> {
    let mut list = Vec::new();
    let mut add = |op, label, keywords, section, sensitive, exclusive| {
        list.push(Command {
            op,
            label,
            keywords,
            section,
            sensitive,
            exclusive,
        })
    };
    add(
        "state",
        "Voir l’état de l’application",
        "tableau de bord résumé",
        "overview",
        false,
        false,
    );
    add(
        "metrics",
        "Voir les mesures",
        "lenteur vitesse carte mémoire processeur VRAM GPU RAM",
        "overview",
        false,
        false,
    );
    add(
        "cards",
        "Détecter les cartes disponibles",
        "GPU Vulkan matériel",
        "model",
        false,
        true,
    );
    add(
        "preload",
        "Préchauffer le modèle",
        "charger démarrer contexte jetons",
        "model",
        false,
        true,
    );
    add(
        "restart",
        "Redémarrer le moteur",
        "relancer serveur",
        "model",
        false,
        true,
    );
    add(
        "unload",
        "Libérer la mémoire du modèle",
        "arrêter décharger VRAM",
        "model",
        false,
        true,
    );
    add(
        "verify",
        "Vérifier le modèle",
        "intégrité poids fichier 27B 9B 4B",
        "maintenance",
        false,
        true,
    );
    add(
        "repairModel",
        "Réparer le modèle",
        "télécharger installation poids",
        "maintenance",
        true,
        true,
    );
    add(
        "qualify",
        "Vérifier mon modèle en conditions réelles",
        "27B 9B 4B qualification test complet",
        "profiles",
        false,
        true,
    );
    add(
        "optimize",
        "Optimiser mon IA",
        "lenteur vitesse optimiser débit",
        "profiles",
        false,
        true,
    );
    add(
        "try",
        "Tester ces réglages",
        "essai temporaire jetons contexte",
        "model",
        false,
        true,
    );
    add(
        "compare",
        "Comparer deux configurations",
        "mesurer profil performance",
        "profiles",
        false,
        true,
    );
    add(
        "create",
        "Créer un profil",
        "capturer sauvegarder paramètres",
        "profiles",
        false,
        true,
    );
    add(
        "duplicate",
        "Dupliquer le profil",
        "copier",
        "profiles",
        false,
        true,
    );
    add(
        "rename",
        "Renommer le profil",
        "nom",
        "profiles",
        false,
        true,
    );
    add(
        "delete",
        "Retirer le profil",
        "supprimer",
        "profiles",
        true,
        true,
    );
    add(
        "save",
        "Conserver les réglages",
        "appliquer enregistrer jetons contexte",
        "model",
        false,
        true,
    );
    add(
        "restore",
        "Restaurer une version",
        "historique retour arrière personnel",
        "profiles",
        false,
        true,
    );
    add(
        "import",
        "Importer un profil",
        "ouvrir JSON",
        "profiles",
        false,
        true,
    );
    add(
        "export",
        "Exporter un profil",
        "partager JSON",
        "profiles",
        false,
        true,
    );
    add(
        "inspect",
        "Examiner cette réponse",
        "arrêt erreur diagnostic sources version étapes",
        "inspect",
        false,
        false,
    );
    add(
        "tools",
        "Examiner les outils du message",
        "agents export rapport fichiers PDF Working Dev",
        "work",
        false,
        false,
    );
    add(
        "memory",
        "Tester une question en mémoire",
        "fiche absente classement simulation",
        "memory",
        false,
        true,
    );
    add(
        "index",
        "Vérifier l’index",
        "mémoire état consultation",
        "memory",
        false,
        true,
    );
    add(
        "reindex",
        "Reconstruire l’index",
        "mémoire réparer fiches",
        "memory",
        true,
        true,
    );
    add(
        "webTest",
        "Tester Internet",
        "Web Exa quota recherche sources",
        "web",
        false,
        true,
    );
    add(
        "connectors",
        "Vérifier les connexions 3D",
        "Blender Unreal sélection scène",
        "dev",
        false,
        true,
    );
    add(
        "python",
        "Vérifier Python",
        "Dev interpréteur",
        "dev",
        false,
        true,
    );
    add(
        "repairPython",
        "Réparer Python",
        "Dev interpréteur paquet",
        "maintenance",
        true,
        true,
    );
    add(
        "installation",
        "Vérifier l’installation",
        "intégrité programme moteur",
        "maintenance",
        false,
        true,
    );
    add(
        "logs",
        "Voir les incidents",
        "journaux traces erreurs",
        "maintenance",
        false,
        false,
    );
    add(
        "clearLogs",
        "Effacer le journal GM",
        "nettoyer traces",
        "maintenance",
        true,
        true,
    );
    add(
        "support",
        "Prévisualiser le rapport",
        "assistance diagnostic",
        "maintenance",
        false,
        false,
    );
    add(
        "exportSupport",
        "Exporter le rapport",
        "assistance diagnostic local",
        "maintenance",
        false,
        true,
    );
    add(
        "recover",
        "Revenir aux derniers réglages valides",
        "secours restaurer récupérer",
        "maintenance",
        true,
        true,
    );
    add(
        "cancel",
        "Annuler une opération GM",
        "arrêter essai",
        "overview",
        false,
        false,
    );
    list
}
struct Reply {
    bridge: Bridge,
    request: String,
    op: String,
    sequence: AtomicU64,
}
impl Reply {
    fn send(&self, status: &str, data: Value, error: &str) {
        self.bridge.send(json!({"type":"gm","request":self.request,"op":self.op,
            "sequence":self.sequence.fetch_add(1,Ordering::Relaxed)+1,"status":status,"data":data,"error":error}));
    }
    fn finish(&self, result: Result<Value>) {
        match result {
            Ok(data) => self.send("ok", data, ""),
            Err(e) => self.send("error", Value::Null, &shorten(&format!("{e:#}"), 640)),
        }
    }
    fn progress(self: &Arc<Self>) -> Status {
        let r = self.clone();
        Arc::new(move |message| r.send("progress", json!({"message":message}), ""))
    }
}
fn check_token(token: &CancellationToken) -> Result<()> {
    ensure!(!token.is_cancelled(), "Opération GM annulée.");
    Ok(())
}
fn message(text: impl Into<String>) -> Value {
    json!({"message":text.into()})
}
fn revision(v: &Value) -> Result<u64> {
    v["revision"]
        .as_u64()
        .context("Révision de départ requise.")
}
fn request_id(id: &str) -> bool {
    (1..=96).contains(&id.len())
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-.".contains(&c))
}

impl State {
    pub(super) fn save_gm_settings(&self, p: &Settings, ack: bool) -> Result<()> {
        let old = match self.db.settings() {
            Ok(s) => s.gm,
            Err(e) if ack => {
                self.bridge.send(json!({"type":"gmEnabled","enabled":false,"error":format!("Lecture impossible. {e}")}));
                return Ok(());
            }
            Err(e) => return Err(e),
        };
        let result = self.db.save_settings(p);
        if p.gm == old && !ack {
            return result;
        }
        if let Err(e) = result {
            self.bridge.send(json!({"type":"gmEnabled","enabled":old,"error":format!("Écriture impossible. {e}")}));
            return Ok(());
        }
        self.gm.epoch.fetch_add(1, Ordering::AcqRel);
        if !p.gm {
            gm_engine::stop_monitoring();
            self.gm.preview.lock().unwrap().take();
            if let Some(task) = self
                .active
                .lock()
                .unwrap()
                .as_ref()
                .filter(|t| t.id.starts_with("gm:"))
            {
                task.token.cancel()
            }
        }
        self.bridge.send(json!({"type":"gmEnabled","enabled":p.gm}));
        Ok(())
    }
    pub(super) fn gm_receive(self: &Arc<Self>, v: Value) {
        let reply = Arc::new(Reply {
            bridge: self.bridge.clone(),
            request: v["request"].as_str().unwrap_or("").into(),
            op: v["op"].as_str().unwrap_or("").into(),
            sequence: AtomicU64::new(0),
        });
        if let Err(e) = self.gm_start(v, reply.clone()) {
            reply.finish(Err(e))
        }
    }
    fn gm_start(self: &Arc<Self>, v: Value, reply: Arc<Reply>) -> Result<()> {
        ensure!(
            request_id(&reply.request),
            "Identifiant de commande GM invalide."
        );
        ensure!(self.db.settings()?.gm, "Le mode Debug / GM est désactivé.");
        let command = catalog()
            .into_iter()
            .find(|c| c.op == reply.op)
            .context("Commande GM inconnue.")?;
        {
            let mut ids = self.gm.recent.lock().unwrap();
            if ids.contains(&reply.request) {
                return Ok(());
            }
            if ids.len() >= 512 {
                ids.pop_front();
            }
            ids.push_back(reply.request.clone());
        }
        if command.op == "cancel" {
            let target = field(&v, "target")?;
            ensure!(request_id(target), "Cible invalide.");
            let guard = self.active.lock().unwrap();
            let task = guard
                .as_ref()
                .filter(|t| t.id == format!("gm:{target}"))
                .context("Cette opération GM est déjà terminée.")?;
            task.token.cancel();
            drop(guard);
            reply.finish(Ok(message(
                "Arrêt demandé. Attente du retour à l’état stable.",
            )));
            return Ok(());
        }
        let key = format!("gm:{}", reply.request);
        let token = if command.exclusive {
            ensure!(
                !crate::install::opening(),
                "L’installation se termine. Réessaie après l’ouverture."
            );
            self.reserve(&key, "")?
        } else {
            CancellationToken::new()
        };
        let state = self.clone();
        let epoch = self.gm.epoch.load(Ordering::Acquire);
        tokio::spawn(async move {
            let started = Instant::now();
            let result = state.gm_run(command, &v, &token, reply.progress()).await;
            if command.exclusive {
                state.release(&key);
            }
            if !matches!(
                command.op,
                "metrics" | "state" | "logs" | "support" | "clearLogs" | "inspect" | "tools"
            ) {
                let status = if token.is_cancelled() {
                    "cancelled"
                } else if result
                    .as_ref()
                    .is_ok_and(|data| command.op != "qualify" || data["valid"] == true)
                {
                    "ok"
                } else {
                    "error"
                };
                let _ = state.record_event(command, status, started.elapsed());
            }
            if epoch == state.gm.epoch.load(Ordering::Acquire) || command.exclusive {
                reply.finish(result);
            }
        });
        Ok(())
    }

    fn gm_view(&self, s: &Snapshot, m: Model) -> Value {
        let mut v = s.view(m);
        v["models"] = json!(self.models());
        v["reserveAutoMib"] = json!(crate::preferences::Tuning::default().reserve(m));
        v["commands"] = json!(catalog());
        v["busy"] = json!(
            self.active
                .lock()
                .unwrap()
                .as_ref()
                .is_some_and(|t| !t.id.starts_with("gm:"))
        );
        v
    }
    fn gm_send_profiles(&self, s: &Snapshot) {
        self.bridge
            .send(json!({"type":"gmProfiles","profiles":s.profiles,"revision":s.revision()}))
    }

    async fn gm_run(
        self: &Arc<Self>,
        c: Command,
        v: &Value,
        cancel: &CancellationToken,
        status: Status,
    ) -> Result<Value> {
        check_token(cancel)?;
        let prefs = self.db.settings()?;
        ensure!(prefs.gm, "Mode GM désactivé.");
        let model = if v.get("model").is_some() {
            serde_json::from_value(v["model"].clone())?
        } else {
            prefs.model.unwrap_or(self.default.model)
        };
        let op = c.op;
        match op {
            "metrics" => return Ok(tokio::task::spawn_blocking(gm_engine::sample).await?),
            "inspect" | "tools" => {
                let t = self.db.turn(field(v, "turn")?)?;
                ensure!(
                    field(v, "thread")? == t.thread,
                    "Le message n’appartient pas à ce fil."
                );
                if op == "inspect" {
                    if t.memory.is_empty() {
                        return Ok(gm_inspect::inspect(&t));
                    }
                    let lib = self.library.clone();
                    return Ok(tokio::task::spawn_blocking(move || {
                        gm_inspect::checked_inspect(&t, &lib)
                    })
                    .await?);
                }
                let root = self.root.clone();
                let db = self.db.clone();
                let token = cancel.clone();
                return Ok(tokio::task::spawn_blocking(move || {
                    gm_inspect::checked_tools(&root, &db, &t, &token)
                })
                .await?);
            }
            "logs" | "support" | "clearLogs" | "exportSupport" | "recover" | "installation"
            | "python" | "repairPython" | "verify" | "repairModel" => {
                return self.gm_maintenance(op, model, v, cancel, status).await;
            }
            "cards" => return gm_engine::cards(&self.model(model)).await,
            "index" | "reindex" => return self.gm_index(op == "reindex", cancel).await,
            "connectors" => return gm_inspect::connectors(&self.root, cancel).await,
            "unload" => {
                self.engine
                    .try_lock()
                    .context("Moteur occupé.")?
                    .unload_checked()?;
                self.bridge.send(json!({"type":"unloaded","manual":true}));
                return Ok(message("Moteur libéré."));
            }
            _ => {}
        }
        let snapshot = self.db.gm_snapshot()?;
        match op {
            "state" => Ok(self.gm_view(&snapshot, model)),
            "create" | "duplicate" | "delete" | "rename" | "save" | "restore" | "export"
            | "import" => self.gm_profile(op, model, v, snapshot, cancel).await,
            "memory" => {
                let (thread, text) = (field(v, "thread")?, field(v, "text")?);
                ensure!(
                    !text.trim().is_empty() && text.len() <= 4096,
                    "Question vide ou trop longue."
                );
                let mut t = Turn::new(thread.to_string(), text.into(), prefs.mode, model);
                t.thread = thread.into();
                t.checkpoint.project = self.db.project(thread)?;
                t.checkpoint.gm_limits = snapshot.limits(model);
                let lib = self.library.clone();
                let token = cancel.clone();
                tokio::task::spawn_blocking(move || gm_inspect::memory(&lib, &t, &token)).await?
            }
            "webTest" => {
                ensure!(prefs.web, "La recherche Internet est désactivée.");
                gm_inspect::web_test(field(v, "text")?, &snapshot.limits(model), cancel).await
            }
            "preload" | "restart" | "try" | "compare" | "optimize" | "qualify" => {
                let trial = !matches!(op, "preload" | "restart");
                if trial {
                    ensure!(
                        revision(v)? == snapshot.revision(),
                        "Le profil de départ a changé."
                    );
                }
                let path = self.model(model);
                ensure!(
                    path.present(),
                    "{} indisponible. Vérifie le modèle avant cet essai.",
                    model.title()
                );
                let base = snapshot.profiles.tuning(model);
                let variant = if matches!(op, "try" | "compare") {
                    let value: crate::preferences::Tuning =
                        serde_json::from_value(v["tuning"].clone())?;
                    value.validate()?;
                    value
                } else {
                    base.clone()
                };
                let mut engine = self.engine.try_lock().context("Moteur occupé.")?;
                if op == "qualify" {
                    return self
                        .qualify_model(&mut engine, &path, &snapshot, cancel, status)
                        .await;
                }
                let prior = engine.active();
                if op == "restart" {
                    engine.unload_checked()?;
                }
                let result = match op {
                    "compare" => {
                        gm_engine::compare(
                            &mut engine,
                            &path,
                            base,
                            &variant,
                            cancel,
                            status.clone(),
                        )
                        .await
                    }
                    "optimize" => {
                        gm_engine::optimize(&mut engine, &path, base, cancel, status.clone()).await
                    }
                    _ => {
                        gm_engine::preheat(&mut engine, &path, &variant, cancel, status.clone())
                            .await
                    }
                };
                if trial || result.is_err() || cancel.is_cancelled() {
                    status("Retour au moteur de départ…".into());
                    // L’arrêt du flux ne suffit pas à confirmer la fin du calcul.
                    if cancel.is_cancelled() {
                        engine.unload_checked()?;
                    }
                    if let Some((mp, tuning, demand)) = prior {
                        engine.restore(&mp,&tuning,demand,&CancellationToken::new(),status).await
                            .context("Les réglages enregistrés sont intacts. Le moteur précédent n’a pas pu être rechargé")?;
                    } else {
                        engine.unload_checked()?;
                    }
                    check_token(cancel)?;
                }
                result
            }
            _ => bail!("Commande inconnue."),
        }
    }
}
