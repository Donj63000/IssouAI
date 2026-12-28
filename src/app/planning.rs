//! Les outils du planning ne passent ni par la mémoire générale ni par la recherche Web.
use super::*;
use crate::planning::{self, dialogue, voice};
use std::sync::Weak;
use tokio::sync::Notify;

static WAKE: Notify = Notify::const_new();
pub(super) fn ready() {
    WAKE.notify_one()
}

pub(super) fn start(app: Weak<State>) {
    tokio::spawn(async move {
        let mut last_warning = String::new();
        // J'attends le chargement du récepteur JS avant de consommer un clic de notification.
        let mut first = true;
        loop {
            if first {
                WAKE.notified().await;
                first = false;
            } else {
                tokio::select! {
                    _=tokio::time::sleep(Duration::from_secs(10))=>{},
                    _=WAKE.notified()=>{}
                }
            }
            let Some(state) = app.upgrade() else { break };
            let root = state.root.clone();
            if !root.join("planning-active").is_file() || crate::install::opening() {
                continue;
            }
            let diagnostic = state.diagnostic;
            let tick = tokio::task::spawn_blocking(move || planning::tick(&root, diagnostic)).await;
            let mut data = match tick {
                Ok(Ok(value)) => value,
                Ok(Err(e)) => json!({"warning":format!("Rappels indisponibles · {e}")}),
                Err(_) => json!({"warning":"Le contrôle des rappels a été interrompu."}),
            };
            let warning = data["warning"].as_str().unwrap_or("").to_owned();
            let notify = warning != last_warning
                || data["inboxChanged"] == true
                || data["alerts"].as_array().is_some_and(|v| !v.is_empty())
                || data["dismiss"].as_array().is_some_and(|v| !v.is_empty())
                || data["openId"].is_string();
            last_warning = warning;
            if notify {
                data["type"] = json!("planningTick");
                state.bridge.send(data);
            }
        }
    });
}

impl State {
    pub(super) fn planning(self: &Arc<Self>, mut req: Value) {
        let Some(key) = req["rpc"]
            .as_str()
            .filter(|v| v.len() <= 80)
            .map(str::to_owned)
        else {
            return;
        };
        let op = req["op"].as_str().unwrap_or("").to_owned();
        if op == "voiceStop" {
            voice::stop();
        }
        if op == "listen" || op == "speak" {
            req["voiceEpoch"] = json!(voice::epoch());
        }
        let state = self.clone();
        let reply = move |r: Result<Value>| match r {
            Ok(data) => state
                .bridge
                .send(json!({"type":"planning","rpc":key,"data":data})),
            Err(e) => state
                .bridge
                .send(json!({"type":"planning","rpc":key,"error":format!("{e:#}")})),
        };
        if op == "voiceStop" {
            reply(Ok(json!({})));
            return;
        }
        if op == "cancelAsk" {
            if let Some(task) = self
                .active
                .lock()
                .unwrap()
                .as_ref()
                .filter(|task| task.thread == "planning")
            {
                task.token.cancel()
            }
            reply(Ok(json!({})));
            return;
        }
        if op == "ask" {
            let id = platform::id();
            let token = match self.reserve(&id, "planning") {
                Ok(t) => t,
                Err(e) => {
                    reply(Err(e));
                    return;
                }
            };
            let state = self.clone();
            tokio::spawn(async move {
                // Même si le moteur interrompt la tâche, je rends la main au
                // fil de discussion et j'autorise la prochaine demande.
                let worker = state.clone();
                let result = tokio::spawn(async move {
                    worker.planning_ask(&req, &token).await
                }).await.unwrap_or_else(|_| Err(anyhow::anyhow!(
                    "Le traitement du planning s’est interrompu. Vérifie ton agenda avant de réessayer."
                )));
                state.release(&id);
                reply(result);
                WAKE.notify_one();
            });
            return;
        }
        let root = self.root.clone();
        let diagnostic = self.diagnostic;
        // Je sauvegarde les brouillons dans leur ordre d'arrivée, avant la fermeture éventuelle.
        if op == "draft" {
            reply(planning::command(&root, &req, diagnostic));
            return;
        }
        tokio::task::spawn_blocking(move || {
            reply(planning::command(&root, &req, diagnostic));
            if matches!(
                op.as_str(),
                "open" | "apply" | "undo" | "confirm" | "snooze" | "ack"
            ) {
                WAKE.notify_one();
            }
        });
    }
    async fn planning_ask(&self, req: &Value, token: &CancellationToken) -> Result<Value> {
        if let Some(result) = dialogue::immediate(&self.root, req, self.diagnostic)? {
            return Ok(result);
        }
        let model = self
            .prefs()?
            .model
            .context("Choisis un modèle local pour la conversation.")?;
        let path = self.model(model);
        ensure!(
            path.present(),
            "Modèle local indisponible. L’agenda reste accessible manuellement."
        );
        let tuning = self.db.profiles(self.calibration())?.tuning(model).clone();
        let mut engine = self.engine.lock().await;
        let bridge = self.bridge.clone();
        let server = engine
            .ready_for_tuning(
                &path,
                &tuning,
                4096,
                token,
                Arc::new(move |message| {
                    bridge.send(json!({"type":"planningStatus","message":message}));
                }),
            )
            .await?;
        self.bridge
            .send(json!({"type":"planningStatus","message":"Je vérifie ton agenda…"}));
        dialogue::ask(&self.root, req, server, token).await
    }
}

#[cfg(test)]
#[tokio::test]
async fn planning_par_le_pont_sans_modele_et_sans_modifier_le_chat() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let mut state = super::tests::etat_test(temp.path())?;
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    Arc::get_mut(&mut state).unwrap().bridge.emit = Arc::new(move |event| {
        let _ = tx.send(event);
    });
    let before = state.db.settings()?;
    let app = App(state.clone());
    app.receive(json!({"action":"planning","op":"open","rpc":"a"}))?;
    let opened = tokio::time::timeout(Duration::from_secs(8), rx.recv())
        .await?
        .context("Aucun retour du pont")?;
    assert_eq!(opened["data"]["first"], true);
    assert_eq!(opened["data"]["settings"]["windows"], false);
    app.receive(json!({"action":"planning","op":"ask","thread":opened["data"]["thread"],"rpc":"b","text":"Ajoute Sport demain de 14 h à 15 h"}))?;
    let answer = tokio::time::timeout(Duration::from_secs(8), rx.recv())
        .await?
        .context("Aucun retour du dialogue")?;
    assert!(
        answer["data"]["turns"][0]["answer"]
            .as_str()
            .is_some_and(|s| s.contains("Sport")),
        "{answer}"
    );
    assert!(state.active.lock().unwrap().is_none());
    let thread = &opened["data"]["thread"];
    app.receive(json!({"action":"planning","op":"ask","thread":thread,"rpc":"c","text":"J’ai quoi demain ?","token":"périmé"}))?;
    let error = tokio::time::timeout(Duration::from_secs(8), rx.recv())
        .await?
        .context("Erreur non transmise")?;
    assert_eq!(error["rpc"], "c");
    assert!(error["error"].is_string());
    assert!(state.active.lock().unwrap().is_none());
    app.receive(json!({"action":"planning","op":"ask","thread":thread,"rpc":"d","text":"demain à 11h j'ai tennis","token":answer["data"]["token"]}))?;
    let resumed = tokio::time::timeout(Duration::from_secs(8), rx.recv())
        .await?
        .context("Reprise impossible")?;
    assert_eq!(resumed["rpc"], "d");
    assert!(
        resumed["data"]["turns"][1]["answer"]
            .as_str()
            .is_some_and(|s| s.contains("combien de temps"))
    );
    assert!(state.active.lock().unwrap().is_none());
    let after = state.db.settings()?;
    assert_eq!((before.last, before.web), (after.last, after.web));
    Ok(())
}
