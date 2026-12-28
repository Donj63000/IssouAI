//! Moteur texte privé. Je garde au plus une instance et une génération simultanée.
use crate::{
    model::{ContextInfo, Model, ModelPath},
    platform,
    preferences::{AUTO_CONTEXT, CONTEXTS, Tuning, valid_context},
};
use anyhow::{Context, Result, bail, ensure};
use futures_util::StreamExt;
use serde_json::{Value, json};
use std::os::windows::{
    io::{AsHandle, AsRawHandle, OwnedHandle},
    process::CommandExt,
};
use std::{
    net::{Ipv4Addr, TcpListener},
    process::{Child, Command, Stdio},
    sync::Arc,
    time::{Duration, Instant},
};
use tokio_util::sync::CancellationToken;
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

pub type Status = Arc<dyn Fn(String) + Send + Sync>;
#[derive(Clone, Debug, serde::Serialize)]
pub struct Card {
    pub device: String,
    pub name: String,
    pub free: u64,
    pub total: u64,
}
fn dedicated(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    ["nvidia", "radeon rx", "intel arc a", "intel arc b"]
        .iter()
        .any(|key| name.contains(key))
}

fn parse_cards(list: &str) -> Vec<Card> {
    list.lines()
        .filter_map(|line| {
            let (id, detail) = line.trim().split_once(": ")?;
            id.strip_prefix("Vulkan")?.parse::<u8>().ok()?;
            let (name, memory) = detail.rsplit_once(" (")?;
            let nums = memory
                .split_whitespace()
                .filter_map(|s| s.parse::<u64>().ok())
                .collect::<Vec<_>>();
            Some(Card {
                device: id.into(),
                name: name.into(),
                total: *nums.first()?,
                free: *nums.get(1)?,
            })
        })
        .collect()
}

fn select_card(cards: Vec<Card>, device: &str) -> Option<Card> {
    cards
        .into_iter()
        .filter(|card| device.is_empty() || card.device == device)
        .max_by_key(|card| (dedicated(&card.name), card.free, card.total))
}

pub fn best_card(list: &str) -> Option<Card> {
    select_card(parse_cards(list), "")
}

// Je réserve de la place à la réponse visible. Une longue réflexion ne doit
// pas épuiser la fenêtre entière quand l'utilisateur active le raisonnement.
pub(crate) fn reasoning_budget(model: Model, context: u32) -> u32 {
    (context / 5).min(match model {
        Model::Small | Model::Light => (context / 10).clamp(896, 8192),
        Model::Large => (context / 6).clamp(1792, 12_288),
    })
}

const MIB: u64 = 1024 * 1024;
const FREE_AFTER_LOAD_MIB: u64 = 768;
fn usable_vram(reserve: u64, card: Option<&Card>) -> u64 {
    card.filter(|card| dedicated(&card.name))
        .map_or(0, |card| card.free.min(card.total).saturating_sub(reserve))
}

// Quand le 9B tient sur la carte mais pas en RAM disponible, je charge les
// tenseurs par blocs. Le mappage de tout le fichier provoquait des relectures
// au point de dépasser le délai de démarrage sur un portable de 16 Go.
fn stream_weights(model: Model, card: Option<&Card>, reserve: u64, ram: u64) -> bool {
    model == Model::Small
        && ram < model.asset().size + 1024 * MIB
        && usable_vram(reserve, card) >= model.asset().size.div_ceil(MIB)
}

fn cache_mib(info: ContextInfo, tokens: u32) -> u64 {
    info.cache_bytes_per_token
        .unwrap_or(256 * 1024)
        .saturating_mul(u64::from(tokens))
        .div_ceil(MIB)
}

// Je ne compte comme marge vidéo que le solde de la détection initiale après
// déduction des poids, du cache déjà alloué et de la réserve du pilote.
#[derive(Clone, Copy, Default)]
struct WarmCapacity {
    info: ContextInfo,
    gpu_spare: u64,
}
impl WarmCapacity {
    fn new(
        model: Model,
        info: ContextInfo,
        active: u32,
        card: Option<&Card>,
        reserve: u64,
    ) -> Self {
        let gpu_spare = usable_vram(reserve, card)
            .saturating_sub(model.asset().size.div_ceil(MIB))
            .saturating_sub(cache_mib(info, active));
        Self { info, gpu_spare }
    }

    fn limit(self, active: u32, requested: u32, free_ram: u64) -> u32 {
        let budget = free_ram
            .saturating_sub(FREE_AFTER_LOAD_MIB)
            .saturating_add(self.gpu_spare);
        let limit = requested.min(self.info.limit.unwrap_or(16_384));
        CONTEXTS
            .into_iter()
            .rev()
            .find(|&n| {
                n > active
                    && n <= limit
                    && free_ram >= FREE_AFTER_LOAD_MIB
                    && cache_mib(self.info, n - active) <= budget
            })
            .unwrap_or(active)
    }
}

// Je ne compte pas deux fois la mémoire partagée d’un circuit intégré.
// Le cache de clés et valeurs grandit avec la fenêtre, contrairement au poids
// du fichier et à la marge conservée pour les autres allocations du moteur.
fn feasible_contexts(
    model: Model,
    info: ContextInfo,
    target: u32,
    ram_mib: u64,
    card: Option<&Card>,
    reserve: u64,
) -> Vec<u32> {
    let available = ram_mib.saturating_add(usable_vram(reserve, card));
    let limit = target.min(info.limit.unwrap_or(16_384));
    CONTEXTS
        .into_iter()
        .rev()
        .filter(|&n| n <= limit)
        .filter(|&n| {
            let cache_mib = cache_mib(info, n);
            // Sur les grandes fenêtres je garde aussi une marge pour
            // l’alignement des tampons et la préparation du premier passage.
            let reserve = 1300 + cache_mib.saturating_sub(1024) / 8;
            ram_mib >= 1024 && available >= model.asset().size.div_ceil(MIB) + reserve + cache_mib
        })
        .collect()
}

// Avant le transfert je n’ai pas encore l’en-tête GGUF. J’applique donc
// l’estimation de secours du moteur au plus petit palier de calibration.
pub(crate) fn can_install(model: Model, free_bytes: u64, card: Option<&Card>) -> bool {
    !feasible_contexts(
        model,
        ContextInfo::default(),
        CONTEXTS[0],
        free_bytes / MIB,
        card,
        Tuning::default().reserve(model),
    )
    .is_empty()
}

fn reported_context(props: &Value) -> Option<u32> {
    ["/default_generation_settings/n_ctx", "/n_ctx"]
        .into_iter()
        .filter_map(|path| u32::try_from(props.pointer(path)?.as_u64()?).ok())
        .find(|&n| n > 0)
}

fn context_notice(
    target: u32,
    actual: u32,
    confirmed: bool,
    reason: Option<&str>,
    cpu_fallback: bool,
) -> Option<String> {
    let mut notes = Vec::new();
    if actual < target {
        let detail = reason.unwrap_or("taille limitée par le moteur");
        let state = if confirmed {
            "obtenus"
        } else {
            "configurés, capacité non confirmée"
        };
        notes.push(format!(
            "Contexte réduit · {target} jetons demandés, {actual} {state} ({detail})."
        ));
    } else if !confirmed {
        notes.push(format!(
            "Fenêtre configurée à {actual} jetons. Capacité non confirmée par le moteur."
        ));
    }
    if cpu_fallback {
        notes.push("Vulkan indisponible, moteur chargé sur le processeur.".into());
    }
    (!notes.is_empty()).then(|| notes.join(" "))
}

// Seul un arrêt du processus au chargement peut justifier un autre essai.
// Une erreur d’accès, d’intégrité ou de protocole doit remonter telle quelle.
#[derive(Debug)]
struct StartupExit(std::process::ExitStatus);
impl std::fmt::Display for StartupExit {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            out,
            "Le moteur local s’est arrêté au démarrage ({}). Vérifiez les bibliothèques et la mémoire disponible.",
            self.0
        )
    }
}
impl std::error::Error for StartupExit {}

pub fn command(mp: &ModelPath) -> Command {
    let mut cmd = Command::new(mp.engine.join("llama-server.exe"));
    cmd.current_dir(&mp.engine)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);
    for (name, _) in std::env::vars_os() {
        let n = name.to_string_lossy().to_ascii_uppercase();
        if [
            "LLAMA_",
            "GGML_",
            "HF_",
            "HUGGING_FACE_",
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "ALL_PROXY",
        ]
        .iter()
        .any(|p| n.starts_with(p))
        {
            cmd.env_remove(name);
        }
    }
    cmd
}

pub(crate) async fn devices(mp: &ModelPath) -> Result<Vec<Card>> {
    let mut cmd = tokio::process::Command::from(command(mp));
    cmd.arg("--list-devices")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let output = tokio::time::timeout(Duration::from_secs(12), cmd.output())
        .await
        .context("Détection Vulkan trop longue.")??;
    ensure!(
        output.status.success(),
        "Détection des cartes Vulkan impossible."
    );
    Ok(parse_cards(&format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )))
}

pub(crate) async fn detect(mp: &ModelPath) -> Option<Card> {
    select_card(devices(mp).await.ok()?, "")
}

pub(crate) fn same_launch(model: Model, a: &Tuning, b: &Tuning) -> bool {
    a.cpu == b.cpu
        && a.device == b.device
        && a.threads == b.threads
        && a.batch == b.batch
        && a.ubatch == b.ubatch
        && (a.cpu || a.reserve(model) == b.reserve(model))
}

fn launch_options(cmd: &mut Command, model: Model, tuning: &Tuning, card: Option<&Card>) {
    cmd.args([
        "-b",
        &tuning.batch.to_string(),
        "-ub",
        &tuning.ubatch.to_string(),
        "--fit-target",
        &tuning.reserve(model).to_string(),
        "-t",
        &tuning.threads.to_string(),
    ]);
    match card {
        Some(gpu) => cmd.args(["-dev", &gpu.device]),
        None => cmd.args(["-dev", "none", "-ngl", "0"]),
    };
}

#[derive(Default)]
pub struct Engine {
    server: Option<Server>,
}

pub struct Server {
    child: Child,
    _group: OwnedHandle,
    pub path: ModelPath,
    pub context: u32,
    pub requested_context: u32,
    pub context_confirmed: bool,
    pub context_notice: Option<String>,
    reduction_reason: Option<&'static str>,
    capacity: WarmCapacity,
    pub hardware: String,
    pub(crate) tuning: Tuning,
    pub(crate) card: Option<Card>,
    pub(crate) load_ms: u64,
    pub(crate) demand: u32,
    endpoint: String,
    key: String,
    client: reqwest::Client,
}
impl Drop for Server {
    fn drop(&mut self) {
        crate::gm_engine::forget(self.pid());
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Engine {
    pub fn unload_checked(&mut self) -> Result<()> {
        if let Some(server) = self.server.as_mut()
            && server.child.try_wait()?.is_none()
        {
            if let Err(e) = server.child.kill()
                && server.child.try_wait()?.is_none()
            {
                return Err(e).context("Impossible de libérer le moteur d’IssouAI.");
            }
            server
                .child
                .wait()
                .context("Arrêt du moteur non confirmé.")?;
        }
        self.unload();
        Ok(())
    }

    pub fn active(&mut self) -> Option<(ModelPath, Tuning, u32)> {
        if !self.loaded() {
            return None;
        }
        let s = self.server.as_ref()?;
        let demand = if s.tuning.context == AUTO_CONTEXT && CONTEXTS.contains(&s.context) {
            s.context
        } else {
            s.requested_context
        };
        Some((s.path.clone(), s.tuning.clone(), demand))
    }

    pub(crate) fn active_pid(&mut self) -> Option<u32> {
        self.loaded()
            .then(|| self.server.as_ref().map(Server::pid))
            .flatten()
    }

    pub async fn restore(
        &mut self,
        path: &ModelPath,
        tuning: &Tuning,
        demand: u32,
        cancel: &CancellationToken,
        status: Status,
    ) -> Result<&mut Server> {
        // Une demande Auto ordinaire accepte un moteur plus grand. Au retour
        // d’un essai je rends la mémoire supplémentaire de la variante, tout
        // en gardant le choix Auto et les replis si la RAM a changé.
        let target = if tuning.context == AUTO_CONTEXT {
            demand
        } else {
            tuning.context
        };
        self.prepare(
            path,
            ContextRequest::Manual(target),
            demand,
            tuning,
            cancel,
            status,
        )
        .await
    }

    pub fn unload(&mut self) {
        self.server = None
    }
    pub fn loaded(&mut self) -> bool {
        self.server
            .as_mut()
            .is_some_and(|s| matches!(s.child.try_wait(), Ok(None)))
    }

    pub async fn ready(
        &mut self,
        path: &ModelPath,
        context: u32,
        cpu: bool,
        cancel: &CancellationToken,
        status: Status,
    ) -> Result<&mut Server> {
        // L’installateur effectue sa propre calibration à 8 192 puis 4 096.
        // Je ne valide jamais à sa place un autre palier que celui qu’il teste.
        let target = if context == AUTO_CONTEXT {
            8192
        } else {
            context
        };
        let tuning = Tuning {
            context,
            cpu,
            ..Default::default()
        };
        self.prepare(
            path,
            ContextRequest::Exact(target),
            target,
            &tuning,
            cancel,
            status,
        )
        .await
    }

    pub async fn ready_for(
        &mut self,
        path: &ModelPath,
        context: u32,
        demand: u32,
        cpu: bool,
        cancel: &CancellationToken,
        status: Status,
    ) -> Result<&mut Server> {
        let tuning = Tuning {
            context,
            cpu,
            ..Default::default()
        };
        self.ready_for_tuning(path, &tuning, demand, cancel, status)
            .await
    }

    pub async fn ready_for_tuning(
        &mut self,
        path: &ModelPath,
        tuning: &Tuning,
        demand: u32,
        cancel: &CancellationToken,
        status: Status,
    ) -> Result<&mut Server> {
        let request = if tuning.context == AUTO_CONTEXT {
            ContextRequest::Auto(demand)
        } else {
            ContextRequest::Manual(tuning.context)
        };
        self.prepare(path, request, demand, tuning, cancel, status)
            .await
    }

    async fn prepare(
        &mut self,
        path: &ModelPath,
        request: ContextRequest,
        demand: u32,
        tuning: &Tuning,
        cancel: &CancellationToken,
        status: Status,
    ) -> Result<&mut Server> {
        let target = request.target();
        ensure!(
            target != AUTO_CONTEXT && valid_context(target),
            "Palier de contexte inconnu."
        );
        ensure!(!cancel.is_cancelled(), "Démarrage interrompu.");
        tuning.validate()?;
        ensure!(
            tuning.threads == 6 || tuning.threads <= platform::max_threads(),
            "Ce PC ne propose que {} fils CPU.",
            platform::max_threads()
        );
        let mut limit = target;
        let mut kept_reason = None;
        let reuse = if self.loaded()
            && let Some(s) = self.server.as_ref().filter(|s| &s.path == path)
            && same_launch(path.model, &s.tuning, tuning)
        {
            if request.reusable(s.requested_context, s.context) {
                true
            } else if target > s.context && !matches!(request, ContextRequest::Exact(_)) {
                // Avant de perdre un moteur fonctionnel, je vérifie le seul
                // supplément de mémoire du prochain palier. Le chargement
                // conserve tous ses contrôles, même si ce premier filtre passe.
                limit = s
                    .capacity
                    .limit(s.context, target, platform::available_memory()? / MIB);
                if limit == s.context {
                    kept_reason = Some(match s.capacity.info.limit {
                        None => "capacité du modèle inconnue",
                        Some(n) if n < target => "limite du modèle",
                        _ => "mémoire insuffisante pour agrandir la fenêtre active",
                    });
                }
                limit == s.context
            } else {
                false
            }
        } else {
            false
        };
        if !reuse {
            let started = Instant::now();
            ensure!(
                path.present(),
                "{} est absent ou incomplet. Vérifiez le dossier du moteur et le fichier du modèle.",
                path.model.title()
            );
            self.unload_checked()?;
            ensure!(
                !platform::engine_running(),
                "Un moteur llama.cpp est déjà actif. Pour ne pas saturer la mémoire, libérez-le depuis son application avant de réessayer."
            );
            status("Contrôle du modèle local…".into());
            let (p, c, s) = (path.clone(), cancel.clone(), status.clone());
            let info = tokio::task::spawn_blocking(move || {
                p.verify(&c, |done, total| {
                    if done == total || done % (512 * 1024 * 1024) == 0 {
                        s(format!("Vérification du modèle · {} %", done * 100 / total))
                    }
                })?;
                p.context_info()
            })
            .await??;
            ensure!(!cancel.is_cancelled(), "Démarrage interrompu.");
            let card = if tuning.cpu {
                None
            } else {
                let cards = tokio::select! {
                    _ = cancel.cancelled() => bail!("Démarrage interrompu."),
                    result = devices(path) => result.unwrap_or_default(),
                };
                let picked = select_card(cards, &tuning.device);
                if picked.is_none() && !tuning.device.is_empty() {
                    status(format!(
                        "{} indisponible. Essai sur le processeur, choix conservé.",
                        tuning.device
                    ));
                }
                picked
            };
            let plan = LoadPlan {
                model: path.model,
                request,
                limit,
                info,
                card: card.as_ref(),
                reserve: tuning.reserve(path.model),
            };
            let mut server = plan
                .load(
                    cancel,
                    &status,
                    || Ok(platform::available_memory()? / MIB),
                    |size, device| Server::start(path, size, device, tuning, status.clone()),
                )
                .await?;
            server.load_ms = started.elapsed().as_millis() as u64;
            self.server = Some(server)
        }
        let server = self
            .server
            .as_mut()
            .context("Le moteur n’est pas chargé.")?;
        ensure!(
            !matches!(request, ContextRequest::Exact(_)) || server.context == target,
            "La fenêtre demandée n’a pas été obtenue."
        );
        // Une fenêtre gardée chaude après un repli manuel peut suffire à la
        // demande automatique suivante. Je n’affiche que l’avis du tour actuel.
        server.tuning.clone_from(tuning);
        server.demand = demand;
        if matches!(request, ContextRequest::Exact(_)) {
            server.requested_context = target;
        }
        server.context_notice = context_notice(
            target,
            server.context,
            server.context_confirmed,
            kept_reason.or(server.reduction_reason),
            !tuning.cpu && server.hardware == "Processeur",
        );
        if let Some(notice) = &server.context_notice {
            status(notice.clone())
        }
        // Le passage de relais après installation emprunte aussi ce chemin,
        // avant toute question de l’utilisateur.
        crate::gm_engine::publish(server);
        Ok(server)
    }
}

struct LoadPlan<'a> {
    model: Model,
    request: ContextRequest,
    limit: u32,
    info: ContextInfo,
    card: Option<&'a Card>,
    reserve: u64,
}

impl<'a> LoadPlan<'a> {
    async fn load<F: Future<Output = Result<Server>>>(
        self,
        cancel: &CancellationToken,
        status: &Status,
        mut available: impl FnMut() -> Result<u64>,
        mut start: impl FnMut(u32, Option<&'a Card>) -> F,
    ) -> Result<Server> {
        let Self {
            model,
            request,
            limit: maximum,
            info,
            card,
            reserve,
        } = self;
        let target = request.target();
        let mut failure = None;
        // Je privilégie une fenêtre réduite sur la carte déjà choisie avant
        // de tenter le processeur. Je vérifie la mémoire avant chaque essai.
        for device in card.into_iter().map(Some).chain(std::iter::once(None)) {
            // Passer sur le processeur ne libère aucune RAM sur le poste.
            // Je ne le tente qu’après un vrai échec de démarrage de Vulkan.
            if card.is_some() && device.is_none() && failure.is_none() {
                break;
            }
            // Le repli Vulkan ne réduit pas le premier essai CPU. Chaque
            // périphérique dispose de sa propre tentative à taille réduite.
            let mut limit = maximum;
            let mut retried = false;
            loop {
                ensure!(!cancel.is_cancelled(), "Démarrage interrompu.");
                let free = available()?;
                if card.is_some()
                    && device.is_none()
                    && free < model.asset().size.div_ceil(MIB) + 2400
                {
                    break;
                }
                let choices = feasible_contexts(model, info, limit, free, device, reserve);
                let Some(&size) = choices.first() else { break };
                if matches!(request, ContextRequest::Exact(_)) && size != target {
                    break;
                }
                if size != target {
                    status(format!(
                        "Contexte demandé de {target} jetons · essai à {size} jetons…"
                    ));
                }
                let result = tokio::select! {
                    _=cancel.cancelled()=>bail!("Démarrage interrompu."),
                    result=start(size, device)=>result,
                };
                match result {
                    Ok(mut server) => {
                        // Le pilote peut placer une partie des poids en RAM
                        // alors qu’une carte dédiée a été choisie. Je mesure la
                        // marge réelle avant de lancer une longue génération.
                        if size > 8192 && available()? < FREE_AFTER_LOAD_MIB {
                            ensure!(
                                !matches!(request, ContextRequest::Exact(_)),
                                "Mémoire disponible insuffisante après chargement de {size} jetons."
                            );
                            drop(server);
                            limit = size / 2;
                            status("Mémoire libre trop faible après chargement · réduction du contexte…".into());
                            continue;
                        }
                        server.requested_context = target;
                        server.capacity =
                            WarmCapacity::new(model, info, server.context, device, reserve);
                        if server.context < target {
                            server.reduction_reason = Some(if server.context < size {
                                "taille limitée par le moteur"
                            } else if retried {
                                "échec de chargement au palier supérieur"
                            } else if info.limit.is_none() {
                                "capacité du modèle inconnue"
                            } else if info.limit.is_some_and(|n| n < target) {
                                "limite du modèle"
                            } else {
                                "mémoire disponible insuffisante"
                            });
                        }
                        return Ok(server);
                    }
                    Err(e) if e.is::<StartupExit>() => {
                        // Une seconde tentative avec moins de mémoire suffit
                        // pour distinguer une surcharge d’un moteur défaillant.
                        failure = Some(e);
                        if retried
                            || size == CONTEXTS[0]
                            || matches!(request, ContextRequest::Exact(_))
                        {
                            break;
                        }
                        retried = true;
                        limit = size / 2;
                    }
                    Err(e) => return Err(e),
                }
            }
        }
        if let Some(e) = failure {
            return Err(e);
        }
        bail!(
            "Pas assez de mémoire libre ou de contexte pour {}. Fermez les applications lourdes puis réessayez.",
            model.title()
        )
    }
}

#[derive(Clone, Copy)]
enum ContextRequest {
    Exact(u32),
    Auto(u32),
    Manual(u32),
}
impl ContextRequest {
    fn target(self) -> u32 {
        match self {
            Self::Exact(n) | Self::Auto(n) | Self::Manual(n) => n,
        }
    }
    fn reusable(self, previous: u32, actual: u32) -> bool {
        match self {
            Self::Exact(n) => actual == n,
            Self::Auto(n) => actual >= n || previous == n,
            Self::Manual(n) => previous == n || actual == n,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Prompt {
    pub messages: Vec<Value>,
    pub thinking: bool,
    pub max_tokens: u32,
    pub schema: Option<Value>,
    pub temperature: f32,
    pub budget: Option<u32>,
    pub sampling: Option<crate::preferences::Tuning>,
}
impl Prompt {
    pub fn text(system: &str, user: &str) -> Self {
        Self {
            messages: vec![
                json!({"role":"system","content":system}),
                json!({"role":"user","content":user}),
            ],
            thinking: false,
            max_tokens: 1600,
            schema: None,
            temperature: 0.35,
            budget: None,
            sampling: None,
        }
    }
    pub fn structured(mut self, schema: Value, tokens: u32) -> Self {
        self.schema = Some(schema);
        self.thinking = false;
        self.temperature = 0.15;
        self.max_tokens = tokens;
        self
    }
    fn body(&self) -> Value {
        let mut obj = json!({
            "messages":self.messages,"stream":true,"stream_options":{"include_usage":true},"max_tokens":self.max_tokens,
            "temperature":self.temperature,"top_p":0.92,"repeat_penalty":1.08,
            "chat_template_kwargs":{"enable_thinking":self.thinking,"preserve_thinking":false},
            "reasoning_format":"deepseek"
        });
        if let Some(schema) = &self.schema {
            obj["response_format"] = json!({"type":"json_object","schema":schema})
        } else if let Some(params) = &self.sampling {
            obj["temperature"] = json!(params.temperature);
            obj["top_p"] = json!(params.top_p);
            obj["top_k"] = json!(params.top_k);
            obj["repeat_penalty"] = json!(params.repeat_penalty);
        }
        if self.thinking
            && let Some(n) = self.budget
        {
            obj["reasoning_budget_tokens"] = json!(n);
        }
        obj
    }
}
#[derive(Default, Debug)]
pub struct Answer {
    pub text: String,
    pub truncated: bool,
    pub reasoning: bool,
    pub tokens: u64,
    pub measured_tokens: Option<u64>,
    pub reasoning_tokens: Option<u64>,
    pub prompt_tokens: Option<u64>,
    pub per_second: f64,
    pub measured_tps: Option<f64>,
    pub first_ms: Option<u64>,
    pub elapsed_ms: u64,
}

// Le chronomètre reçoit les transitions, jamais le contenu de la réflexion.
// La garde se ferme aussi quand l'appel est abandonné en cours de génération.
struct ReasoningPhase<F: FnMut(bool)> {
    active: bool,
    notify: F,
}
impl<F: FnMut(bool)> ReasoningPhase<F> {
    fn new(notify: F) -> Self {
        Self {
            active: false,
            notify,
        }
    }

    fn set(&mut self, active: bool) {
        if self.active != active {
            self.active = active;
            (self.notify)(active);
        }
    }
}
impl<F: FnMut(bool)> Drop for ReasoningPhase<F> {
    fn drop(&mut self) {
        self.set(false);
    }
}

impl Server {
    // Estimation à froid du palier exact, après libération du moteur précédent.
    // La vérification avant chaque lancement reste nécessaire si la RAM varie.
    pub(crate) fn context_possible(
        path: &ModelPath,
        tuning: &Tuning,
        target: u32,
        card: Option<&Card>,
    ) -> Result<bool> {
        tuning.validate()?;
        let card =
            card.filter(|c| !tuning.cpu && (tuning.device.is_empty() || tuning.device == c.device));
        Ok(feasible_contexts(
            path.model,
            path.context_info()?,
            target,
            platform::available_memory()? / MIB,
            card,
            tuning.reserve(path.model),
        )
        .first()
            == Some(&target))
    }

    // Je recompte uniquement le texte public avec le vocabulaire du serveur
    // privé. Aucun jeton de contrôle ni texte de réflexion n’est ajouté.
    pub(crate) async fn visible_tokens(
        &self,
        text: &str,
        cancel: &CancellationToken,
    ) -> Option<u64> {
        if text.is_empty() {
            return Some(0);
        }
        let request = self
            .client
            .post(format!("{}/tokenize", self.endpoint))
            .bearer_auth(&self.key)
            .timeout(Duration::from_secs(3))
            .json(&json!({"content":text,"add_special":false,"parse_special":false}));
        tokio::select! {
            biased;
            _ = cancel.cancelled() => None,
            measured = async {
                let result = request.send().await.ok()?.error_for_status().ok()?.json::<Value>().await.ok()?;
                let tokens = result["tokens"].as_array()?;
                (!tokens.is_empty() && tokens.iter().all(Value::is_u64)).then_some(tokens.len() as u64)
            } => measured,
        }
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }
    pub fn peak_ram(&self) -> usize {
        use windows_sys::Win32::System::ProcessStatus::*;
        let mut data = PROCESS_MEMORY_COUNTERS::default();
        let size = std::mem::size_of_val(&data) as u32;
        data.cb = size;
        if unsafe { K32GetProcessMemoryInfo(self.child.as_raw_handle(), &mut data, size) } != 0 {
            data.PeakWorkingSetSize
        } else {
            0
        }
    }
    async fn start(
        mp: &ModelPath,
        ctx: u32,
        card: Option<&Card>,
        tuning: &Tuning,
        status: Status,
    ) -> Result<Self> {
        let name = card
            .map(|g| g.name.clone())
            .unwrap_or("Processeur".to_owned());
        status(format!("Chargement sur {name} · {ctx} jetons…"));
        let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = socket.local_addr()?.port();
        let key = platform::secret();
        let client = reqwest::Client::builder()
            .no_proxy()
            // Une compilation ou un test d'interface peut occuper l'intervalle
            // entre deux requêtes. Le serveur local peut avoir fermé le socket.
            .pool_max_idle_per_host(0)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(3))
            .read_timeout(Duration::from_secs(150))
            .build()?;
        let group = platform::job(None, None)?;
        let mut cmd = command(mp);
        cmd.env("LLAMA_API_KEY", &key)
            .arg("-m")
            .arg(&mp.weights)
            .args([
                "--host",
                "127.0.0.1",
                "--port",
                &port.to_string(),
                "--offline",
                "--no-webui",
                "--no-agent",
                "--no-slots",
                "--no-mmproj",
                "--reasoning",
                "auto",
                "--reasoning-format",
                "deepseek",
                "--reasoning-budget",
                &reasoning_budget(mp.model, ctx).to_string(),
                "--no-reasoning-preserve",
                "-np",
                "1",
                "-c",
                &ctx.to_string(),
                "--cache-ram",
                "0",
                "--no-warmup",
                "--log-disable",
            ]);
        launch_options(&mut cmd, mp.model, tuning, card);
        if stream_weights(
            mp.model,
            card,
            tuning.reserve(mp.model),
            platform::available_memory().unwrap_or(u64::MAX),
        ) {
            cmd.args(["--load-mode", "none"]);
        }
        drop(socket);
        let mut child = cmd.spawn().context("Lancement du moteur local")?;
        if let Err(e) = platform::attach(&group, child.as_handle()) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e);
        }
        let mut server = Self {
            child,
            _group: group,
            path: mp.clone(),
            context: ctx,
            requested_context: ctx,
            context_confirmed: false,
            context_notice: None,
            reduction_reason: None,
            capacity: WarmCapacity::default(),
            hardware: name,
            card: card.cloned(),
            tuning: tuning.clone(),
            load_ms: 0,
            demand: ctx,
            endpoint: format!("http://127.0.0.1:{port}"),
            key,
            client,
        };
        let started = Instant::now();
        loop {
            if let Some(exit) = server.child.try_wait()? {
                return Err(StartupExit(exit).into());
            }
            ensure!(
                started.elapsed() < Duration::from_secs(180),
                "Le moteur n’a pas démarré dans le délai prévu."
            );
            if let Ok(resp) = server
                .client
                .get(format!("{}/health", server.endpoint))
                .bearer_auth(&server.key)
                .timeout(Duration::from_secs(2))
                .send()
                .await
            {
                if resp.status().is_success() {
                    let unauthorized = server
                        .client
                        .get(format!("{}/v1/models", server.endpoint))
                        .send()
                        .await?;
                    ensure!(
                        unauthorized.status() == reqwest::StatusCode::UNAUTHORIZED,
                        "Le contrôle d’accès du moteur local a échoué."
                    );
                    break;
                }
            }
            tokio::time::sleep(Duration::from_millis(180)).await;
        }
        server.confirm_context().await?;
        status(format!(
            "{} · {} · {} jetons",
            mp.model.title(),
            server.hardware,
            server.context
        ));
        Ok(server)
    }

    async fn confirm_context(&mut self) -> Result<()> {
        if let Some(actual) = self.context_from_engine().await {
            ensure!(
                actual >= CONTEXTS[0],
                "Contexte du moteur insuffisant ({actual} jetons)."
            );
            self.context = actual.min(self.context);
            self.context_confirmed = true;
        }
        Ok(())
    }

    // Le paramètre -c indique une demande. Lorsque le moteur le permet,
    // je contrôle la fenêtre de son unique session avant d’y ajuster le texte.
    async fn context_from_engine(&self) -> Option<u32> {
        let response = self
            .client
            .get(format!("{}/props", self.endpoint))
            .bearer_auth(&self.key)
            .timeout(Duration::from_secs(3))
            .send()
            .await
            .ok()?
            .error_for_status()
            .ok()?;
        reported_context(&response.json::<Value>().await.ok()?)
    }

    pub async fn ask(
        &self,
        prompt: &Prompt,
        cancel: &CancellationToken,
        chunk: impl FnMut(&str) + Send,
    ) -> Result<Answer> {
        self.ask_observed(prompt, cancel, chunk, |_| {}).await
    }

    pub async fn ask_observed(
        &self,
        prompt: &Prompt,
        cancel: &CancellationToken,
        mut chunk: impl FnMut(&str) + Send,
        phase: impl FnMut(bool) + Send,
    ) -> Result<Answer> {
        let started = Instant::now();
        let mut measurement = crate::gm_engine::Measurement::begin(self.pid());
        let mut body = prompt.body();
        if prompt.thinking {
            let limit = reasoning_budget(self.path.model, self.context);
            let requested = prompt.budget.unwrap_or(limit);
            let custom = self.tuning.reasoning_tokens;
            let ceiling = if custom == 0 {
                limit
            } else {
                custom.min(limit)
            };
            // Je garde une place pour la réponse même lors d’un appel court.
            body["reasoning_budget_tokens"] = json!(
                requested
                    .min(ceiling)
                    .min(prompt.max_tokens.saturating_sub(1))
            );
        }
        let request = self
            .client
            .post(format!("{}/v1/chat/completions", self.endpoint))
            .bearer_auth(&self.key)
            .json(&body);
        let res = tokio::select! {_=cancel.cancelled()=>bail!("Génération arrêtée."),r=request.send()=>r.context("Moteur local injoignable")?};
        if !res.status().is_success() {
            let code = res.status();
            if code.as_u16() == 400 || code.as_u16() == 413 {
                bail!(
                    "Le moteur refuse cette demande. Essayez un texte plus court ou une fenêtre de contexte plus grande ({code})."
                )
            }
            bail!("Erreur du moteur local ({code}).")
        }
        let mut stream = res.bytes_stream();
        let mut answer = Answer::default();
        let mut phase = ReasoningPhase::new(phase);
        let mut pending = Vec::<u8>::new();
        loop {
            let bytes = tokio::select! {_=cancel.cancelled()=>bail!("Génération arrêtée."),r=stream.next()=>r};
            let Some(bytes) = bytes else {
                bail!("Le moteur a interrompu le flux avant la fin de la réponse.")
            };
            pending.extend_from_slice(&bytes?);
            ensure!(
                pending.len() < 2 * 1024 * 1024,
                "Le flux local est invalide."
            );
            while let Some(end) = pending.iter().position(|&b| b == b'\n') {
                let line = pending.drain(..=end).collect::<Vec<_>>();
                let line = std::str::from_utf8(&line)?.trim();
                if let Some(data) = line.strip_prefix("data:") {
                    if data.trim() == "[DONE]" {
                        ensure!(
                            !answer.text.trim().is_empty(),
                            "Réponse vide. Réessayez en désactivant le raisonnement ou en raccourcissant la demande."
                        );
                        answer.elapsed_ms = started.elapsed().as_millis() as u64;
                        measurement.finish(&answer);
                        return Ok(answer);
                    }
                    let mut first = answer.first_ms;
                    parse_delta(
                        data,
                        &mut answer,
                        &mut |text| {
                            if first.is_none() && !text.trim().is_empty() {
                                first = Some(started.elapsed().as_millis() as u64);
                                measurement.first(first);
                            }
                            chunk(text);
                        },
                        &mut phase,
                    )?;
                    answer.first_ms = first;
                    // L'interface peut annuler dès le premier fragment, même
                    // si la fin du flux se trouve déjà dans le même paquet.
                    ensure!(!cancel.is_cancelled(), "Génération arrêtée.");
                }
            }
        }
    }
}

fn parse_delta(
    data: &str,
    answer: &mut Answer,
    chunk: &mut impl FnMut(&str),
    phase: &mut ReasoningPhase<impl FnMut(bool)>,
) -> Result<()> {
    let item: Value = serde_json::from_str(data).context("Fragment du moteur illisible")?;
    ensure!(item.get("error").is_none(), "Erreur pendant la génération.");
    if let Some(n) = item["usage"]["prompt_tokens"]
        .as_u64()
        .or_else(|| item["timings"]["prompt_n"].as_u64())
    {
        answer.prompt_tokens = Some(n);
    }
    if let Some(n) = item["timings"]["predicted_n"]
        .as_u64()
        .or_else(|| item["usage"]["completion_tokens"].as_u64())
    {
        answer.measured_tokens = Some(n);
        answer.tokens = n
    }
    if let Some(n) = item["timings"]["predicted_per_second"].as_f64() {
        answer.measured_tps = Some(n);
        answer.per_second = n
    }
    if let Some(n) = item["usage"]["completion_tokens_details"]["reasoning_tokens"].as_u64() {
        answer.reasoning_tokens = Some(n);
    }
    let choice = &item["choices"][0];
    if choice["finish_reason"] == "length" {
        answer.truncated = true
    }
    let delta = &choice["delta"];
    if delta["reasoning_content"]
        .as_str()
        .is_some_and(|s| !s.trim().is_empty())
    {
        answer.reasoning = true;
        phase.set(true);
    }
    if let Some(text) = delta["content"].as_str().filter(|s| !s.is_empty()) {
        phase.set(false);
        ensure!(
            answer.text.len() + text.len() < 1_000_000,
            "Réponse trop longue."
        );
        answer.text.push_str(text);
        chunk(text);
    }
    if choice["finish_reason"].is_string() {
        phase.set(false);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn planning_demarrage_9b_ram_limitee_et_vram_suffisante() {
        let gpu = best_card("Vulkan0: NVIDIA RTX (8192 MiB, 7700 MiB free)").unwrap();
        assert!(stream_weights(Model::Small, Some(&gpu), 1024, 2600 * MIB));
        assert!(!stream_weights(Model::Small, None, 0, 2600 * MIB));
        assert!(!stream_weights(Model::Small, Some(&gpu), 3072, 2600 * MIB));
        assert!(!stream_weights(Model::Small, Some(&gpu), 1024, 8000 * MIB));
        assert!(!stream_weights(Model::Light, Some(&gpu), 1024, 2600 * MIB));
    }

    #[test]
    fn gm_choix_vulkan_et_options_de_lancement() -> Result<()> {
        let cards = parse_cards(
            "Vulkan0: Intel UHD (4096 MiB, 3900 MiB free)\nVulkan1: NVIDIA RTX (16384 MiB, 12288 MiB free)",
        );
        assert_eq!(select_card(cards.clone(), "").unwrap().device, "Vulkan1");
        assert_eq!(
            select_card(cards.clone(), "Vulkan0").unwrap().name,
            "Intel UHD"
        );
        assert!(select_card(cards.clone(), "Vulkan2").is_none());
        let tuning = Tuning {
            threads: 3,
            batch: 512,
            ubatch: 256,
            device: "Vulkan1".into(),
            reserve_mib: 2048,
            ..Default::default()
        };
        tuning.validate()?;
        let gpu = select_card(cards, &tuning.device);
        assert_eq!(
            usable_vram(tuning.reserve(Model::Large), gpu.as_ref()),
            10_240
        );
        let mut command = Command::new("llama-server.exe");
        launch_options(&mut command, Model::Large, &tuning, gpu.as_ref());
        let argv = command
            .get_args()
            .map(|s| s.to_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(
            argv,
            [
                "-b",
                "512",
                "-ub",
                "256",
                "--fit-target",
                "2048",
                "-t",
                "3",
                "-dev",
                "Vulkan1"
            ]
        );
        let mut cpu = Command::new("llama-server.exe");
        launch_options(&mut cpu, Model::Small, &tuning, None);
        assert!(
            cpu.get_args()
                .map(|s| s.to_str().unwrap())
                .collect::<Vec<_>>()
                .ends_with(&["-dev", "none", "-ngl", "0"])
        );
        Ok(())
    }

    #[test]
    fn gm_reutilisation_selon_les_options_effectivement_lancees() {
        let base = Tuning::default();
        let style = Tuning {
            temperature: 1.1,
            top_k: 13,
            top_p: 0.96,
            repeat_penalty: 1.15,
            idle_minutes: 0,
            chat_tokens: 128,
            reasoning_tokens: 300,
            ..Default::default()
        };
        for model in Model::ALL {
            assert!(same_launch(model, &base, &style));
            assert!(same_launch(
                model,
                &base,
                &Tuning {
                    reserve_mib: base.reserve(model) as u32,
                    ..Default::default()
                }
            ));
            for other in [
                Tuning {
                    device: "Vulkan0".into(),
                    ..Default::default()
                },
                Tuning {
                    cpu: true,
                    ..Default::default()
                },
                Tuning {
                    batch: 512,
                    ..Default::default()
                },
                Tuning {
                    ubatch: 64,
                    ..Default::default()
                },
                Tuning {
                    threads: 3,
                    ..Default::default()
                },
                Tuning {
                    reserve_mib: 3072,
                    ..Default::default()
                },
            ] {
                assert!(!same_launch(model, &base, &other));
            }
        }
        assert!(ContextRequest::Auto(8192).reusable(65536, 65536));
        assert!(!ContextRequest::Manual(8192).reusable(65536, 65536));
        assert!(ContextRequest::Manual(8192).reusable(65536, 8192));
    }

    #[test]
    fn gm_chiffres_mesures_et_compteurs_non_fournis() -> Result<()> {
        let mut answer = Answer::default();
        let mut phase = ReasoningPhase::new(|_| {});
        for raw in [
            r#"{"choices":[]}"#,
            r#"{"choices":[{"delta":{"content":"OK"}}]}"#,
        ] {
            parse_delta(raw, &mut answer, &mut |_| {}, &mut phase)?;
        }
        assert_eq!(answer.measured_tokens, None);
        assert_eq!(answer.measured_tps, None);
        assert_eq!(answer.reasoning_tokens, None);
        parse_delta(
            r#"{"timings":{"predicted_n":0,"predicted_per_second":0}}"#,
            &mut answer,
            &mut |_| {},
            &mut phase,
        )?;
        assert_eq!(answer.measured_tokens, Some(0));
        assert_eq!(answer.measured_tps, Some(0.));
        parse_delta(
            r#"{"usage":{"completion_tokens":12,"prompt_tokens":250,"completion_tokens_details":{"reasoning_tokens":8}}}"#,
            &mut answer,
            &mut |_| {},
            &mut phase,
        )?;
        assert_eq!(answer.measured_tokens, Some(12));
        assert_eq!(answer.prompt_tokens, Some(250));
        assert_eq!(answer.reasoning_tokens, Some(8));
        Ok(())
    }

    #[test]
    fn installation_27b_compte_seulement_la_memoire_dediee() {
        let integrated =
            best_card("Vulkan0: AMD Radeon 780M Graphics (8094 MiB, 7689 MiB free)").unwrap();
        let dedicated =
            best_card("Vulkan1: AMD Radeon RX 7900 XT (20480 MiB, 18421 MiB free)").unwrap();
        let model = Model::Large;
        let free = 12_288 * MIB;
        assert!(!can_install(model, free, Some(&integrated)));
        assert!(!can_install(model, free, None));
        assert!(can_install(model, free, Some(&dedicated)));
        assert!(!can_install(model, 1023 * MIB, Some(&dedicated)));
        let minimum = model.asset().size.div_ceil(MIB)
            + 1300
            + cache_mib(ContextInfo::default(), CONTEXTS[0]);
        assert!(!can_install(model, minimum * MIB - 1, None));
        assert!(can_install(model, minimum * MIB, None));
    }

    #[tokio::test]
    async fn arret_vulkan_garde_le_palier_cpu_en_auto_et_manuel() {
        use std::os::windows::process::ExitStatusExt;
        let gpu = best_card("Vulkan0: NVIDIA RTX (8192 MiB, 6144 MiB free)").unwrap();
        let status: Status = Arc::new(|_| {});
        for request in [
            ContextRequest::Auto(4096),
            ContextRequest::Manual(4096),
            ContextRequest::Exact(4096),
            ContextRequest::Manual(8192),
        ] {
            let mut attempts = vec![];
            let plan = LoadPlan {
                model: Model::Small,
                request,
                limit: request.target(),
                info: ContextInfo::default(),
                card: Some(&gpu),
                reserve: 1024,
            };
            let result = plan
                .load(
                    &CancellationToken::new(),
                    &status,
                    || Ok(24_576),
                    |size, device| {
                        attempts.push((device.is_some(), size));
                        std::future::ready(Err(
                            StartupExit(std::process::ExitStatus::from_raw(1)).into()
                        ))
                    },
                )
                .await;
            assert!(result.err().unwrap().is::<StartupExit>());
            if request.target() == 4096 {
                assert_eq!(attempts, [(true, 4096), (false, 4096)]);
            } else {
                assert_eq!(
                    attempts,
                    [(true, 8192), (true, 4096), (false, 8192), (false, 4096)]
                );
            }
        }
    }

    #[tokio::test]
    async fn premier_demarrage_publie_le_pid_sans_inventer_de_mesures() -> Result<()> {
        use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let endpoint = format!("http://{}", listener.local_addr()?);
        // Le faux serveur ne renvoie rien sur /props et omet les compteurs
        // du flux. Je contrôle aussi le texte envoyé au décompte local.
        let mock = tokio::spawn(async move {
            for path in ["/props", "/v1/chat/completions", "/tokenize", "/tokenize"] {
                let (client, _) = listener.accept().await?;
                let mut stream = BufReader::new(client);
                let mut headers = String::new();
                while !headers.ends_with("\r\n\r\n") {
                    ensure!(
                        stream.read_line(&mut headers).await? > 0,
                        "Requête incomplète"
                    );
                }
                assert_eq!(headers.split_whitespace().nth(1), Some(path));
                let headers = headers.to_ascii_lowercase();
                assert!(headers.contains("authorization: bearer essai"));
                let length = headers
                    .lines()
                    .find_map(|s| s.strip_prefix("content-length: "))
                    .unwrap_or("0")
                    .parse()?;
                let mut body = vec![0; length];
                stream.read_exact(&mut body).await?;
                let response = match path {
                    "/props" => continue,
                    "/tokenize" => {
                        let input: Value = serde_json::from_slice(&body)?;
                        assert_eq!(input["add_special"], false);
                        if input["content"] == "Bonjour Issou" {
                            r#"{"tokens":[1,2,3]}"#
                        } else {
                            r#"{"tokens":[null]}"#
                        }
                    }
                    _ => {
                        "data: {\"choices\":[{\"delta\":{\"content\":\"Bonjour Issou\"}}]}\n\ndata: [DONE]\n\n"
                    }
                };
                stream.write_all(format!(
                    "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{response}",
                    response.len()
                ).as_bytes()).await?;
            }
            Ok::<_, anyhow::Error>(())
        });
        let dir = tempfile::tempdir()?;
        let path = ModelPath::at(dir.path(), Model::Small);
        let tuning = Tuning {
            context: 8192,
            cpu: true,
            ..Default::default()
        };
        assert!(Server::context_possible(&path, &tuning, 8192, None).is_err());
        std::fs::create_dir(path.weights.parent().unwrap())?;
        std::fs::write(&path.weights, b"faux modele")?;
        assert!(!Server::context_possible(&path, &tuning, 32_768, None)?);
        // Un processus inactif suffit à exercer les handles et le tableau GM.
        // Je le garde en attente sur l’entrée standard jusqu’au déchargement.
        let group = platform::job(None, None)?;
        let cmd = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap())
            .join("System32/cmd.exe");
        let child = Command::new(cmd)
            .args(["/d", "/q", "/k"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()?;
        let mut server = Server {
            child,
            _group: group,
            path: path.clone(),
            context: 8192,
            requested_context: 8192,
            context_confirmed: false,
            context_notice: None,
            reduction_reason: None,
            capacity: WarmCapacity::default(),
            hardware: "Processeur".into(),
            tuning,
            card: None,
            load_ms: 0,
            demand: 8192,
            endpoint,
            key: "essai".into(),
            client: reqwest::Client::builder()
                .no_proxy()
                .timeout(Duration::from_secs(3))
                .build()?,
        };
        platform::attach(&server._group, server.child.as_handle())?;
        server.confirm_context().await?;
        let mut engine = Engine {
            server: Some(server),
        };
        let cancel = CancellationToken::new();
        let server = engine
            .ready(&path, 8192, true, &cancel, Arc::new(|_| {}))
            .await?;
        let dashboard = crate::gm_engine::sample();
        assert_eq!(dashboard["engine"]["pid"], server.pid());
        assert_eq!(dashboard["engine"]["confirmed"], false);
        assert_eq!(dashboard["engine"]["calls"], 0);
        crate::gm_engine::stop_monitoring();
        let report =
            crate::qualification::measure(server, &cancel, Arc::new(|_| {}), false, 1).await?;
        assert_eq!(report["contexte_demande"], 8192);
        assert_eq!(report["contexte_confirme"], false);
        assert!(report["contexte"].is_null());
        let test = &report["essais"][0];
        assert_eq!(test["valide"], true);
        for key in ["jetons", "jetons_entree", "jetons_s", "jetons_raisonnement"] {
            assert_eq!(test.get(key), Some(&Value::Null));
        }
        assert_eq!(
            server.visible_tokens("Bonjour Issou", &cancel).await,
            Some(3)
        );
        assert_eq!(server.visible_tokens("invalide", &cancel).await, None);
        cancel.cancel();
        assert_eq!(server.visible_tokens("annulé", &cancel).await, None);
        tokio::time::timeout(Duration::from_secs(4), mock).await???;
        engine.unload_checked()?;
        Ok(())
    }

    #[test]
    fn reglage_par_requete_et_format_strict() {
        let mut p = Prompt::text("Consignes", "Question");
        p.sampling = Some(crate::preferences::Tuning {
            top_k: 19,
            ..Default::default()
        });
        p.budget = Some(1500);
        assert!(p.body().get("reasoning_budget_tokens").is_none());
        p.thinking = true;
        assert_eq!(p.body()["reasoning_budget_tokens"], 1500);
        assert_eq!(p.body()["top_k"], 19);
        let tool = p.structured(json!({"type":"object"}), 300).body();
        assert!(tool.get("top_k").is_none());
        assert!(tool.get("reasoning_budget_tokens").is_none());
        assert_eq!(tool["max_tokens"], 300);
    }
    #[test]
    fn reserve_une_reponse_apres_reflexion() {
        for context in CONTEXTS {
            for model in Model::ALL {
                let budget = reasoning_budget(model, context);
                assert!(budget > 0 && budget + 1000 < context / 2);
            }
        }
        assert_eq!(reasoning_budget(Model::Small, 8192), 896);
        assert!(reasoning_budget(Model::Large, 16384) > 896);
    }

    #[test]
    fn paliers_selon_modele_et_memoire_disponible() {
        let info = ContextInfo {
            limit: Some(262_144),
            cache_bytes_per_token: Some(32_768),
        };
        let model = Model::Small;
        let floor = model.asset().size.div_ceil(MIB) + 1300;
        let candidates = |available| feasible_contexts(model, info, 262_144, available, None, 1024);
        assert!(candidates(floor).is_empty());
        assert_eq!(candidates(floor + 128), [4096]);
        assert_eq!(candidates(floor + 1024)[0], 32_768);
        assert_eq!(candidates(floor + 2048)[0], 32_768);
        assert_eq!(candidates(floor + 2048 + 128)[0], 65_536);
        assert_eq!(candidates(floor + 8192)[0], 131_072);
        assert_eq!(candidates(floor + 8192 + 896)[0], 262_144);
        let integrated =
            best_card("Vulkan0: AMD Radeon 780M Graphics (8094 MiB, 7689 MiB free)").unwrap();
        assert!(feasible_contexts(model, info, 262_144, floor, Some(&integrated), 1024).is_empty());
        let gpu = best_card("Vulkan1: NVIDIA RTX (8192 MiB, 2048 MiB free)").unwrap();
        assert_eq!(
            feasible_contexts(model, info, 65_536, floor, Some(&gpu), 1024)[0],
            32_768
        );
        let limited = ContextInfo {
            limit: Some(65_536),
            ..info
        };
        assert_eq!(
            feasible_contexts(model, limited, 262_144, 32000, None, 1024)[0],
            65_536
        );
        assert_eq!(
            feasible_contexts(model, ContextInfo::default(), 262_144, 32000, None, 1024)[0],
            16_384
        );
    }

    #[test]
    fn conservation_du_moteur_et_contexte_confirme() {
        assert!(ContextRequest::Auto(8192).reusable(65_536, 32_768));
        assert!(ContextRequest::Manual(65_536).reusable(65_536, 32_768));
        assert!(ContextRequest::Manual(32_768).reusable(65_536, 32_768));
        assert!(!ContextRequest::Manual(8192).reusable(32_768, 32_768));
        assert!(!ContextRequest::Auto(65_536).reusable(16_384, 16_384));
        assert!(!ContextRequest::Exact(8192).reusable(8192, 4096));
        assert_eq!(reported_context(&json!({"n_ctx":0})), None);
        assert_eq!(reported_context(&json!({"n_ctx":-3})), None);
        assert_eq!(
            reported_context(&json!({"default_generation_settings":{"n_ctx": 32_768}})),
            Some(32_768)
        );
        assert_eq!(reported_context(&json!({"n_ctx": 131_072})), Some(131_072));
    }

    #[test]
    fn conserve_le_palier_chaud_quand_le_cache_ne_tient_pas() {
        let info = ContextInfo {
            limit: Some(262_144),
            cache_bytes_per_token: Some(32_768),
        };
        let room = WarmCapacity::new(Model::Small, info, 65_536, None, 1024);
        assert_eq!(room.limit(65_536, 131_072, 1443), 65_536);
        assert_eq!(room.limit(65_536, 262_144, 3000), 131_072);
        assert_eq!(room.limit(65_536, 262_144, 8000), 262_144);
        let card = best_card("Vulkan0: NVIDIA RTX (16384 MiB, 12288 MiB free)").unwrap();
        let gpu = WarmCapacity::new(Model::Small, info, 65_536, Some(&card), 1024);
        assert_eq!(gpu.limit(65_536, 131_072, 1443), 131_072);
        assert_eq!(gpu.limit(65_536, 131_072, FREE_AFTER_LOAD_MIB - 1), 65_536);
        let limited = WarmCapacity {
            info: ContextInfo {
                limit: Some(65_536),
                ..info
            },
            ..gpu
        };
        assert_eq!(limited.limit(65_536, 131_072, 8000), 65_536);
    }

    // Le rappel d’une information au milieu d’un texte long et le respect
    // du format « seulement le numéro » sont deux mesures distinctes.
    fn recalled_version(text: &str, expected: &str, truncated: bool) -> (bool, bool) {
        let strict = !truncated && text.trim() == expected;
        let correct = !truncated
            && crate::search::versions(text) == [expected]
            && !text
                .replace(expected, "")
                .chars()
                .any(|c| c.is_ascii_digit())
            && !text
                .to_lowercase()
                .split_whitespace()
                .any(|word| matches!(word, "pas" | "non" | "not"));
        (correct, strict)
    }

    #[test]
    fn distingue_numero_rappele_et_format_demande() {
        let check = |text| recalled_version(text, "3.25.0", false);
        assert_eq!(check("3.25.0"), (true, true));
        assert_eq!(check("Version validée : 3.25.0"), (true, false));
        assert_eq!(check("La version validée est v3.25.0."), (true, false));
        for bad in [
            "3.25",
            "3.25.0b",
            "3.25.0 ou 3.25.1",
            "3.25.0.1",
            "Ce n’est pas 3.25.0",
            "",
        ] {
            assert_eq!(check(bad), (false, false), "{bad}");
        }
        assert_eq!(recalled_version("3.25.0", "3.25.0", true), (false, false));
    }

    #[test]
    fn avis_limite_au_tour_concerne() {
        let reason = Some("mémoire insuffisante");
        let reduced = context_notice(262_144, 32_768, true, reason, false).unwrap();
        assert!(
            reduced.contains("262144") && reduced.contains("32768") && reduced.contains("mémoire")
        );
        assert_eq!(context_notice(8192, 32_768, true, reason, false), None);
        assert!(
            context_notice(8192, 32_768, false, reason, false)
                .unwrap()
                .contains("non confirmée")
        );
        assert!(
            context_notice(8192, 8192, true, None, true)
                .unwrap()
                .contains("processeur")
        );
    }

    #[tokio::test]
    async fn annulation_avant_ouverture_et_profil_invalide() {
        let tmp = tempfile::tempdir().unwrap();
        let path = ModelPath::at(tmp.path(), Model::Small);
        let cancel = CancellationToken::new();
        let mut engine = Engine::default();
        let status: Status = Arc::new(|_| panic!("Démarrage inattendu"));
        let bad = engine
            .ready_for(&path, 12_345, 8192, false, &cancel, status.clone())
            .await;
        assert!(bad.err().unwrap().to_string().contains("Palier"));
        cancel.cancel();
        let result = engine
            .ready_for(&path, AUTO_CONTEXT, 8192, false, &cancel, status)
            .await;
        assert!(result.err().unwrap().to_string().contains("interrompu"));
        assert!(!engine.loaded());
    }

    // L’essai réel reste optatif. Je garde les profils de l’utilisateur intacts
    // et je m’arrête au premier repli au lieu de tenter la taille supérieure.
    #[tokio::test]
    #[ignore = "Charge le 9B local. ISSOU_TEST_CONTEXT fixe le dernier palier à essayer."]
    async fn qualification_fenetres_9b() -> Result<()> {
        let mp = crate::model::discover()?;
        ensure!(mp.model == Model::Small && mp.present(), "9B local absent.");
        let max: u32 = std::env::var("ISSOU_TEST_CONTEXT")
            .unwrap_or_else(|_| "32768".to_string())
            .parse()?;
        ensure!(
            CONTEXTS.contains(&max) && max >= 32_768,
            "Palier d’essai invalide."
        );
        let mut engine = Engine::default();
        let token = CancellationToken::new();
        let status: Status = Arc::new(|s| println!("{s}"));
        for n in CONTEXTS.into_iter().filter(|n| (32_768..=max).contains(n)) {
            let start = Instant::now();
            let server = engine
                .ready_for(&mp, n, n, false, &token, status.clone())
                .await?;
            let loaded = start.elapsed().as_millis();
            let pid = server.pid();
            let active = server.context;
            let confirmed = server.context_confirmed;
            let free = platform::available_memory()? / MIB;
            println!(
                "Demandé {n}, chargé {active}, confirmé {confirmed}, durée {loaded} ms, RAM libre {free} Mio."
            );
            ensure!(
                free >= FREE_AFTER_LOAD_MIB,
                "Marge mémoire trop faible pour l’essai."
            );
            let mut peak_gpu = crate::qualification::sampled_vram(pid).await;
            let mut hot = Vec::new();
            let samples = if n == 32_768 { 4 } else { 1 };
            for pass in 0..samples {
                let full =
                    pass == 0 && std::env::var_os("ISSOU_TEST_LONG").is_some() && active >= 32_768;
                let version = format!("3.25.{pass}");
                let part = if full {
                    " test".repeat(8500)
                } else {
                    String::new()
                };
                let text = format!(
                    "{part}\nVersion validée : {version}\n{part}\nQuelle est la version validée ?"
                );
                let mut query =
                    Prompt::text("Recopie seulement la version, sans commentaire.", &text);
                query.max_tokens = 32;
                query.temperature = 0.05;
                let now = Instant::now();
                let mut first = None;
                let result = server
                    .ask(&query, &token, |s| {
                        if !s.trim().is_empty() {
                            first.get_or_insert(now.elapsed().as_millis());
                        }
                    })
                    .await?;
                let total = now.elapsed().as_millis();
                let first = first.context("Première réponse vide.")?;
                if pass > 0 {
                    hot.push(first);
                }
                // L’échantillonnage reste hors du chronométrage. Une mesure
                // manquante n’est jamais interprétée comme zéro octet.
                peak_gpu = peak_gpu.max(crate::qualification::sampled_vram(pid).await);
                let (valid, strict) = recalled_version(&result.text, &version, result.truncated);
                println!(
                    "{}",
                    json!({
                        "passage":pass, "premier_texte_ms":first, "total_ms":total,
                        "entree":result.prompt_tokens, "sortie":result.tokens,
                        "pic_ram_moteur_mio":server.peak_ram()/1_048_576,
                        "max_vram_echantillonnee_mio":peak_gpu.map(|bytes| bytes/MIB),
                        "valide":valid, "version_correcte":valid, "format_strict":strict,
                    })
                );
                ensure!(valid, "Rappel incorrect ou incomplet.");
                if full {
                    ensure!(
                        result.prompt_tokens.is_some_and(|n| n > 16_384),
                        "Entrée longue non vérifiée."
                    );
                }
            }
            if hot.len() == 3 {
                hot.sort_unstable();
                println!(
                    "Trois passages à chaud · médiane premier texte {} ms.",
                    hot[1]
                );
            }
            if active < n {
                ensure!(server.context_notice.is_some(), "Repli non signalé.");
                println!("Palier {n} non validé, arrêt après repli.");
                break;
            }
            let warm = engine
                .ready_for(&mp, AUTO_CONTEXT, 8192, false, &token, status.clone())
                .await?;
            ensure!(warm.pid() == pid, "Redémarrage inutile.");
            if !confirmed {
                println!("Capacité non confirmée. Je n’augmente pas la fenêtre.");
                break;
            }
        }
        Ok(())
    }
    #[test]
    fn prefere_gpu_dedie() {
        let cards = "Vulkan0: AMD Radeon 780M Graphics (8094 MiB, 7689 MiB free)\n Vulkan1: NVIDIA GeForce RTX 4060 Laptop GPU (7957 MiB, 7189 MiB free)";
        assert_eq!(best_card(cards).unwrap().device, "Vulkan1");
        assert_eq!(
            best_card("Vulkan0: AMD Radeon RX 7900 XT (20480 MiB, 18421 MiB free)")
                .unwrap()
                .free,
            18421
        );
        assert!(best_card("intrus: nom (3 MiB, 1 MiB free)").is_none())
    }
    #[test]
    fn ne_diffuse_pas_le_raisonnement_interne() {
        let mut a = Answer::default();
        let mut visible = String::new();
        let mut phase = ReasoningPhase::new(|_| {});
        for d in [
            json!({"delta":{"reasoning_content":"interne"}}),
            json!({"delta":{"content":"Été\n"},"finish_reason":"length"}),
        ] {
            parse_delta(
                &json!({"choices":[d]}).to_string(),
                &mut a,
                &mut |s| visible.push_str(s),
                &mut phase,
            )
            .unwrap();
        }
        assert_eq!(visible, "Été\n");
        assert!(a.reasoning && a.truncated);
        assert!(parse_delta("{}", &mut a, &mut |_| {}, &mut phase).is_ok());
        assert!(parse_delta("invalide", &mut a, &mut |_| {}, &mut phase).is_err())
    }

    #[test]
    fn chronometre_les_seuls_intervalles_signales() -> Result<()> {
        use std::cell::Cell;
        let now = Cell::new(0);
        let mut transitions = Vec::new();
        let mut visible = String::new();
        let mut answer = Answer::default();
        {
            let mut phase = ReasoningPhase::new(|active| transitions.push((now.get(), active)));
            for (ms, delta) in [
                (150, json!({"role":"assistant","reasoning_content":""})),
                (200, json!({"reasoning_content":"  "})),
                (350, json!({"reasoning_content":"privé"})),
                (380, json!({"reasoning_content":"encore","content":""})),
                (440, json!({"content":"Début"})),
                (470, json!({"content":" de réponse"})),
                (580, json!({"reasoning_content":"privé"})),
            ] {
                now.set(ms);
                let data = json!({"choices":[{"delta":delta}]}).to_string();
                parse_delta(&data, &mut answer, &mut |s| visible.push_str(s), &mut phase)?;
            }
            now.set(630);
            parse_delta(
                r#"{"choices":[{"finish_reason":"stop"}]}"#,
                &mut answer,
                &mut |_| {},
                &mut phase,
            )?;
            now.set(700);
        }
        assert_eq!(
            transitions,
            [(350, true), (440, false), (580, true), (630, false)]
        );
        assert_eq!(visible, "Début de réponse");
        assert_eq!(answer.text, visible);
        assert!(answer.reasoning);
        Ok(())
    }

    #[test]
    fn annulation_et_signal_absent_ne_creent_pas_de_temps_fictif() -> Result<()> {
        let mut transitions = Vec::new();
        for (signal, expected) in [(None, false), (Some(""), false), (Some("secret"), true)] {
            let mut answer = Answer::default();
            let mut phase = ReasoningPhase::new(|active| transitions.push(active));
            let data = json!({"choices":[{"delta":{"reasoning_content":signal}}]}).to_string();
            parse_delta(
                &data,
                &mut answer,
                &mut |_| panic!("Aucun texte attendu"),
                &mut phase,
            )?;
            assert_eq!(answer.reasoning, expected);
            // J'abandonne le flux sans marqueur de fin, comme lors d'une annulation.
        }
        assert_eq!(transitions, [true, false]);
        Ok(())
    }

    #[tokio::test]
    #[ignore = "Nécessite le vrai modèle local."]
    async fn chat_reel() {
        let mp = crate::model::discover().unwrap();
        let mut engine = Engine::default();
        let token = CancellationToken::new();
        let server = engine
            .ready(&mp, 8192, false, &token, Arc::new(|s| println!("{s}")))
            .await
            .unwrap();
        for thinking in [false, true] {
            let mut p = Prompt::text(
                "Tu réponds en français.",
                "Combien font 17 × 6 ? Réponds uniquement par le nombre.",
            );
            p.thinking = thinking;
            p.max_tokens = 1024;
            let r = server.ask(&p, &token, |_| {}).await.unwrap();
            println!(
                "Réponse : {} ; raisonnement détecté = {}",
                r.text, r.reasoning
            );
            assert!(r.text.contains("102"));
            assert!(!r.truncated);
            assert_eq!(r.reasoning, thinking)
        }
        let p=Prompt::text("Réponds au format demandé.","Retourne un champ reponse qui vaut 102.").structured(json!({"type":"object","properties":{"reponse":{"type":"integer"}},"required":["reponse"],"additionalProperties":false}),100);
        let result = server.ask(&p, &token, |_| {}).await.unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&result.text).unwrap()["reponse"],
            102
        );
        engine.unload();
        assert!(!engine.loaded());
    }
}
