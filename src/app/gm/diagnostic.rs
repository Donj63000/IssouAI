//! Je prépare le bilan seulement après la tentative de restauration. Le
//! rechargement interne à la sonde ne suffit pas pour conclure à son succès.
use super::*;

impl State {
    pub(super) async fn qualify_model(
        &self,
        engine: &mut Engine,
        path: &ModelPath,
        snapshot: &Snapshot,
        cancel: &CancellationToken,
        status: Status,
    ) -> Result<Value> {
        self.gm.preview.lock().unwrap().take();
        let prior = engine.active();
        let model = path.model;
        let base = snapshot.profiles.tuning(model);
        let mut diagnostic = gm_engine::Diagnostic::new(prior.is_some());
        let mut data = Value::Null;
        let measured: Result<()> = async {
            data = gm_engine::qualify(engine, path, base, cancel, status.clone()).await?;
            diagnostic
                .run(engine, path, base, cancel, status.clone())
                .await
        }
        .await;
        status("Vérification du retour au moteur de départ…".into());
        let restored: Result<&'static str> = async {
            if cancel.is_cancelled() || measured.is_err() {
                engine.unload_checked()?;
            }
            if let Some((mp, tuning, demand)) = prior {
                let server = engine
                    .restore(&mp, &tuning, demand, &CancellationToken::new(), status)
                    .await?;
                Ok(
                    if server.context_confirmed
                        && server.context_notice.is_none()
                        && server.context == demand
                    {
                        "restaure"
                    } else {
                        "repli"
                    },
                )
            } else {
                engine.unload_checked()?;
                Ok("decharge")
            }
        }
        .await;
        let intact = self.db.gm_snapshot().is_ok_and(|s| &s == snapshot);
        diagnostic.finish(
            intact,
            restored.unwrap_or("echec"),
            &data,
            cancel.is_cancelled(),
            measured.is_err(),
        );
        let report = diagnostic.report(model)?;
        if data.is_null() {
            data = json!({"model":model});
        }
        let result = serde_json::to_value(&diagnostic)?;
        data["valid"] = json!(result["status"] == "valide");
        data["diagnostic"] = result;
        data["notes"] = json!([]);
        if measured.is_err() && !cancel.is_cancelled() {
            data["notes"] = json!([
                "Le diagnostic a été interrompu par une erreur du moteur. Vérifie les paliers et la mémoire disponible."
            ]);
        }
        let token = platform::id();
        let mut preview = self.gm.preview.lock().unwrap();
        if self.db.settings()?.gm {
            *preview = Some((token.clone(), report.clone()));
            data["preview"] = json!({"token":token,"report":report});
        }
        Ok(data)
    }
}
