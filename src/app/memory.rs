use super::*;
use crate::knowledge;
use std::time::Instant;

pub(super) struct Transfer {
    next: u64,
    text: String,
    last: Instant,
}
#[derive(Default)]
pub(super) struct Indexing {
    job: Option<CancellationToken>,
    paused: bool,
    repeat: bool,
    maintenance: bool,
    writers: usize,
}

struct Writer(Arc<State>);
impl Drop for Writer {
    fn drop(&mut self) {
        self.0.indexing.lock().unwrap().writers -= 1;
    }
}

impl State {
    pub(super) fn interrupt_index(&self, paused: bool) {
        let mut state = self.indexing.lock().unwrap();
        if paused {
            state.paused = true;
            state.repeat = false;
        }
        if let Some(job) = &state.job {
            job.cancel();
        }
    }
    // Au plus un travail et une demande de rattrapage par profil. Une série
    // d’enregistrements rapprochés ne remplit pas la file de tâches bloquantes.
    fn schedule_index(self: &Arc<Self>, manual: bool) {
        let token = {
            let mut s = self.indexing.lock().unwrap();
            if manual {
                s.paused = false;
            }
            if s.paused || s.maintenance {
                return;
            }
            if s.job.is_some() {
                s.repeat = true;
                return;
            }
            let token = CancellationToken::new();
            s.job = Some(token.clone());
            token
        };
        let weak = Arc::downgrade(self);
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(300)).await;
            let Some(state) = weak.upgrade() else { return };
            tokio::task::spawn_blocking(move || {
                let mut last = None;
                if !token.is_cancelled() {
                    // En cas d'échec le prochain accès refera le contrôle en
                    // premier plan et signalera l'indisponibilité à la demande.
                    let _=state.library.warm(&token,|current,total|{
                        if total>64{
                            last=Some((current,total));
                            state.bridge.send(json!({"type":"memoryProgress","current":current,"total":total,"done":false}));
                        }
                    });
                }
                let (repeat, paused) = {
                    let mut s = state.indexing.lock().unwrap();
                    s.job = None;
                    (std::mem::take(&mut s.repeat), s.paused)
                };
                if let Some((current, total)) = last {
                    state.bridge.send(json!({"type":"memoryProgress","current":current,"total":total,"done":true,"paused":paused}));
                }
                if repeat {
                    state.schedule_index(false)
                }
            });
        });
    }
    pub(super) fn memory(self: &Arc<Self>, v: Value) -> Result<()> {
        let request = field(&v, "request")?.to_owned();
        ensure!(
            !request.is_empty() && request.len() <= 96,
            "Identifiant de transfert invalide."
        );
        let op = field(&v, "op")?.to_owned();
        if op == "stopIndex" || op == "startIndex" {
            if op == "stopIndex" {
                self.interrupt_index(true)
            } else {
                self.schedule_index(true)
            }
            self.bridge
                .send(json!({"type":"memory","op":op,"request":request}));
            return Ok(());
        }
        let mutation = matches!(
            op.as_str(),
            "rules"
                | "grant"
                | "save"
                | "copy"
                | "move"
                | "restore"
                | "remove"
                | "purge"
                | "approve"
        );
        let writer = if mutation {
            let mut s = self.indexing.lock().unwrap();
            if s.maintenance {
                self.bridge.send(json!({"type":"memory","request":request,"op":op,"error":"Reconstruction de l’index en cours."}));
                return Ok(());
            }
            s.writers += 1;
            Some(Writer(self.clone()))
        } else {
            None
        };
        if mutation {
            self.interrupt_index(false)
        }
        let state = self.clone();
        tokio::task::spawn_blocking(move || {
            let _writer = writer;
            let mut event = state
                .memory_action(v, &op, &request)
                .unwrap_or_else(|e| json!({"error":shorten(&e.to_string(),420)}));
            event["type"] = json!("memory");
            event["request"] = json!(request);
            event["op"] = json!(op);
            let warm = event.get("error").is_none()
                && (mutation || matches!(op.as_str(), "scope" | "list"));
            state.bridge.send(event);
            if warm {
                state.schedule_index(false)
            }
        });
        Ok(())
    }

    pub(super) async fn gm_index(
        self: &Arc<Self>,
        rebuild: bool,
        token: &CancellationToken,
    ) -> Result<Value> {
        if rebuild {
            ensure!(
                desktop::ask_native(
                    "Reconstruire l’index local ?",
                    "Reconstruire l’index de toutes les fiches de ce profil Windows ? Les fichiers, droits, versions et éléments de la corbeille restent en place."
                ),
                "Reconstruction annulée."
            );
            let mut s = self.indexing.lock().unwrap();
            ensure!(
                !s.maintenance && s.writers == 0 && !token.is_cancelled(),
                "Écriture en cours ou opération annulée. Réessaie."
            );
            s.maintenance = true;
            if let Some(job) = &s.job {
                job.cancel();
            }
        }
        let result = async {
            if rebuild {
                tokio::time::timeout(Duration::from_secs(30), async {
                    while self.indexing.lock().unwrap().job.is_some() && !token.is_cancelled() {
                        tokio::time::sleep(Duration::from_millis(50)).await;
                    }
                })
                .await
                .context("L’index est encore utilisé.")?;
            }
            ensure!(!token.is_cancelled(), "Opération annulée.");
            let lib = self.library.clone();
            let cancel = token.clone();
            tokio::task::spawn_blocking(move || crate::gm_inspect::index(&lib, &cancel, rebuild))
                .await?
        }
        .await;
        if rebuild {
            self.indexing.lock().unwrap().maintenance = false;
        }
        result
    }

    fn memory_action(&self, mut v: Value, op: &str, key: &str) -> Result<Value> {
        if op == "approve" || op == "ignore" {
            return Ok(json!({"turn":pack(&knowledge::apply_proposal(&self.library,&v)?)}));
        }
        if matches!(op, "chunk" | "cancel" | "save") {
            let mut buffers = self.transfers.lock().unwrap();
            buffers.retain(|_, t| t.last.elapsed() < Duration::from_secs(120));
            if op == "cancel" {
                buffers.remove(key);
                return Ok(json!({}));
            }
            if op == "chunk" {
                let index = v["index"].as_u64().context("Index de transfert absent.")?;
                let part = field(&v, "text")?;
                ensure!(
                    buffers.len() < 4 || buffers.contains_key(key),
                    "Trop de transferts simultanés."
                );
                let buf = buffers.entry(key.to_owned()).or_insert_with(|| Transfer {
                    next: 0,
                    text: String::new(),
                    last: Instant::now(),
                });
                ensure!(
                    index == buf.next
                        && index < 128
                        && !part.is_empty()
                        && buf.text.len() + part.len() <= knowledge::MAX_BYTES,
                    "Séquence incomplète ou fichier trop volumineux."
                );
                buf.text.push_str(part);
                buf.next += 1;
                buf.last = Instant::now();
                return Ok(json!({"index":index}));
            }
            if v.get("total").is_some() {
                let buf = buffers.remove(key).context("Transfert expiré.")?;
                ensure!(
                    v["total"].as_u64() == Some(buf.next) && v.get("text").is_none(),
                    "Transfert incomplet."
                );
                v["text"] = Value::String(buf.text);
            }
        }
        knowledge::command(&self.library, &v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pont_tranches_unicode_rejeu_et_annulation() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let state = super::super::tests::etat_test(dir.path())?;
        let call = |args: Value| {
            let op = args["op"].as_str().unwrap().to_string();
            state.memory_action(args, &op, "essai")
        };
        let piece = "É".repeat(50000);
        for i in 0..20 {
            let part = json!({"op":"chunk","index":i,"text":piece});
            call(part.clone())?;
            assert!(call(part).is_err());
        }
        let save = json!({"op":"save","path":"Import.md","origin":"import","total":20});
        assert!(call(json!({"op":"chunk","index":20,"text":"x"})).is_err());
        let res = call(save.clone())?;
        assert!(call(save).is_err());
        let file = call(json!({"op":"read","id":res["id"],"rev":res["rev"]}))?;
        assert_eq!(file["text"].as_str().unwrap().len(), 2_000_000);
        call(json!({"op":"chunk","index":0,"text":"brouillon"}))?;
        call(json!({"op":"cancel"}))?;
        assert!(call(json!({"op":"save","path":"brouillon.md","total":1})).is_err());
        assert!(call(json!({"op":"save","path":"usurpation.md","text":"test","origin":"assistant","approved":true})).is_err());
        Ok(())
    }
}
