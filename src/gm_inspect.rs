//! Le diagnostic d'un tour est une projection locale des compteurs et des contrôles.
//! Je ne transfère ni la reprise interne ni les textes des pièces, fiches et commandes.
use crate::{
    knowledge::Library,
    reports::{self, Citation},
    search,
    storage::{Mode, Source, Turn},
};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashSet},
    path::Path,
    time::{Duration, Instant},
};
use tokio_util::sync::CancellationToken;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WebDepth {
    #[default]
    Auto,
    Short,
    Comparison,
    Deep,
    Custom,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct GmLimits {
    pub web_depth: WebDepth,
    pub web_queries: usize,
    pub web_sources: usize,
    pub web_seconds: u64,
    pub memory_passages: usize,
    pub chat_cycle: usize,
    pub chat_total: usize,
    pub work_cycle: usize,
    pub work_total: usize,
    pub dev_cycle: usize,
    pub dev_total: usize,
}

impl Default for GmLimits {
    fn default() -> Self {
        Self {
            web_depth: WebDepth::Auto,
            web_queries: 8,
            web_sources: 24,
            web_seconds: 90,
            memory_passages: 0,
            chat_cycle: 14,
            chat_total: 14,
            work_cycle: 14,
            work_total: 28,
            dev_cycle: 20,
            dev_total: 72,
        }
    }
}

impl GmLimits {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            (1..=8).contains(&self.web_queries)
                && (1..=24).contains(&self.web_sources)
                && (10..=90).contains(&self.web_seconds),
            "Choisis de 1 à 8 requêtes, de 1 à 24 sources et de 10 à 90 secondes."
        );
        ensure!(
            self.memory_passages <= 8,
            "Limite de fiches invalide. Choisis Auto ou 1 à 8 passages."
        );
        for (mode, cycle, total, max_cycle, max_total) in [
            ("Chat", self.chat_cycle, self.chat_total, 14, 14),
            ("Working", self.work_cycle, self.work_total, 14, 28),
            ("Dev", self.dev_cycle, self.dev_total, 20, 72),
        ] {
            ensure!(
                (1..=max_cycle).contains(&cycle) && (cycle..=max_total).contains(&total),
                "{mode} · Choisis de 1 à {max_cycle} appels par cycle et de {cycle} à {max_total} au total."
            );
        }
        Ok(())
    }

    pub(crate) fn calls(&self, t: &Turn) -> (usize, usize) {
        let (cycle, total) = match t.mode {
            Mode::Dev => (self.dev_cycle, self.dev_total),
            Mode::Work => (self.work_cycle, self.work_total),
            Mode::Chat => (self.chat_cycle, self.chat_total),
        };
        if t.multi_agent() {
            (cycle, total)
        } else {
            // Le mode sans équipe conserve également sa borne historique.
            (cycle.min(14), total.min(14))
        }
    }

    pub(crate) fn passages(&self, t: &Turn) -> usize {
        let lower = t.input.to_lowercase();
        let usual = if t.mode == Mode::Work
            || ["compare", "comparaison", "rapport", "en détail", "analyse"]
                .iter()
                .any(|w| lower.contains(w))
        {
            8
        } else {
            5
        };
        if self.memory_passages == 0 {
            usual
        } else {
            usual.min(self.memory_passages)
        }
    }

    pub(crate) fn web(&self, automatic: WebDepth) -> WebBudget {
        // La profondeur dicte la stratégie, indépendamment du nombre de requêtes.
        let depth = match self.web_depth {
            WebDepth::Auto | WebDepth::Custom => automatic,
            selected => selected,
        };
        let (queries, sources, seconds) = match self.web_depth {
            WebDepth::Custom => (self.web_queries, self.web_sources, self.web_seconds),
            _ => match depth {
                WebDepth::Deep => (8, 24, 90),
                WebDepth::Comparison => (4, 12, 60),
                _ => (2, 8, 35),
            },
        };
        WebBudget {
            depth,
            queries,
            sources,
            seconds,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub(crate) struct WebBudget {
    pub depth: WebDepth,
    pub queries: usize,
    pub sources: usize,
    pub seconds: u64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub(crate) enum WebStop {
    Quota,
    Timeout,
    Refused,
    Empty,
    Unavailable,
}

impl WebStop {
    pub(crate) fn from_error(e: &anyhow::Error) -> Self {
        if !search::is_terminal_error(e) {
            return Self::Empty;
        }
        let message = e.to_string().to_lowercase();
        // L'erreur générique d'Exa conseille de vérifier le réseau ou le
        // quota. Ce conseil seul ne confirme pas un quota épuisé.
        if message.starts_with("quota ") || message.contains("http 429") {
            Self::Quota
        } else if message.contains("http ") {
            Self::Refused
        } else if message == "recherche trop longue"
            || e.downcast_ref::<reqwest::Error>()
                .is_some_and(reqwest::Error::is_timeout)
        {
            Self::Timeout
        } else {
            Self::Unavailable
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Quota => "Quota Web épuisé. Vérification limitée aux sources déjà recueillies.",
            Self::Timeout => "Délai de recherche atteint.",
            Self::Refused => "Requête refusée par le service Web.",
            Self::Empty => "Aucun résultat exploitable.",
            Self::Unavailable => "Service Web indisponible.",
        }
    }
}

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct Composition {
    pub instructions: usize,
    pub request: usize,
    pub history: usize,
    pub attachments: usize,
    pub memory: usize,
    pub web: usize,
    pub response: u32,
    pub reasoning: u32,
}

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GmTrace {
    pub(crate) budget: Option<WebBudget>,
    pub(crate) web_stop: Option<WebStop>,
    pub(crate) versions: usize,
    pub(crate) missing_versions: usize,
    pub(crate) sent_passages: Option<usize>,
    pub(crate) composition: Option<Composition>,
    pub(crate) cycle_calls: usize,
    pub(crate) first_text_ms: Option<u64>,
    pub(crate) truncated: bool,
    pub(crate) repetition: bool,
    pub(crate) rejections: BTreeMap<String, usize>,
    #[serde(skip)]
    pub(crate) started: Option<Instant>,
}

impl GmTrace {
    pub(crate) fn visible(&mut self) {
        if self.first_text_ms.is_none() {
            self.first_text_ms = self.started.map(|s| s.elapsed().as_millis() as u64);
        }
    }
}

fn sources(items: &[Source]) -> (usize, usize) {
    let pages = items.iter().filter(|s| s.read).count();
    let domains = items
        .iter()
        .filter(|s| s.read)
        .map(|s| search::site_key(&s.url))
        .collect::<HashSet<_>>()
        .len();
    (pages, domains)
}

fn web_report(t: &Turn) -> Value {
    let c = &t.checkpoint;
    let trace = c.gm_trace.as_ref();
    let budget = trace.and_then(|g| g.budget);
    let (pages, domains) = sources(&t.sources);
    let stop = if c.pending_query {
        if t.status == "running" {
            "Requête en cours."
        } else {
            "Résultat inconnu. Requête non rejouée."
        }
    } else if let Some(reason) = trace.and_then(|g| g.web_stop) {
        reason.label()
    } else if c.web_stopped {
        "Recherche interrompue."
    } else if !t.web || t.local_only {
        "Web désactivé pour ce tour."
    } else if budget.is_some_and(|b| c.web_elapsed_ms >= b.seconds.saturating_mul(1000)) {
        WebStop::Timeout.label()
    } else if budget.is_some_and(|b| t.sources.len() >= b.sources) {
        "Plafond de sources atteint."
    } else if budget.is_some_and(|b| c.queries.len() >= b.queries) {
        "Plafond de requêtes atteint."
    } else {
        ""
    };
    json!({
        "depth":budget.map(|b| b.depth), "queries":c.queries.len(),
        "queryLimit":budget.map(|b| b.queries), "sourceLimit":budget.map(|b| b.sources),
        "seconds":budget.map(|b| b.seconds), "elapsedMs":c.web_elapsed_ms,
        "sources":t.sources.len(), "pages":pages, "snippets":t.sources.len()-pages, "domains":domains,
        "versions":trace.map(|g|g.versions),"missingVersions":trace.map(|g|g.missing_versions),
        "limited":c.web_stopped || !c.queries.is_empty() && (domains < 2 || trace.is_some_and(|g|g.missing_versions>0)),
        "stop":stop
    })
}

pub fn tools(t: &Turn) -> Value {
    let c = &t.checkpoint;
    let (cycle, total) = c.gm_limits.calls(t);
    let used = c.gm_trace.as_ref().map(|g| g.cycle_calls);
    let remaining = total.saturating_sub(c.calls);
    let proof = &c.workspace["proof"];
    let revision = t.extra["revision"]
        .as_str()
        .filter(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()));
    let verified = t.extra["verified"] == true
        && revision.is_some()
        && (c.project.is_empty()
            || (proof["revision"] == t.extra["revision"] && proof["tests"] == t.extra["tests"]));
    let objectives = c.goals.iter().take(4).enumerate().map(|(i,_)| {
        let fact = c.proofs.get(i).map_or("", String::as_str);
        let linked = reports::citations(fact);
        let web = linked.iter().filter(|id|matches!(id,Citation::Web(n) if *n <= t.sources.len())).count();
        let memory = linked.iter().filter(|id|matches!(id,Citation::Local(n) if *n <= t.memory.len())).count();
        json!({"number":i+1, "completed":c.done.get(i)==Some(&true), "proof":!fact.trim().is_empty(),
            "web":web,"memory":memory,"unknown":linked.len()-web-memory})
    }).collect::<Vec<_>>();
    json!({
        "cycle":cycle, "total":total, "calls":c.calls, "cycleCalls":used,
        "remaining":remaining, "cycleRemaining":used.map(|n|cycle.saturating_sub(n).min(remaining)),
        "reserved":usize::from(t.mode != Mode::Dev && t.answer.is_empty()),
        "multiAgent":t.multi_agent(), "canResume":t.can_resume(), "editorPending":c.editor_pending,
        "goals":c.goals.len(), "completed":c.done.iter().take(c.goals.len()).filter(|v|**v).count(),
        "objectives":objectives,
        "exports":c.planned_exports, "files":t.files.len(),
        "devRevision":revision.map(|r|&r[..12]), "verified":verified, "tests":t.extra["tests"].as_u64(),
        "pendingCommand":!c.workspace["command"].is_null() && c.workspace["command"]["state"] != "finished",
        "appMinutes":30, "agentMinutes":30, "reviewMinutes":22
    })
}

pub(crate) fn checked_tools(
    root: &Path,
    db: &crate::storage::Storage,
    t: &Turn,
    cancel: &CancellationToken,
) -> Value {
    let mut out = tools(t);
    if t.mode == Mode::Work {
        out["verification"] = json!(
            t.files
                .iter()
                .take_while(|_| !cancel.is_cancelled())
                .map(|file| json!({"kind":file.kind, "valid":reports::verify(root,file).is_ok()}))
                .collect::<Vec<_>>()
        );
    }
    if t.mode == Mode::Dev && !t.checkpoint.project.is_empty() {
        let project_id = &t.checkpoint.project;
        let revision = (|| -> Result<String> {
            ensure!(!cancel.is_cancelled(), "Diagnostic annulé.");
            ensure!(&db.project(&t.thread)? == project_id, "Projet différent.");
            let project = crate::workspace::Project::load_for_inspection(root, project_id)?;
            let current = crate::studio::checked_revision(&project, cancel)?;
            ensure!(
                &db.project(&t.thread)? == project_id
                    && crate::workspace::Project::load_for_inspection(root, project_id)? == project,
                "Projet différent."
            );
            Ok(current)
        })();
        if let Ok(current) = revision {
            out["currentRevision"] = json!(&current[..12]);
            out["matchesRevision"] =
                json!(out["verified"] == true && t.extra["revision"] == current);
        } else {
            out["currentRevision"] = Value::Null;
            out["matchesRevision"] = Value::Null;
        }
    }
    out
}

pub(crate) fn checked_inspect(t: &Turn, lib: &Library) -> Value {
    let mut out = inspect(t);
    let numbers = out["references"]["memory"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| usize::try_from(v.as_u64()?).ok())
        .take(8)
        .collect::<Vec<_>>();
    out["references"]["memoryUnavailable"] = json!(lib.unavailable(t, &numbers));
    out
}

pub fn inspect(t: &Turn) -> Value {
    let c = &t.checkpoint;
    let trace = c.gm_trace.as_ref();
    let web = web_report(t);
    let last = t.activity.last();
    let stages = t.activity.iter().rev().take(128).rev().map(|a|
        json!({"seq":a.seq, "role":a.role, "phase":a.phase, "state":a.state, "attempt":a.attempt, "activeMs":a.active_ms})
    ).collect::<Vec<_>>();
    let linked = reports::citations(&t.answer);
    let (mut sites, mut notes) = (Vec::new(), Vec::new());
    for id in &linked {
        match id {
            Citation::Web(i) if *i <= t.sources.len() => sites.push(*i),
            Citation::Local(i) if *i <= t.memory.len() => notes.push(*i),
            _ => {}
        }
    }
    sites.sort_unstable();
    notes.sort_unstable();
    let unknown = linked.len() - sites.len() - notes.len();
    let stop = match t.status.as_str() {
        "running" => "Travail en cours.",
        "interrupted" => "Application interrompue.",
        "cancelled" => "Travail arrêté.",
        _ if c.editor_pending => "Confirmation de l’éditeur à vérifier.",
        _ if trace.is_some_and(|g| g.repetition) => "Suite répétitive interrompue.",
        _ if trace.is_some_and(|g| g.truncated) => "Limite de longueur atteinte.",
        "done" => "Travail terminé.",
        _ if c.calls >= c.gm_limits.calls(t).1 => "Budget total des appels atteint.",
        _ if trace.is_some_and(|g| g.cycle_calls >= c.gm_limits.calls(t).0) => {
            "Budget du cycle atteint."
        }
        _ if c.web_stopped => web["stop"].as_str().unwrap_or_default(),
        "partial" if trace.is_some_and(|g| !g.rejections.is_empty()) => {
            "Des affirmations n’ont pas pu être confirmées."
        }
        "partial" if c.done.iter().any(|done| !done) => "Des objectifs restent à vérifier.",
        "partial"
            if c.composed
                && c.planned_exports
                    .iter()
                    .any(|f| !t.files.iter().any(|file| file.kind == f.extension())) =>
        {
            "Des exports restent à terminer."
        }
        "partial" => "Vérifications restantes.",
        _ => "Arrêt non documenté.",
    };
    json!({
        "version":1, "id":t.id, "thread":t.thread, "revision":c.gm_revision, "mode":t.mode, "model":t.model,
        "status":t.status, "provisional":t.status=="running", "detailed":trace.is_some(),
        "activeMs":last.map(|a|a.active_ms), "thinkingMs":last.map(|a|a.thinking_ms),
        "firstTextMs":trace.and_then(|g|g.first_text_ms), "calls":c.calls,
        "estimatedInput":c.estimated_input, "generatedTokens":c.generated_tokens, "compactions":c.compactions,
        "context":t.context_loaded["effective"].as_u64(), "confirmed":t.context_loaded["confirmed"].as_bool(),
        "composition":trace.and_then(|g|g.composition.as_ref()),
        "stages":stages,"stageCount":t.activity.len(), "web":web,
        "memory":{"passages":t.memory.len(),"limit":c.gm_limits.passages(t),"sent":trace.and_then(|g|g.sent_passages)},
        "tools":tools(t), "references":{"web":sites,"memory":notes,"unknown":unknown},
        "rejections":trace.map(|g|&g.rejections), "stop":stop
    })
}

pub(crate) fn memory(lib: &Library, t: &Turn, cancel: &CancellationToken) -> Result<Value> {
    ensure!(
        !t.input.trim().is_empty() && t.input.len() <= 4096,
        "Question vide ou trop longue."
    );
    t.checkpoint.gm_limits.validate()?;
    lib.diagnose(t, cancel)
}

pub(crate) fn index(lib: &Library, cancel: &CancellationToken, rebuild: bool) -> Result<Value> {
    lib.inspect_index(cancel, rebuild)
}

pub async fn web_test(text: &str, limits: &GmLimits, cancel: &CancellationToken) -> Result<Value> {
    limits.validate()?;
    ensure!(!cancel.is_cancelled(), "Essai annulé.");
    // Le choix public empêche toute inclusion de texte du fil ou d'une fiche.
    let query = match text {
        "poe" => "Path of Exile 2 patch notes 0.3.0",
        "python" => "Python documentation pathlib",
        "blender" => "Blender documentation animation",
        _ => anyhow::bail!("Choisis une question publique proposée."),
    };
    let query = search::validate_query(query)?;
    let budget = limits.web(if text == "poe" {
        WebDepth::Comparison
    } else {
        WebDepth::Short
    });
    let start = Instant::now();
    let (mut items, reason) = match tokio::time::timeout(
        Duration::from_secs(budget.seconds),
        search::search(&query, cancel),
    )
    .await
    {
        Ok(Ok(items)) => (items, None),
        Ok(Err(e)) => (vec![], Some(WebStop::from_error(&e))),
        Err(_) => (vec![], Some(WebStop::Timeout)),
    };
    ensure!(!cancel.is_cancelled(), "Essai annulé.");
    if text == "poe" {
        items.retain(|s| {
            search::matches_version(&s.excerpt, "0.3.0")
                || search::matches_version(&s.title, "0.3.0")
                    && search::versions(&s.excerpt).is_empty()
        });
    }
    items.truncate(budget.sources);
    let (pages, domains) = sources(&items);
    Ok(
        json!({"queries":1,"elapsedMs":start.elapsed().as_millis() as u64,"sources":items.len(),
        "pages":pages,"snippets":items.len()-pages,"domains":domains,"limited":domains<2,
        "stop":reason.map(WebStop::label).unwrap_or(if items.is_empty() {WebStop::Empty.label()} else {""})}),
    )
}

pub async fn connectors(root: &Path, cancel: &CancellationToken) -> Result<Value> {
    crate::connectors::diagnose(root, cancel).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{knowledge, mission::Checkpoint, model::Model, platform, storage::Storage};

    #[test]
    fn gm_limites_compatibles_anciennes_missions_et_bornes() -> Result<()> {
        assert!(matches!(
            WebStop::from_error(&anyhow::anyhow!("Vérifiez le réseau ou le quota gratuit.")),
            WebStop::Unavailable
        ));
        assert!(matches!(
            WebStop::from_error(&anyhow::anyhow!("Recherche trop longue")),
            WebStop::Timeout
        ));
        assert!(matches!(
            WebStop::from_error(&anyhow::anyhow!("Recherche web indisponible (HTTP 403).")),
            WebStop::Refused
        ));
        let old: Checkpoint = serde_json::from_str(r#"{"calls":11}"#)?;
        assert_eq!(old.gm_limits, GmLimits::default());
        assert!(old.gm_trace.is_none());
        let mut t = Turn::default();
        for (mode, expected) in [
            (Mode::Chat, (14, 14)),
            (Mode::Dev, (20, 72)),
            (Mode::Work, (14, 28)),
        ] {
            t.mode = mode;
            t.thinking = false;
            assert_eq!(old.gm_limits.calls(&t), (14, 14));
            t.thinking = true;
            assert_eq!(old.gm_limits.calls(&t), expected);
        }
        let limits: GmLimits = serde_json::from_value(json!({"webDepth":"custom","webQueries":1,
            "webSources":1,"webSeconds":10,"workCycle":1,"workTotal":1,"memoryPassages":1}))?;
        limits.validate()?;
        assert_eq!(limits.calls(&t), (1, 1));
        assert_eq!(limits.passages(&t), 1);
        let budget = limits.web(WebDepth::Deep);
        assert_eq!(budget.depth, WebDepth::Deep);
        assert_eq!((budget.queries, budget.sources, budget.seconds), (1, 1, 10));
        for invalid in [
            json!({"webQueries":9}),
            json!({"webSources":0}),
            json!({"webSeconds":9}),
            json!({"webDepth":"other"}),
            json!({"unknown":1}),
            json!({"memoryPassages":9}),
            json!({"workCycle":0}),
            json!({"chatTotal":1}),
            json!({"devTotal":73}),
        ] {
            assert!(
                !serde_json::from_value::<GmLimits>(invalid).is_ok_and(|v| v.validate().is_ok())
            );
        }
        Ok(())
    }

    #[test]
    fn gm_projection_sans_texte_de_reprise_ni_donnees_privees() {
        let mut t = Turn::new("".into(), "CONFIDENTIEL".into(), Mode::Dev, Model::Small);
        t.checkpoint.workspace =
            json!({"command":{"text":"CONFIDENTIEL"},"proof":{"message":"CONFIDENTIEL"}});
        t.checkpoint.queries.push("CONFIDENTIEL".into());
        t.checkpoint.proofs.push("CONFIDENTIEL".into());
        t.checkpoint.goals.push("CONFIDENTIEL".into());
        t.checkpoint.gap = "CONFIDENTIEL".into();
        t.extra = json!({"wheels":["CONFIDENTIEL"],"revision":"CONFIDENTIEL"});
        t.answer = "CONFIDENTIEL [2] [M1].".into();
        t.memory.push(knowledge::Passage {
            title: "CONFIDENTIEL".into(),
            ..Default::default()
        });
        for i in 1..=140 {
            t.record("Opérateur terminal", "model", i, "CONFIDENTIEL");
        }
        let read = inspect(&t);
        assert_eq!(read["tools"]["pendingCommand"], true);
        assert_eq!(read["tools"]["objectives"][0]["proof"], true);
        t.checkpoint.workspace["command"]["state"] = json!("finished");
        assert_eq!(tools(&t)["pendingCommand"], false);
        assert!(read["firstTextMs"].is_null() && read["web"]["queryLimit"].is_null());
        assert_eq!(read["stages"].as_array().unwrap().len(), 128);
        assert_eq!(read["stages"][0]["seq"], 13);
        assert_eq!(read["references"]["unknown"], 1);
        assert!(!read.to_string().contains("CONFIDENTIEL"));
        assert!(
            serde_json::to_value(t).unwrap()["checkpoint"]
                .get("gm_trace")
                .is_none()
        );
    }

    #[test]
    fn gm_reference_deja_purgee_ou_acces_retire() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let db = Storage::open(dir.path())?;
        let lib = Library::new(dir.path(), db.clone());
        let cancel = CancellationToken::new();
        knowledge::command(
            &lib,
            &json!({"op":"save","path":"Pomme.txt","text":"La compote contient 120 g de sucre."}),
        )?;
        let mut t = Turn::new(
            "".into(),
            "D’après ma recette de compote combien de sucre ?".into(),
            Mode::Chat,
            Model::Small,
        );
        lib.prepare(&mut t, &cancel)?;
        assert_eq!(t.memory.len(), 1);
        t.answer = "La compote contient 120 g de sucre [M1].".into();
        db.begin(&t, "")?;
        let stored = db.turn(&t.id)?;
        let p = &stored.memory[0];
        let view = || checked_inspect(&stored, &lib)["references"]["memoryUnavailable"].clone();
        assert_eq!(view(), 0, "révision initiale");
        lib.select_thread(
            &t.thread,
            &knowledge::Selection {
                mode: "off".into(),
                ids: vec![],
            },
        )?;
        assert_eq!(view(), 1, "droits retirés");
        lib.select_thread(&t.thread, &Default::default())?;
        knowledge::command(
            &lib,
            &json!({"op":"save","id":p.id,"rev":p.rev,"text":"Compote 150 g"}),
        )?;
        // En usage normal, le gestionnaire relance l’indexation après chaque
        // écriture. Attendre cette étape avant de consulter l’état des accès.
        lib.warm(&cancel, |_, _| {})?;
        assert_eq!(view(), 0, "version conservée après mise à jour");
        knowledge::command(&lib, &json!({"op":"purge","id":p.id}))?;
        lib.warm(&cancel, |_, _| {})?;
        assert_eq!(view(), 1, "historique purgé");
        assert!(!checked_inspect(&stored, &lib).to_string().contains("Pomme"));
        Ok(())
    }

    #[test]
    fn gm_simulation_sans_ecriture_selection_et_reconstruction() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let db = Storage::open(dir.path())?;
        let lib = Library::new(dir.path(), db.clone());
        let cancel = CancellationToken::new();
        let mut t = Turn::new(
            "".into(),
            "Mémorise cette donnée Alpha".into(),
            Mode::Chat,
            Model::Small,
        );
        assert!(memory(&lib, &t, &cancel).is_err());
        assert!(!dir.path().join(knowledge::FOLDER).exists());
        for folder in ["Atelier", "Confidentiel"] {
            knowledge::command(&lib, &json!({"op":"mkdir","path":folder}))?;
            for i in 1..=3 {
                knowledge::command(
                    &lib,
                    &json!({"op":"save","path":format!("{folder}/Alpha{i}.md"),
                    "text":format!("Donnée Alpha {i} dans {folder}. MarqueurPrive")}),
                )?;
            }
        }
        let entries = knowledge::command(&lib, &json!({"op":"list"}))?["entries"].clone();
        let folder = entries
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["path"] == "Atelier")
            .unwrap();
        t.checkpoint.project = platform::id();
        knowledge::command(
            &lib,
            &json!({"op":"select","target":"project","project":t.checkpoint.project,
            "selection":{"mode":"custom","ids":[folder["id"]]}}),
        )?;
        lib.warm(&cancel, |_, _| {})?;
        let summary = memory(&lib, &t, &cancel)?;
        assert_eq!(summary["scope"], "project");
        assert_eq!(summary["allowed"], 3);
        assert_eq!(summary["excluded"], 3);
        assert_eq!(summary["passages"], 3);
        assert!(
            !summary.to_string().contains("Confidentiel")
                && !summary.to_string().contains("MarqueurPrive")
        );
        assert!(db.history(&t.thread, 10)?.is_empty());
        t.checkpoint.gm_limits.memory_passages = 1;
        t.input = "D’après mes notes, quelle donnée Alpha ?".into();
        let view = memory(&lib, &t, &cancel)?;
        assert_eq!(view["passages"], 1);
        assert!(!lib.prepare(&mut t, &cancel)?);
        assert_eq!(t.memory.len(), 1);
        assert_eq!(view["ranked"][0]["title"], t.memory[0].title);
        lib.select_thread(
            &t.thread,
            &knowledge::Selection {
                mode: "off".into(),
                ids: vec![],
            },
        )?;
        let off = memory(&lib, &t, &cancel)?;
        assert_eq!(off["scope"], "thread");
        assert_eq!(off["allowed"], 0);
        assert_eq!(off["passages"], 0);
        let initial = index(&lib, &cancel, false)?;
        assert_eq!(initial["documents"], 6);
        let stop = CancellationToken::new();
        stop.cancel();
        assert!(index(&lib, &stop, true).is_err());
        assert_eq!(index(&lib, &cancel, false)?, initial);
        let rebuilt = index(&lib, &cancel, true)?;
        assert_eq!(rebuilt["documents"], 6);
        assert_eq!(rebuilt["rebuilt"], true);
        assert_eq!(index(&lib, &cancel, false)?, initial);
        assert_eq!(
            knowledge::command(&lib, &json!({"op":"list"}))?["entries"],
            entries
        );
        Ok(())
    }

    #[tokio::test]
    async fn gm_test_web_refuse_texte_prive_et_annulation_et_connecteur_absent() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let token = CancellationToken::new();
        let limits = GmLimits::default();
        assert_eq!(connectors(dir.path(), &token).await?["sessions"], json!([]));
        assert!(web_test("fichier-projet", &limits, &token).await.is_err());
        token.cancel();
        assert!(web_test("poe", &limits, &token).await.is_err());
        Ok(())
    }

    #[test]
    fn gm_revision_dev_controle_fichiers_projet_et_journal_sans_reprise() -> Result<()> {
        use crate::workspace::{Change, Project};
        let dir = tempfile::tempdir()?;
        let data = dir.path().join("Profil");
        let project = dir.path().join("Exemple");
        std::fs::create_dir(&project)?;
        let db = Storage::open(&data)?;
        let mut t = Turn::new("".into(), "Essai".into(), Mode::Dev, Model::Small);
        let token = CancellationToken::new();
        let p = Project::open(&data, &project)?;
        std::fs::write(project.join("main.py"), "print(1)")?;
        let recorded = crate::studio::checked_revision(&p, &token)?;
        t.extra = json!({"revision":recorded,"tests":2,"verified":true});
        t.checkpoint.workspace = json!({"proof":{"revision":recorded,"tests":2}});
        t.checkpoint.project = p.id.clone();
        db.bind_project(&t.thread, &p.id)?;
        assert_eq!(
            checked_tools(&data, &db, &t, &token)["matchesRevision"],
            true
        );
        std::fs::write(project.join("main.py"), "print(2)")?;
        assert_eq!(
            checked_tools(&data, &db, &t, &token)["matchesRevision"],
            false
        );
        db.bind_project(&t.thread, &platform::id())?;
        assert!(checked_tools(&data, &db, &t, &token)["currentRevision"].is_null());
        db.bind_project(&t.thread, &p.id)?;
        let observer = Project::load_for_inspection(&data, &p.id)?;
        let change = Change {
            path: "autre.py".into(),
            revision: String::new(),
            content: Some("print(3)".into()),
        };
        assert!(observer.apply(&data, vec![change]).is_err());
        assert!(!project.join("autre.py").exists());
        let journal = data.join("Espaces").join(&p.id).join("operation.bin");
        std::fs::write(&journal, b"incomplet")?;
        assert!(observer.read("main.py").is_err());
        assert!(checked_tools(&data, &db, &t, &token)["currentRevision"].is_null());
        assert_eq!(std::fs::read(&journal)?, b"incomplet");
        assert_eq!(
            std::fs::read_to_string(project.join("main.py"))?,
            "print(2)"
        );
        Ok(())
    }
}
