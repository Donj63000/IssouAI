//! Une autorisation n'est valable que pour une seule demande affichée. Elle meurt avec la mission.
use crate::{platform::id, reports::PdfPrinter};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

pub type Emit = Arc<dyn Fn(Value) + Send + Sync>;
struct Pending {
    key: String,
    tx: oneshot::Sender<Option<String>>,
}
#[derive(Clone)]
pub struct Bridge {
    pub emit: Emit,
    pub printer: PdfPrinter,
    pending: Arc<Mutex<Option<Pending>>>,
}
impl Bridge {
    pub fn new(emit: Emit, printer: PdfPrinter) -> Self {
        Self {
            emit,
            printer,
            pending: Default::default(),
        }
    }
    pub fn send(&self, event: Value) {
        (self.emit)(event)
    }
    #[cfg(test)]
    pub fn pending_test(&self) -> Option<String> {
        self.pending.lock().unwrap().as_ref().map(|p| p.key.clone())
    }
    pub fn resolve(&self, key: &str, value: Option<String>) -> Result<()> {
        let mut state = self.pending.lock().unwrap();
        ensure!(
            state.as_ref().is_some_and(|p| p.key == key),
            "Cette autorisation n’est plus valable."
        );
        let _ = state.take().unwrap().tx.send(value);
        Ok(())
    }
    pub async fn request(
        &self,
        task: &str,
        kind: &str,
        title: &str,
        detail: &str,
        payload: Value,
        cancel: &CancellationToken,
    ) -> Result<Option<String>> {
        ensure!(!cancel.is_cancelled(), "Action annulée.");
        let key = id();
        let (tx, rx) = oneshot::channel();
        {
            let mut pending = self.pending.lock().unwrap();
            ensure!(pending.is_none(), "Une autre autorisation est en attente.");
            *pending = Some(Pending {
                key: key.clone(),
                tx,
            });
        }
        let guard = Guard {
            bridge: self,
            key: &key,
        };
        self.send(json!({"type":"permission","key":key,"id":task,"kind":kind,"title":title,"detail":detail,"data":payload}));
        let answer = tokio::select! {
            biased;
            _=cancel.cancelled()=>bail!("Action annulée."),
            value=rx=>value.context("Autorisation expirée")?
        };
        drop(guard);
        ensure!(!cancel.is_cancelled(), "Action annulée.");
        Ok(answer)
    }
}
struct Guard<'a> {
    bridge: &'a Bridge,
    key: &'a str,
}
impl Drop for Guard<'_> {
    fn drop(&mut self) {
        let mut pending = self.bridge.pending.lock().unwrap();
        if pending.as_ref().is_some_and(|p| p.key == self.key) {
            pending.take();
        }
        drop(pending);
        self.bridge.send(json!({"type":"dismiss","key":self.key}));
    }
}
#[cfg(test)]
pub fn mock() -> Bridge {
    Bridge::new(
        Arc::new(|_| {}),
        Arc::new(|_, _, tx| {
            let _ = tx.send(Err(anyhow::anyhow!("Pas d’imprimante de test")));
        }),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn une_seule_autorisation() {
        let bridge = mock();
        let b = bridge.clone();
        let cancel = CancellationToken::new();
        let c = cancel.clone();
        let task = tokio::spawn(async move {
            b.request("test", "web", "titre", "texte", Value::Null, &c)
                .await
        });
        tokio::task::yield_now().await;
        let key = bridge.pending.lock().unwrap().as_ref().unwrap().key.clone();
        assert!(bridge.resolve("inconnu", Some("x".into())).is_err());
        cancel.cancel();
        assert!(task.await.unwrap().is_err());
        assert!(bridge.resolve(&key, Some("tardif".into())).is_err());
    }
}
