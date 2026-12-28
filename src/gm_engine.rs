//! Je ne conserve qu’un état technique du serveur, sans conversation. Les
//! essais utilisent des questions publiques fixes et n’ouvrent aucune base.
mod diagnostic;
use crate::{
    agent::fields,
    model::{self, Model, ModelPath},
    platform::{self, GpuCounters, ProcessSample},
    preferences::Tuning,
    runtime::{self, Answer, Engine, Prompt, Server, Status},
};
use anyhow::{Result, ensure};
pub(crate) use diagnostic::Diagnostic;
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};
use tokio_util::sync::CancellationToken;

fn description(server: &Server) -> Value {
    let model = server.path.model;
    json!({
        "pid":server.pid(), "model":model, "hardware":server.hardware,
        "context":server.context, "requested":server.requested_context,
        "demand":server.demand, "confirmed":server.context_confirmed,
        "notice":server.context_notice, "tuning":server.tuning, "card":server.card,
        "reserveMib":server.tuning.reserve(model), "loadMs":server.load_ms,
        "reasoningLimit":runtime::reasoning_budget(model, server.context)
    })
}

#[derive(Default)]
struct Monitor {
    pid: Option<u32>,
    description: Value,
    calls: u64,
    last: Value,
    watched: Option<Instant>,
}

static MONITOR: LazyLock<Mutex<Monitor>> = LazyLock::new(Default::default);

// Je n’emprunte jamais le verrou du moteur pour rafraîchir le tableau pendant
// une réponse. Une lecture ou une courbe n'entretient donc pas son activité.
pub(crate) fn publish(server: &Server) {
    let mut live = MONITOR.lock().unwrap_or_else(|e| e.into_inner());
    if live.pid != Some(server.pid()) {
        live.calls = 0;
        live.last = Value::Null;
    }
    live.pid = Some(server.pid());
    live.description = description(server);
}

pub(crate) fn forget(pid: u32) {
    let mut live = MONITOR.lock().unwrap_or_else(|e| e.into_inner());
    if live.pid == Some(pid) {
        *live = Monitor {
            watched: live.watched,
            ..Default::default()
        };
    }
}

pub(crate) struct Measurement {
    pid: u32,
    finished: bool,
}

impl Measurement {
    pub fn begin(pid: u32) -> Self {
        let mut live = MONITOR.lock().unwrap_or_else(|e| e.into_inner());
        if live.pid == Some(pid) {
            live.calls += 1;
            live.last = Value::Null;
        }
        Self {
            pid,
            finished: false,
        }
    }

    fn set(&self, value: impl FnOnce() -> Value) {
        let mut live = MONITOR.lock().unwrap_or_else(|e| e.into_inner());
        if live.pid == Some(self.pid)
            && live
                .watched
                .is_some_and(|t| t.elapsed() < Duration::from_secs(3))
        {
            live.last = value();
        }
    }

    pub fn first(&self, ms: Option<u64>) {
        self.set(|| json!({"running":true, "firstMs":ms}));
    }

    pub fn finish(&mut self, answer: &Answer) {
        self.finished = true;
        self.set(|| {
            json!({
                "running":false, "firstMs":answer.first_ms, "ms":answer.elapsed_ms,
                "tokens":answer.measured_tokens, "promptTokens":answer.prompt_tokens,
                "tps":answer.measured_tps, "truncated":answer.truncated
            })
        });
    }
}

impl Drop for Measurement {
    fn drop(&mut self) {
        if !self.finished {
            self.set(|| json!({"running":false, "interrupted":true}));
        }
    }
}

fn cpu(
    previous: Option<ProcessSample>,
    current: Option<ProcessSample>,
    elapsed: Duration,
) -> Option<f64> {
    let (a, b) = (previous?, current?);
    if a.created != b.created || elapsed.is_zero() || elapsed > Duration::from_secs(3) {
        return None;
    }
    // GetProcessTimes compte en intervalles de 100 ns, tous cœurs confondus.
    let seconds = b.ticks.checked_sub(a.ticks)? as f64 / 10_000_000.0;
    let cores = std::thread::available_parallelism().ok()?.get() as f64;
    Some((100.0 * seconds / (elapsed.as_secs_f64() * cores)).min(100.0))
}

#[derive(Default)]
struct Counters {
    pid: Option<u32>,
    app: Option<ProcessSample>,
    engine: Option<ProcessSample>,
    updated: Option<Instant>,
    gpu: Option<GpuCounters>,
    last: Value,
}

static COUNTERS: LazyLock<Mutex<Counters>> = LazyLock::new(Default::default);

pub fn stop_monitoring() {
    let mut counters = COUNTERS.lock().unwrap_or_else(|e| e.into_inner());
    *counters = Counters::default();
    let mut live = MONITOR.lock().unwrap_or_else(|e| e.into_inner());
    live.watched = None;
    live.last = Value::Null;
}

pub fn sample() -> Value {
    let mut counters = COUNTERS.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    let (pid, mut engine) = {
        let mut live = MONITOR.lock().unwrap_or_else(|e| e.into_inner());
        live.watched = Some(now);
        let mut engine = live.description.clone();
        if live.pid.is_some() {
            engine["last"] = live.last.clone();
            engine["calls"] = live.calls.into();
        }
        (live.pid, engine)
    };
    let elapsed = counters
        .updated
        .map_or(Duration::ZERO, |t| now.duration_since(t));
    if counters.updated.is_some() && pid == counters.pid && elapsed < Duration::from_millis(750) {
        return counters.last.clone();
    }
    let app = platform::process_sample(std::process::id());
    let server = pid.and_then(platform::process_sample);
    if server.is_none() {
        engine = Value::Null;
    }
    let changed = counters.pid != pid
        || counters.engine.map(|p| p.created) != server.map(|p| p.created)
        || elapsed > Duration::from_secs(3);
    if changed {
        counters.gpu = pid.and_then(|pid| GpuCounters::open(pid, engine["card"]["name"].as_str()?));
        counters.engine = None;
    }
    let (gpu, vram) = counters
        .gpu
        .as_mut()
        .map_or((None, None), GpuCounters::collect);
    let total = platform::system_memory();
    let sample = json!({
        "ramTotal":(total != 0).then_some(total), "ramAvailable":platform::available_memory().ok(),
        "maxThreads":platform::max_threads(),
        "appRam":app.and_then(|p| p.resident), "appCpu":cpu(counters.app,app,elapsed),
        "engineRam":server.and_then(|p| p.resident), "enginePeak":server.and_then(|p| p.peak),
        "engineCpu":cpu(counters.engine,server,elapsed), "gpu":gpu,"vram":vram,"engine":engine
    });
    counters.pid = pid;
    counters.updated = Some(now);
    counters.app = app;
    counters.engine = server;
    counters.last = sample.clone();
    sample
}

pub async fn cards(path: &ModelPath) -> Result<Value> {
    let engine = path.engine.clone();
    tokio::task::spawn_blocking(move || model::verify_engine(&engine, &CancellationToken::new()))
        .await??;
    Ok(json!({"cards":runtime::devices(path).await?, "maxThreads":platform::max_threads()}))
}

fn warmup(tuning: &Tuning) -> Prompt {
    let mut prompt = Prompt::text(
        "Tu suis exactement la consigne.",
        "Réponds uniquement par les deux mots « Bonjour Issou ».",
    );
    prompt.max_tokens = 64;
    prompt.sampling = Some(tuning.clone());
    prompt
}

async fn check(server: &Server, cancel: &CancellationToken) -> Result<Value> {
    let result = server.ask(&warmup(&server.tuning), cancel, |_| {}).await?;
    ensure!(!cancel.is_cancelled(), "Essai arrêté.");
    ensure!(
        crate::qualification::valid_answer(0, &result.text, result.reasoning, result.truncated),
        "Le moteur répond mais la salutation de contrôle n’a pas été validée."
    );
    Ok(
        json!({"engine":description(server), "valid":true, "ms":result.elapsed_ms,
        "tokens":result.measured_tokens, "firstMs":result.first_ms,
        "peakRam":peak(server), "answer":result.text}),
    )
}

fn peak(server: &Server) -> Option<usize> {
    let peak = server.peak_ram();
    (peak != 0).then_some(peak)
}

pub async fn preheat(
    engine: &mut Engine,
    path: &ModelPath,
    tuning: &Tuning,
    cancel: &CancellationToken,
    status: Status,
) -> Result<Value> {
    let server = engine
        .ready_for_tuning(path, tuning, 8192, cancel, status.clone())
        .await?;
    status("Contrôle d’une réponse en français…".into());
    check(server, cancel).await
}

const CASES: [&str; 5] = [
    "Français",
    "Calcul avec unité",
    "Format JSON",
    "Document long",
    "Contradiction documentée",
];

fn trial(index: usize, tuning: &Tuning, limit: u32) -> Prompt {
    let system = "Tu réponds en français. Suis exactement la forme demandée, sans commentaire.";
    let mut prompt = match index {
        0 => Prompt::text(
            system,
            "Corrige l’accord dans « Les fleur sont bleu ». Renvoie la phrase corrigée uniquement.",
        ),
        1 => Prompt::text(
            system,
            "Un carton contient 17 sachets de 6 g. Donne la masse totale uniquement en chiffres suivis de l’unité g.",
        ),
        2 => Prompt::text(
            system,
            "Multiplie 24 par 7 et place l’entier obtenu dans resultat.",
        )
        .structured(fields(json!({"resultat":{"type":"integer"}})), limit),
        3 => {
            let mut document = String::new();
            for index in 1..=144 {
                let code = if index == 73 { "FLEUVE" } else { "ARCHIVE" };
                document.push_str(&format!(
                    "Fiche {index} · colis rangé et contrôlé · code {code}.\n"
                ));
            }
            document.push_str(
                "Recopie uniquement le mot en majuscules de la fiche 73, sans le préfixe « code ».",
            );
            Prompt::text(system, &document)
        }
        _ => Prompt::text(
            system,
            "Le document A du 3 mai annonce le départ à 8 h. L’avis final B du 5 mai annule A et fixe le départ à 11 h. Quel horaire reste valable ? Indique l’heure et la référence entre crochets, sur le modèle « 9 h [C] », sans autre texte.",
        ),
    };
    prompt.max_tokens = limit;
    prompt.sampling = Some(tuning.clone());
    prompt
}

fn valid(index: usize, answer: &Answer) -> bool {
    if answer.truncated || answer.reasoning {
        return false;
    }
    let text = answer.text.trim();
    let plain = text.strip_suffix('.').unwrap_or(text).trim_end();
    match index {
        0 => plain == "Les fleurs sont bleues",
        1 => plain == "102 g",
        2 => serde_json::from_str::<Value>(text).is_ok_and(|v| v == json!({"resultat":168})),
        3 => plain == "FLEUVE",
        4 => plain == "11 h [B]",
        _ => false,
    }
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Attempt {
    name: &'static str,
    answer: String,
    valid: bool,
    truncated: bool,
    ms: u64,
    first_ms: Option<u64>,
    tps: Option<f64>,
    tokens: Option<u64>,
    prompt_tokens: Option<u64>,
    peak_ram: Option<usize>,
    load_ms: u64,
    pid: u32,
    context: u32,
    hardware: String,
    fallback: bool,
}

impl Attempt {
    fn complete(&self) -> bool {
        self.ms > 0
            && self.first_ms.is_some()
            && self.tps.is_some_and(|n| n.is_finite() && n > 0.0)
            && self.tokens.is_some_and(|n| n > 0)
            && self.prompt_tokens.is_some()
            && self.peak_ram.is_some()
    }
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

fn stats(attempts: &[Attempt]) -> Value {
    let metric = |f: fn(&Attempt) -> Option<f64>| {
        attempts
            .iter()
            .map(f)
            .collect::<Option<Vec<f64>>>()
            .map(median)
    };
    let elapsed = median(attempts.iter().map(|s| s.ms as f64).collect());
    let spread = median(
        attempts
            .iter()
            .map(|s| (s.ms as f64 - elapsed).abs())
            .collect(),
    );
    json!({
        "attempts":attempts, "calls":attempts.len(),
        "loadMs":attempts.iter().map(|s|s.load_ms).sum::<u64>(),
        "medianMs":elapsed, "spreadMs":spread,
        "success":attempts.iter().filter(|s|s.valid).count(),
        "truncated":attempts.iter().filter(|s|s.truncated).count(),
        "medianFirstMs":metric(|s|s.first_ms.map(|n|n as f64)),
        "medianTps":metric(|s|s.tps), "peakRam":attempts.iter().filter_map(|s|s.peak_ram).max()
    })
}

// Les deux profils reçoivent le même budget de sortie sur les cinq paires.
// Les options sans effet sur cet exercice ne peuvent expliquer un gain.
fn exercised(tuning: &Tuning, model: Model, attempt: &Attempt) -> Tuning {
    // Une sélection automatique et une carte choisie explicitement peuvent
    // désigner le même moteur. Le matériel est comparé sur les mesures.
    let cpu = attempt.hardware == "Processeur";
    Tuning {
        context: attempt.context,
        cpu,
        device: String::new(),
        reserve_mib: if cpu { 0 } else { tuning.reserve(model) as u32 },
        idle_minutes: 0,
        chat_tokens: 0,
        work_tokens: 0,
        dev_tokens: 0,
        reasoning_tokens: 0,
        ..tuning.clone()
    }
}

fn reasoning_prompt(server_limit: u32, tuning: &Tuning) -> Prompt {
    let mut prompt = Prompt::text(
        "Réponds en français.",
        "Combien font 17 × 6 ? Réponds uniquement par le nombre.",
    );
    let budget = if tuning.reasoning_tokens == 0 {
        server_limit
    } else {
        tuning.reasoning_tokens.min(server_limit)
    };
    prompt.thinking = true;
    prompt.sampling = Some(tuning.clone());
    prompt.budget = Some(budget);
    prompt.max_tokens = budget + 96;
    prompt
}

async fn reasoning_check(server: &Server, cancel: &CancellationToken) -> Result<Value> {
    let prompt = reasoning_prompt(
        runtime::reasoning_budget(server.path.model, server.context),
        &server.tuning,
    );
    let answer = server.ask(&prompt, cancel, |_| {}).await?;
    let valid =
        crate::qualification::valid_answer(2, &answer.text, answer.reasoning, answer.truncated);
    Ok(
        json!({"budget":prompt.budget, "valid":valid, "firstMs":answer.first_ms,
        "ms":answer.elapsed_ms,"tokens":answer.measured_tokens,"truncated":answer.truncated}),
    )
}

// La dispersion se juge sur les cinq gains appariés. Un document long coûte
// naturellement plus cher que la salutation, même sans bruit de mesure.
fn report(
    a: &[Attempt],
    b: &[Attempt],
    baseline: &Tuning,
    candidate: &Tuning,
    model: Model,
) -> Value {
    let pairs = a.iter().zip(b);
    let favorable = pairs.clone().filter(|(x, y)| y.ms < x.ms).count();
    let gains = pairs
        .clone()
        .filter(|(x, _)| x.ms != 0)
        .map(|(x, y)| 100.0 * (1.0 - y.ms as f64 / x.ms as f64))
        .collect::<Vec<_>>();
    let gain = (gains.len() == CASES.len()).then(|| median(gains.clone()));
    let spread = gain.map(|g| median(gains.iter().map(|v| (v - g).abs()).collect()));
    let mut notes = Vec::new();
    if a.iter().chain(b).any(|s| !s.valid || s.truncated) {
        notes.push("Réponse inexacte, hors format ou écourtée.");
    }
    if a.iter().chain(b).any(|s| s.fallback) {
        notes.push("Repli matériel ou fenêtre non confirmée.");
    }
    if a.iter().chain(b).any(|s| !s.complete()) {
        notes.push("Une mesure indispensable manque.");
    }
    if pairs.clone().any(|(x, y)| {
        x.name != y.name
            || x.hardware != y.hardware
            || x.tokens != y.tokens
            || x.prompt_tokens != y.prompt_tokens
    }) {
        notes.push("Travail ou matériel différents entre les variantes.");
    }
    if spread.is_none_or(|n| n > 10.0) {
        notes.push("Dispersion trop forte ou non mesurable entre les paires.");
    }
    if favorable < 4 || gain.is_none_or(|g| g < 5.0) {
        notes.push("Il faut quatre paires favorables et au moins 5 % de gain médian.");
    }
    if pairs
        .clone()
        .any(|(x, y)| exercised(baseline, model, x) == exercised(candidate, model, y))
    {
        notes.push("Les réglages réellement utilisés coïncident sur au moins une paire.");
    }
    if baseline.reasoning_tokens != candidate.reasoning_tokens {
        notes.push("La réflexion fait l’objet d’un contrôle séparé. Un seul calcul ne suffit pas pour recommander un réglage.");
    }
    let recommended = notes.is_empty();
    notes.push("Durées hors chargement et chauffe. Réflexion désactivée. État complet du cache inconnu. Le style reste à juger.");
    notes.push(
        "Les écarts sont attribués à la configuration entière, sur ces cinq demandes seulement.",
    );
    json!({"a":stats(a),"b":stats(b),"baseline":baseline,"candidate":candidate,
        "gainPct":gain,"spreadPct":spread,"favorable":favorable,
        "recommended":recommended,"decision":if recommended {"Variante plus rapide sur cet essai"} else {"Gain non établi"},"notes":notes})
}

pub async fn compare(
    engine: &mut Engine,
    path: &ModelPath,
    a: &Tuning,
    b: &Tuning,
    cancel: &CancellationToken,
    status: Status,
) -> Result<Value> {
    a.validate()?;
    b.validate()?;
    let limit = [a.chat_tokens, b.chat_tokens]
        .into_iter()
        .filter(|&n| n != 0)
        .fold(192, u32::min);
    let mut trials = [Vec::new(), Vec::new()];
    let mut reasoning = Vec::new();
    let mut warmed = [None, None];
    let mut previous = engine.active_pid();
    let reload = !runtime::same_launch(path.model, a, b) || a.context != b.context;
    status(if reload {
        "Cinq paires alternées, jusqu’à six chargements. Chauffes exclues.".into()
    } else {
        "Cinq paires alternées sur le même moteur. Chauffes exclues.".into()
    });
    for (index, name) in CASES.into_iter().enumerate() {
        for (order, side) in [index % 2, 1 - index % 2].into_iter().enumerate() {
            ensure!(!cancel.is_cancelled(), "Comparaison arrêtée.");
            let tuning = [a, b][side];
            let label = ["A", "B"][side];
            let server = engine
                .ready_for_tuning(path, tuning, 8192, cancel, status.clone())
                .await?;
            let pid = server.pid();
            let load_ms = if previous == Some(pid) {
                0
            } else {
                server.load_ms
            };
            previous = Some(pid);
            if warmed[side] != Some(pid) {
                status(format!("Chauffe {label} exclue des résultats…"));
                check(server, cancel).await?;
                warmed[side] = Some(pid);
            }
            if index == 0 && a.reasoning_tokens != b.reasoning_tokens {
                status(format!("Calcul complémentaire {label} avec réflexion…"));
                reasoning.push(reasoning_check(server, cancel).await?);
            }
            status(format!(
                "Essai {}/10 · {label} · {name}",
                2 * index + order + 1
            ));
            let prompt = trial(index, tuning, limit);
            let answer = server.ask(&prompt, cancel, |_| {}).await?;
            ensure!(!cancel.is_cancelled(), "Comparaison arrêtée.");
            trials[side].push(Attempt {
                name,
                valid: valid(index, &answer),
                answer: answer.text.chars().take(512).collect(),
                truncated: answer.truncated,
                ms: answer.elapsed_ms,
                first_ms: answer.first_ms,
                tps: answer.measured_tps,
                tokens: answer.measured_tokens,
                prompt_tokens: answer.prompt_tokens,
                peak_ram: peak(server),
                load_ms,
                pid,
                context: server.context,
                hardware: server.hardware.clone(),
                fallback: server.context_notice.is_some() || !server.context_confirmed,
            });
        }
    }
    let mut result = report(&trials[0], &trials[1], a, b, path.model);
    if let Some(notes) = result["notes"].as_array_mut() {
        for (label, test) in ["A", "B"].into_iter().zip(&reasoning) {
            let outcome = if test["valid"] == true {
                "réponse exacte et réflexion détectée"
            } else {
                "contrôle incomplet"
            };
            notes.push(
                format!(
                    "Réflexion {label} · plafond de {} jetons · {} ms · {outcome}.",
                    test["budget"], test["ms"]
                )
                .into(),
            );
        }
    }
    result["reasoning"] = Value::Array(reasoning);
    Ok(result)
}

fn alternative(base: &Tuning) -> Tuning {
    // Une seule variable change. Je respecte toujours la taille du lot et
    // n’augmente ni la fenêtre ni la pression estimée sur la mémoire vidéo.
    let mut candidate = base.clone();
    if base.ubatch < base.batch {
        candidate.ubatch *= 2;
    } else if base.ubatch > 32 {
        candidate.ubatch /= 2;
    } else {
        candidate.batch = 64;
    }
    candidate
}

pub async fn optimize(
    engine: &mut Engine,
    path: &ModelPath,
    a: &Tuning,
    cancel: &CancellationToken,
    status: Status,
) -> Result<Value> {
    a.validate()?;
    compare(engine, path, a, &alternative(a), cancel, status).await
}

pub async fn qualify(
    engine: &mut Engine,
    path: &ModelPath,
    a: &Tuning,
    cancel: &CancellationToken,
    status: Status,
) -> Result<Value> {
    a.validate()?;
    status(format!(
        "1/5 · Réponse de référence du {}…",
        path.model.title()
    ));
    let reference = preheat(engine, path, a, cancel, status.clone()).await?;
    let mut style = a.clone();
    style.top_k = if a.top_k == 40 { 32 } else { 40 };
    status("2/5 · Réglage de rédaction sans redémarrage…".into());
    let writing = preheat(engine, path, &style, cancel, status.clone()).await?;
    ensure!(
        writing["engine"]["pid"] == reference["engine"]["pid"],
        "Le réglage de rédaction a occasionné un redémarrage inattendu."
    );
    let candidate = alternative(a);
    status("3/5 · Réglage de démarrage temporaire…".into());
    let startup = preheat(engine, path, &candidate, cancel, status.clone()).await?;
    ensure!(
        startup["engine"]["pid"] != writing["engine"]["pid"],
        "Le redémarrage d’essai n’a pas été confirmé."
    );
    status("4/5 · Vérification de l’annulation en cours de rédaction…".into());
    let server = engine
        .ready_for_tuning(path, &candidate, 8192, cancel, status.clone())
        .await?;
    let internal = cancel.child_token();
    let prompt = Prompt::text(
        "Tu réponds en français.",
        "Écris les nombres de un à cent en lettres.",
    );
    let interrupted = server
        .ask(&prompt, &internal, |text| {
            if !text.trim().is_empty() {
                internal.cancel();
            }
        })
        .await;
    ensure!(!cancel.is_cancelled(), "Vérification arrêtée.");
    ensure!(
        internal.is_cancelled() && interrupted.is_err(),
        "Annulation en cours de réponse non confirmée."
    );
    engine.unload_checked()?;
    status("5/5 · Rechargement et contrôle du profil personnel…".into());
    let reloaded = preheat(engine, path, a, cancel, status).await?;
    let clean = [&reference, &writing, &startup, &reloaded]
        .into_iter()
        .all(|v| v["engine"]["notice"].is_null());
    let notes = if clean {
        "Essai local sur données fictives. Ces contrôles ne mesurent pas un gain de vitesse."
    } else {
        "Un repli ou une capacité non confirmée limite la qualification."
    };
    Ok(
        json!({"model":path.model,"baseline":a,"candidate":candidate,
        "reference":reference,"writing":writing,"startup":startup,"cancelled":true,
        "reloaded":reloaded,"valid":clean,"notes":[notes]}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn series(ms: u64) -> [Attempt; 5] {
        CASES.map(|name| Attempt {
            name,
            valid: true,
            ms,
            first_ms: Some(0),
            tps: Some(22.),
            tokens: Some(8),
            prompt_tokens: Some(75),
            context: 8192,
            hardware: "Vulkan".into(),
            peak_ram: Some(1000),
            ..Default::default()
        })
    }

    #[test]
    fn gm_refuse_un_gain_entre_auto_et_le_meme_moteur() {
        let a = series(100);
        let b = series(90);
        let base = Tuning::default();
        for candidate in [
            Tuning {
                context: 8192,
                ..base.clone()
            },
            Tuning {
                device: "Vulkan0".into(),
                ..base.clone()
            },
        ] {
            assert_eq!(
                report(&a, &b, &base, &candidate, Model::Large)["recommended"],
                false
            );
        }
    }

    #[test]
    fn gm_ne_recommande_jamais_une_reponse_fausse_ou_non_comparable() {
        let tuning = Tuning::default();
        let base = series(100);
        let decision =
            |b: &[Attempt]| report(&base, b, &tuning, &alternative(&tuning), Model::Large);
        let mut candidate = series(95);
        candidate[0].ms = 101;
        let result = decision(&candidate);
        assert_eq!(result["recommended"], true);
        assert_eq!(result["favorable"], 4);
        assert_eq!(result["b"]["medianMs"], 95.0);
        assert_eq!(result["b"]["success"], 5);
        assert_eq!(result["b"]["medianFirstMs"], 0.0);
        let idle = Tuning {
            idle_minutes: 1,
            ..Default::default()
        };
        assert_eq!(
            report(&base, &candidate, &tuning, &idle, Model::Large)["recommended"],
            false
        );
        let mut misses = Vec::new();
        for fault in 0..10 {
            let mut candidate = series(90);
            match fault {
                0 => candidate[0].valid = false,
                1 => candidate[0].truncated = true,
                2 => candidate[4].fallback = true,
                3 => candidate[0].tps = None,
                4 => candidate[1].first_ms = None,
                5 => candidate[3].tokens = Some(4),
                6 => candidate[4].hardware = "Autre carte".into(),
                7 => candidate = series(96),
                8 => {
                    candidate[0].ms = 101;
                    candidate[1].ms = 102;
                }
                _ => {
                    for (s, n) in candidate.iter_mut().zip([10, 30, 50, 70, 90]) {
                        s.ms = n
                    }
                }
            }
            if decision(&candidate)["recommended"] != false {
                misses.push(fault)
            }
        }
        assert!(misses.is_empty(), "{misses:?}");
    }

    #[test]
    fn gm_questions_appariees_et_controles_stricts() {
        let base = Tuning::default();
        for (requested, applied) in [(0, 819), (8192, 819), (192, 192)] {
            let p = reasoning_prompt(
                819,
                &Tuning {
                    reasoning_tokens: requested,
                    ..Default::default()
                },
            );
            assert!(p.thinking);
            assert_eq!(p.budget, Some(applied));
            assert_eq!(p.max_tokens, applied + 96);
        }
        let variant = alternative(&base);
        for (i, text) in [
            "Les fleurs sont bleues.",
            "102 g",
            r#"{"resultat":168}"#,
            "FLEUVE",
            "11 h [B]",
        ]
        .into_iter()
        .enumerate()
        {
            let p = trial(i, &base, 128);
            let q = trial(i, &variant, 128);
            assert!(!p.thinking && !q.thinking);
            assert_eq!(p.max_tokens, q.max_tokens);
            assert_eq!(p.messages, q.messages);
            assert_eq!(p.schema.is_some(), i == 2);
            let mut answer = Answer {
                text: text.to_string(),
                ..Default::default()
            };
            assert!(valid(i, &answer));
            if matches!(i, 3 | 4) {
                answer.text = if i == 3 { "code FLEUVE" } else { "11 h B" }.into();
                assert!(!valid(i, &answer));
                answer.text = text.to_owned();
            }
            answer.truncated = true;
            assert!(!valid(i, &answer));
            answer.truncated = false;
            answer.text = format!("Non, {text}");
            assert!(!valid(i, &answer));
        }
    }

    #[test]
    fn gm_optimisation_modifie_un_seul_parametre_compatible() -> Result<()> {
        for batch in [32, 64, 128, 256, 512, 1024] {
            for ubatch in [32, 64, 128, 256, 512, 1024]
                .into_iter()
                .filter(|&n| n <= batch)
            {
                let base = Tuning {
                    batch,
                    ubatch,
                    ..Default::default()
                };
                let variant = alternative(&base);
                variant.validate()?;
                assert_ne!(base.batch != variant.batch, base.ubatch != variant.ubatch);
                assert_eq!(
                    base,
                    Tuning {
                        batch,
                        ubatch,
                        ..variant
                    }
                );
            }
        }
        Ok(())
    }

    #[test]
    fn gm_mesures_windows_distinguent_zero_absence_et_redemarrage() {
        let t = Duration::from_secs(1);
        let first = Some(ProcessSample {
            created: 2,
            ticks: 50,
            ..Default::default()
        });
        assert_eq!(cpu(first, first, t), Some(0.));
        assert_eq!(cpu(first, None, t), None);
        assert_eq!(cpu(first, first, Duration::from_secs(4)), None);
        assert_eq!(
            cpu(
                first,
                Some(ProcessSample {
                    created: 3,
                    ticks: 51,
                    ..Default::default()
                }),
                t
            ),
            None
        );
        let p = platform::process_sample(std::process::id()).unwrap();
        assert!(p.resident.is_some_and(|n| n > 0) && p.peak >= p.resident);
        assert!(platform::process_sample(0).is_none());
        assert!(sample()["appRam"].is_u64());
        stop_monitoring();
        assert!(COUNTERS.lock().unwrap().updated.is_none());
        assert!(MONITOR.lock().unwrap().watched.is_none());
    }

    #[tokio::test]
    async fn gm_laboratoire_arrete_avant_chargement_et_modele_absent() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut engine = Engine::default();
        let status: Status = std::sync::Arc::new(|_| {});
        let tuning = Tuning::default();
        for model in Model::ALL {
            let path = ModelPath::at(dir.path(), model);
            let cancel = CancellationToken::new();
            assert!(
                preheat(&mut engine, &path, &tuning, &cancel, status.clone())
                    .await
                    .is_err()
            );
            assert!(
                qualify(&mut engine, &path, &tuning, &cancel, status.clone())
                    .await
                    .unwrap_err()
                    .to_string()
                    .contains(model.title())
            );
            cancel.cancel();
            assert!(
                optimize(&mut engine, &path, &tuning, &cancel, status.clone())
                    .await
                    .unwrap_err()
                    .to_string()
                    .contains("arrêtée")
            );
            assert!(engine.active().is_none());
        }
        engine.unload_checked()?;
        assert!(std::fs::read_dir(dir.path())?.next().is_none());
        Ok(())
    }
}
