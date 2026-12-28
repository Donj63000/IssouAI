//! Je ne sérialise que les mesures de nos essais locaux. En particulier, un
//! message d’erreur peut contenir un chemin privé et reste hors du fichier.
use super::*;
use crate::preferences::CONTEXTS;

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Diagnostic {
    initial_free_ram_bytes: Option<u64>,
    initially_loaded: bool,
    stage: &'static str,
    checks: Vec<Reading>,
    levels: Vec<Level>,
    profile_unchanged: bool,
    restoration: &'static str,
    status: &'static str,
    control: &'static str,
    interruption_checked: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Reading {
    test: &'static str,
    correct: bool,
    requested: u32,
    confirmed: Option<u32>,
    backend: &'static str,
    gpu_family: &'static str,
    load_ms: u64,
    ms: u64,
    first_ms: Option<u64>,
    prompt_tokens: Option<u64>,
    total_tokens: Option<u64>,
    visible_tokens: Option<u64>,
    reasoning_tokens: Option<u64>,
    reasoning: bool,
    reasoning_budget: u32,
    truncated: bool,
    tokens_per_second: Option<f64>,
    peak_ram_bytes: Option<usize>,
    vram_bytes: Option<u64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Level {
    requested: u32,
    confirmed: Option<u32>,
    exercised: Option<u64>,
    state: &'static str,
    load_ms: Option<u64>,
}

impl Level {
    fn new(requested: u32) -> Self {
        Self {
            requested,
            confirmed: None,
            exercised: None,
            state: "nonTeste",
            load_ms: None,
        }
    }
}

fn family(label: &str) -> &'static str {
    let name = label.to_ascii_lowercase();
    if name.contains("radeon") {
        "AMD Radeon"
    } else if name.contains("nvidia") || name.contains("geforce") {
        "NVIDIA"
    } else if name.contains("intel") {
        "Intel"
    } else {
        "autre"
    }
}

impl Diagnostic {
    pub(crate) fn new(initially_loaded: bool) -> Self {
        Self {
            initially_loaded,
            initial_free_ram_bytes: platform::available_memory().ok(),
            stage: "Démarrage et réglages",
            levels: CONTEXTS.into_iter().map(Level::new).collect(),
            ..Default::default()
        }
    }

    pub(crate) fn finish(
        &mut self,
        intact: bool,
        restored: &'static str,
        initial: &Value,
        stopped: bool,
        failed: bool,
    ) {
        self.profile_unchanged = intact;
        self.restoration = restored;
        self.control = if initial["valid"] == true {
            "valide"
        } else if initial.is_null() {
            "incomplet"
        } else {
            "repli"
        };
        self.interruption_checked = initial["cancelled"] == true;
        self.status = if !intact || restored == "echec" || failed && !stopped {
            "erreur"
        } else if stopped {
            "annule"
        } else if restored == "repli"
            || self.control != "valide"
            || !self.interruption_checked
            || self.checks.is_empty()
            || self
                .checks
                .iter()
                .any(|r| !r.correct || r.confirmed.is_none() || r.truncated)
            || self.levels.iter().any(|l| l.state != "valide")
        {
            "partiel"
        } else {
            "valide"
        };
    }

    pub(crate) fn report(&self, model: Model) -> Result<String> {
        Ok(serde_json::to_string_pretty(&json!({
            "format":1,"type":"diagnostic-modele","version":env!("CARGO_PKG_VERSION"),
            "edition":crate::owned::EDITION,"model":model.title(),
            "ramBytes": match platform::system_memory(){0=>None,n=>Some(n)},
            "diagnostic":self
        }))?)
    }

    async fn measure(
        &mut self,
        server: &Server,
        name: &'static str,
        prompt: &Prompt,
        cancel: &CancellationToken,
        validate: impl FnOnce(&Answer) -> bool,
    ) -> Result<bool> {
        self.stage = name;
        let answer = server.ask(prompt, cancel, |_| {}).await?;
        let correct = validate(&answer);
        let visible = server.visible_tokens(&answer.text, cancel).await;
        let card = server.card.as_ref();
        let pid = server.pid();
        let gpu = card.map(|v| v.name.clone());
        let vram = if let Some(name) = gpu {
            tokio::task::spawn_blocking(move || GpuCounters::open(pid, &name)?.collect().1).await?
        } else {
            None
        };
        let reading = Reading {
            test: name,
            correct,
            requested: server.requested_context,
            confirmed: server.context_confirmed.then_some(server.context),
            backend: if card.is_some() { "Vulkan" } else { "CPU" },
            gpu_family: card.map_or("aucune", |v| family(&v.name)),
            load_ms: server.load_ms,
            ms: answer.elapsed_ms,
            first_ms: answer.first_ms,
            prompt_tokens: answer.prompt_tokens,
            total_tokens: answer.measured_tokens,
            visible_tokens: visible,
            reasoning_tokens: answer.reasoning_tokens,
            reasoning: answer.reasoning,
            reasoning_budget: prompt.budget.unwrap_or(0),
            truncated: answer.truncated,
            tokens_per_second: answer.measured_tps,
            peak_ram_bytes: peak(server),
            vram_bytes: vram,
        };
        self.checks.push(reading);
        ensure!(!cancel.is_cancelled(), "Essai interrompu.");
        Ok(correct)
    }

    pub(crate) async fn run(
        &mut self,
        engine: &mut Engine,
        path: &ModelPath,
        base: &Tuning,
        cancel: &CancellationToken,
        status: Status,
    ) -> Result<()> {
        let server = engine
            .ready_for_tuning(path, base, 8192, cancel, status.clone())
            .await?;
        status("Vérification des réponses et de la continuité d’un fil fictif…".into());
        for i in [0, 1, 2, 4] {
            self.measure(server, CASES[i], &trial(i, base, 128), cancel, |a| {
                valid(i, a)
            })
            .await?;
        }
        let mut history = Prompt::text(
            "Tu réponds uniquement par le nombre et la couleur en français.",
            "J’ai 75 pions bleus. Combien et de quelle couleur ?",
        );
        history.messages.extend([
            json!({"role":"assistant","content":"75 bleus"}),
            json!({"role":"user","content":"J’en retire 8. Combien m’en reste-t-il et de quelle couleur ?"})
        ]);
        history.max_tokens = 64;
        self.measure(server, "Conversation", &history, cancel, |a| {
            matches!(
                a.text.trim().trim_end_matches('.').to_lowercase().as_str(),
                "67 bleus" | "67 pions bleus"
            ) && !a.truncated
        })
        .await?;
        status("Mesure du texte visible et de la réflexion…".into());
        for (name, budget) in [
            ("Sans réflexion", 0),
            ("Réflexion courte", 128),
            ("Réflexion longue", 512),
        ] {
            let mut question = reasoning_prompt(budget, base);
            question.thinking = budget > 0;
            let effective = question.budget.unwrap_or(0);
            question.max_tokens = 64 + effective;
            self.measure(server, name, &question, cancel, |a| {
                a.text.trim().trim_end_matches('.') == "102"
                    && !a.truncated
                    && (budget != 0 || !a.reasoning)
            })
            .await?;
        }
        // Je vérifie chaque taille à froid. La sonde de lecture ne prétend
        // jamais avoir rempli toute la fenêtre allouée par le serveur.
        for index in 0..self.levels.len() {
            ensure!(!cancel.is_cancelled(), "Essai interrompu.");
            self.stage = "Chargement du palier";
            let target = self.levels[index].requested;
            status(format!("Contexte · essai de {target} jetons…"));
            engine.unload_checked()?;
            let tuning = Tuning {
                context: target,
                ..base.clone()
            };
            let card = if base.cpu {
                None
            } else if base.device.is_empty() {
                runtime::detect(path).await
            } else {
                runtime::devices(path)
                    .await?
                    .into_iter()
                    .find(|c| c.device == base.device)
            };
            if !Server::context_possible(path, &tuning, target, card.as_ref())? {
                self.levels[index].state = "memoire";
                break;
            }
            self.levels[index].state = "echec";
            let server = engine
                .ready_for_tuning(path, &tuning, target, cancel, status.clone())
                .await?;
            let level = &mut self.levels[index];
            level.load_ms = Some(server.load_ms);
            if !server.context_confirmed {
                level.state = "nonConfirme";
                break;
            }
            level.confirmed = Some(server.context);
            if server.context != target
                || server.context_notice.is_some()
                || !base.cpu && server.card.is_none()
            {
                level.state = "repli";
                break;
            }
            let scan = trial(3, &tuning, 64);
            let ok = self
                .measure(server, CASES[3], &scan, cancel, |a| valid(3, a))
                .await?;
            let level = &mut self.levels[index];
            level.exercised = self.checks.last().and_then(|r| r.prompt_tokens);
            if !ok {
                break;
            }
            if level.exercised.is_none() {
                level.state = "mesureAbsente";
                break;
            }
            level.state = "valide";
        }
        self.stage = "Fin des mesures";
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn diagnostic_filtre_et_distingue_les_replis() -> Result<()> {
        let marker = "PRIVE-CLIENT-SECRET";
        let initial = json!({"pid":42,"valid":true,"cancelled":true,"answer":marker,"journal":marker,
            "profile":marker,"path":marker,"error":marker,"history":[marker]});
        assert_eq!(family(&format!("Radeon RX {marker}")), "AMD Radeon");
        let mut diag = Diagnostic::new(true);
        diag.finish(true, "repli", &initial, false, false);
        let report = diag.report(Model::Large)?;
        assert!(!report.contains(marker) && !report.contains("pid"));
        let doc: Value = serde_json::from_str(&report)?;
        let d = &doc["diagnostic"];
        let keys = |v: &Value| {
            v.as_object()
                .unwrap()
                .keys()
                .cloned()
                .collect::<std::collections::BTreeSet<_>>()
        };
        let allowed = |names: &str| {
            names
                .split_whitespace()
                .map(str::to_string)
                .collect::<std::collections::BTreeSet<_>>()
        };
        assert_eq!(
            keys(&doc),
            allowed("format type version edition model ramBytes diagnostic")
        );
        assert_eq!(
            keys(d),
            allowed(
                "initialFreeRamBytes initiallyLoaded stage checks levels profileUnchanged restoration status control interruptionChecked"
            )
        );
        assert_eq!(
            keys(&d["levels"][0]),
            allowed("requested confirmed exercised state loadMs")
        );
        assert_eq!(d["status"], "partiel");
        assert_eq!(d["levels"][6]["requested"], 262144);
        assert!(d["levels"][6]["confirmed"].is_null());
        diag.finish(true, "restaure", &initial, true, false);
        assert_eq!(diag.status, "annule");
        diag.finish(true, "echec", &initial, true, false);
        assert_eq!(diag.status, "erreur");
        diag.finish(false, "restaure", &initial, false, false);
        assert_eq!(diag.status, "erreur");
        Ok(())
    }
}
