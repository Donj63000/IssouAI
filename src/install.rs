//! Assistant d'installation par utilisateur. Les modèles et les créations sont séparés du programme interchangeable.
use crate::{
    archive,
    bridge::Bridge,
    desktop::{ContextWindow, Controller},
    download,
    model::{self, Model, ModelPath},
    owned, platform, policy, qualification,
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Cursor,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tokio_util::sync::CancellationToken;

mod handoff;
mod maintenance;
pub use handoff::{opening, signal_opening};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Calibration {
    edition: String,
    model: Model,
    context: u32,
    cpu: bool,
}

/// Le profil est écrit dans le dossier activé seulement après les trois réponses.
pub fn calibrated(exe: &Path) -> Option<(Model, u32, bool)> {
    calibration_for(exe, owned::EDITION)
}

pub(crate) fn calibration_for(exe: &Path, edition: &str) -> Option<(Model, u32, bool)> {
    let path = policy::safe_join(exe, owned::CALIBRATION).ok()?;
    let c: Calibration = serde_json::from_slice(&policy::bounded(&path, 512).ok()?).ok()?;
    (c.edition == edition && matches!(c.context, 4096 | 8192))
        .then_some((c.model, c.context, c.cpu))
}

fn calibration_context(summary: &Value) -> Result<u32> {
    ensure!(
        summary["contexte_confirme"] == true && summary["contexte_demande"] == summary["contexte"],
        "Le moteur n’a pas confirmé le contexte demandé. Réessayez sans retélécharger le modèle."
    );
    let n = summary["contexte"]
        .as_u64()
        .context("Contexte non mesuré")?;
    ensure!(matches!(n, 4096 | 8192), "Palier de calibration invalide.");
    Ok(n as u32)
}

fn checked_calibration(summary: &Value, evidence: &Path) -> Result<u32> {
    let result = calibration_context(summary);
    if result.is_err() {
        // Je conserve la preuve de l’essai incomplet sans activer ce profil.
        // Le rapport indique explicitement que l’ouverture n’a pas eu lieu.
        policy::write_new(evidence, &serde_json::to_vec_pretty(summary)?).context(
            "Contexte non confirmé et rapport de qualification impossible à enregistrer",
        )?;
    }
    result
}

#[derive(Clone, Copy)]
pub struct Package {
    pub bytes: &'static [u8],
    pub sha: &'static str,
}
pub fn create(ctx: ContextWindow, package: Package) -> Result<Box<dyn Controller>> {
    let suggested = if ctx.diagnostic {
        ctx.root.join("Banc d’essai privé").join("IssouAI")
    } else {
        owned::default_dir()?
    };
    let small = model::discover()
        .ok()
        .filter(|p| p.model == Model::Small && p.present());
    Ok(Box::new(Installer(Arc::new(Setup {
        root: Mutex::new(suggested),
        package,
        borrow: small,
        state: Mutex::new(RunState::Idle),
        bridge: ctx.bridge,
        diagnostic: ctx.diagnostic,
        data: ctx.root,
    }))))
}
struct Installer(Arc<Setup>);
struct Setup {
    root: Mutex<PathBuf>,
    package: Package,
    borrow: Option<ModelPath>,
    state: Mutex<RunState>,
    bridge: Bridge,
    diagnostic: bool,
    data: PathBuf,
}
enum RunState {
    Idle,
    Running(CancellationToken),
    Activating,
    Ready,
}

fn local_borrow(root: &Path) -> Option<ModelPath> {
    let app = policy::safe_join(root, owned::APP).ok()?;
    owned::owner(root).ok()?;
    let marker = policy::safe_join(&app, "modele-local.txt").ok()?;
    let data = policy::bounded(&marker, 1024).ok()?;
    let weights = PathBuf::from(String::from_utf8(data).ok()?);
    if !weights.is_absolute()
        || weights.to_string_lossy().starts_with(r"\\")
        || !weights
            .file_name()
            .is_some_and(|s| s == Model::Small.asset().name)
        || !weights.is_file()
        || policy::regular(&weights).is_err()
    {
        return None;
    }
    Some(ModelPath {
        model: Model::Small,
        weights,
        engine: app.join("moteur"),
    })
}

fn suggested_model(root: &Path, saved: Option<Model>, edition: &str, fallback: Model) -> Model {
    let dir = root.join("modeles");
    let borrowed = local_borrow(root).is_some();
    let available = |model: Model| {
        (borrowed && model == Model::Small) || dir.join(model.asset().name).is_file()
    };
    saved
        .filter(|m| available(*m))
        .or_else(|| {
            calibration_for(&root.join(owned::APP), edition)
                .map(|c| c.0)
                .filter(|m| available(*m))
        })
        .or_else(|| Model::ALL.into_iter().find(|m| available(*m)))
        .unwrap_or(fallback)
}

#[derive(Serialize)]
struct ModelChoice {
    id: Model,
    name: &'static str,
    size: u64,
    need: u64,
    borrow: bool,
}

fn model_choices(dir: &Path, borrowed: bool) -> Result<Vec<ModelChoice>> {
    Model::ALL
        .into_iter()
        .map(|model| {
            let asset = model.asset();
            let borrow = model == Model::Small && borrowed;
            let need = if borrow {
                0
            } else {
                download::remaining(dir, asset)?
            };
            Ok(ModelChoice {
                id: model,
                name: model.title(),
                size: asset.size,
                need,
                borrow,
            })
        })
        .collect()
}

fn recommended(choices: &[ModelChoice], ram: u64, disk: u64) -> Model {
    // Sans moteur vérifié je ne suppose pas que Vulkan sera disponible.
    // À mémoire suffisante, je privilégie un poids sans transfert, puis
    // le plus grand modèle qui tient dans l’espace restant après la marge.
    choices
        .iter()
        .filter(|m| m.need <= disk)
        .min_by_key(|m| {
            let fits = crate::runtime::can_install(m.id, ram, None);
            (!fits, m.need != 0, if fits { 0 } else { m.size })
        })
        .or_else(|| choices.iter().min_by_key(|m| m.need))
        .map_or(Model::Light, |m| m.id)
}

// L’archive contient l’interpréteur compressé. Sa préparation s’effectue dans
// le profil Windows, dont le disque peut différer du disque d’installation.
const UNPACK: u64 = 350_000_000;
const PYTHON_SPACE: u64 = 275_000_000;
fn local_margin(root: &Path, data: &Path) -> u64 {
    if root.components().next() == data.components().next() {
        UNPACK + PYTHON_SPACE
    } else {
        UNPACK
    }
}
pub fn transfer_scene(done: u64, total: u64) -> u8 {
    match done.saturating_mul(100) / total.max(1) {
        0..=24 => 4,
        25..=55 => 5,
        56..=84 => 6,
        _ => 7,
    }
}
fn check_folder(path: &Path) -> Result<()> {
    ensure!(
        path.is_absolute() && path.to_string_lossy().len() < 125,
        "Choisissez un chemin local plus court."
    );
    ensure!(
        !path.to_string_lossy().starts_with(r"\\"),
        "Sélectionnez un disque local."
    );
    let dir = path
        .ancestors()
        .find(|p| p.exists())
        .context("Lecteur introuvable")?;
    policy::regular(dir)?;
    ensure!(dir.is_dir(), "Le dossier cible est inaccessible.");
    Ok(())
}
fn free(path: &Path) -> Result<u64> {
    platform::free_space(
        path.ancestors()
            .find(|p| p.is_dir())
            .context("Volume introuvable")?,
    )
}
fn stage(program: &Path, pkg: Package, cancel: &CancellationToken) -> Result<owned::Manifest> {
    ensure!(
        !pkg.bytes.is_empty(),
        "Cette compilation de développement ne contient pas de paquet. Utilisez l’édition de distribution."
    );
    ensure!(
        format!("{:x}", Sha256::digest(pkg.bytes)) == pkg.sha,
        "Empreinte du paquet invalide. Procurez-vous un nouvel installateur."
    );
    archive::unpack(
        Cursor::new(pkg.bytes),
        program,
        350_000_000,
        cancel,
        owned::allowed,
    )?;
    owned::verify(program, cancel)
}
struct Staging(PathBuf);
impl Drop for Staging {
    fn drop(&mut self) {
        if self.0.exists()
            && policy::regular(&self.0).is_ok()
            && self
                .0
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .strip_prefix("preparation-")
                .is_some_and(crate::storage::valid_id)
        {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}
impl Setup {
    fn idle(&self) -> Result<()> {
        ensure!(
            matches!(*self.state.lock().unwrap(), RunState::Idle),
            "L’installation est déjà active."
        );
        Ok(())
    }
    fn current(&self) -> PathBuf {
        self.root.lock().unwrap().clone()
    }
    fn borrowed(&self, root: &Path) -> Option<ModelPath> {
        // Une copie déjà gérée dans le dossier choisi reste prioritaire.
        if root
            .join("modeles")
            .join(Model::Small.asset().name)
            .is_file()
        {
            return None;
        }
        local_borrow(root).or_else(|| self.borrow.clone())
    }
    fn inspect(&self) -> Result<()> {
        self.idle()?;
        let root = self.current();
        check_folder(&root)?;
        let dir = root.join("modeles");
        let (card, video) = platform::graphics().unwrap_or_else(|| ("Processeur".into(), 0));
        let maintenance = maintenance::detect(&root, self.diagnostic)?;
        let package = self.package.bytes.len() as u64;
        let borrowed = self.borrowed(&root).is_some();
        let choices = model_choices(&dir, borrowed)?;
        let disk = free(&root)?;
        let margin = download::RESERVE + local_margin(&root, &self.data);
        let budget = disk.saturating_sub(margin);
        let fallback = if self.diagnostic && borrowed {
            Model::Small
        } else {
            recommended(&choices, platform::available_memory()?, budget)
        };
        let previous = maintenance
            .as_ref()
            .map_or(owned::EDITION, |m| m.installed_edition.as_str());
        let preferred = suggested_model(
            &root,
            crate::storage::Storage::saved_model(&self.data),
            previous,
            fallback,
        );
        let suggested = choices
            .iter()
            .find(|m| m.id == preferred && m.need <= budget)
            .map_or(fallback, |m| m.id);
        let profile_space = free(&self.data)?;
        self.bridge.send(json!({"type":"inspection","dir":root,"disk":disk,"card":card,"video":video,"ram":platform::system_memory(),
            "models":choices,"package":package,"margin":margin,
            "profileMissing":(download::RESERVE+PYTHON_SPACE).saturating_sub(profile_space),"suggested":suggested,
            "borrow":borrowed && suggested == Model::Small,"repair":maintenance.is_some(),"maintenance":maintenance,
            "pilot":self.diagnostic,"version":owned::PUBLIC_VERSION}));
        Ok(())
    }
    fn begin(
        self: &Arc<Self>,
        model: Model,
        borrow: bool,
        shortcut: bool,
        update: bool,
    ) -> Result<()> {
        self.idle()?;
        let root = self.current();
        maintenance::authorize(&root, self.diagnostic, update)?;
        ensure!(
            !self.diagnostic || borrow,
            "Le diagnostic n’autorise aucun téléchargement."
        );
        let local = self.borrowed(&root).filter(|_| model == Model::Small);
        ensure!(
            borrow == local.is_some(),
            "La disponibilité du modèle local a changé. Vérifie à nouveau les options."
        );
        let token = CancellationToken::new();
        *self.state.lock().unwrap() = RunState::Running(token.clone());
        let this = self.clone();
        tokio::spawn(async move {
            let result = this
                .install(&root, model, local, shortcut, update, &token)
                .await;
            let mut state = this.state.lock().unwrap();
            match result {
                Ok(summary) => {
                    *state = RunState::Ready;
                    this.bridge.send(json!({"type":"installed","summary":summary,"dir":root,"pilot":this.diagnostic}))
                }
                Err(e) => {
                    *state = RunState::Idle;
                    if token.is_cancelled() {
                        this.bridge.send(json!({"type":"paused"}))
                    } else {
                        this.bridge
                            .send(json!({"type":"failed","message":format!("{e:#}")}))
                    }
                }
            }
        });
        Ok(())
    }
    async fn install(
        &self,
        dir: &Path,
        model: Model,
        local: Option<ModelPath>,
        shortcut: bool,
        update: bool,
        token: &CancellationToken,
    ) -> Result<Value> {
        self.bridge.send(json!({"type":"progress","scene":3,"title":"Préparation du dossier","detail":"Vérification du paquet et des bibliothèques"}));
        check_folder(dir)?;
        ensure!(
            !platform::engine_running(),
            "Un moteur llama.cpp tourne déjà. Libérez-le depuis son application puis reprenez."
        );
        let borrow = local.is_some();
        let count = if borrow {
            0
        } else {
            download::remaining(&dir.join("modeles"), model.asset())?
        };
        download::space(free(dir)?, count, local_margin(dir, &self.data))?;
        download::space(free(&self.data)?, 0, PYTHON_SPACE).context("Espace du profil Windows")?;
        owned::init(dir)?;
        let models = policy::checked_dir(dir, "modeles")?;
        let tmp = Staging(policy::checked_dir(
            dir,
            &format!("preparation-{}", platform::id()),
        )?);
        let stage_dir = tmp.0.clone();
        let pkg = self.package;
        let cancel = token.clone();
        let list = tokio::task::spawn_blocking(move || stage(&stage_dir, pkg, &cancel)).await??;
        // J'interroge le moteur vérifié avant de réserver plusieurs gigaoctets au modèle.
        // Les chiffres de mémoire du pilote DXGI seuls ne garantissent pas Vulkan.
        self.bridge.send(json!({"type":"progress","scene":3,"title":"Détection de Vulkan","detail":"Lecture des périphériques du moteur local"}));
        let probe = ModelPath::at(&tmp.0, model);
        let gpu = crate::runtime::detect(&probe).await;
        ensure!(
            crate::runtime::can_install(model, platform::available_memory()?, gpu.as_ref()),
            "Mémoire disponible insuffisante pour {}. Ferme les applications lourdes ou choisis un modèle plus léger.",
            model.title()
        );
        ensure!(!token.is_cancelled(), "Installation interrompue.");
        let receipt = list
            .files
            .iter()
            .find(|f| f.path == owned::APPLICATION)
            .context("Application absente du paquet")?;
        let installer_sha = model::digest(&std::env::current_exe()?, token, |_| {})?;
        let data = self.data.clone();
        let archive = tmp.0.join(crate::dev::PYTHON);
        let cancel = token.clone();
        let backend = gpu
            .map(|card| format!("Vulkan · {}", card.name))
            .unwrap_or_else(|| "Vulkan indisponible · utilisation du processeur".to_owned());
        self.bridge.send(
            json!({"type":"progress","scene":3,"title":"Préparation de Python","detail":backend}),
        );
        tokio::task::spawn_blocking(move || {
            crate::dev::prepare_from(&data, &cancel, &archive, true)
        })
        .await??;
        let send = self.bridge.emit.clone();
        let weights = if let Some(local) = local {
            let path = local.weights;
            ensure!(
                path.is_absolute() && path.is_file(),
                "Poids locaux absents."
            );
            policy::write_new(
                &tmp.0.join("modele-local.txt"),
                path.to_string_lossy().as_bytes(),
            )?;
            path
        } else {
            let observer: download::Progress = Arc::new(move |phase, done, total, rate| {
                let check = phase == download::Phase::Check;
                let scene = if check {
                    8
                } else {
                    transfer_scene(done, total)
                };
                let title = if check {
                    "Vérification du modèle".to_owned()
                } else {
                    format!("Téléchargement de {}", model.title())
                };
                send(
                    json!({"type":"progress","scene":scene,"done":done,"total":total,"rate":rate,"title":title,"check":check}),
                );
            });
            self.bridge.send(json!({"type":"progress","scene":3,"title":"Connexion au dépôt du modèle","detail":model.title()}));
            download::acquire(&models, model.asset(), token, observer).await?
        };
        ensure!(!token.is_cancelled(), "Installation interrompue.");
        let path = ModelPath {
            engine: tmp.0.join("moteur"),
            weights,
            model,
        };
        let bridge = self.bridge.clone();
        let mut result=qualification::exercise(&path,token,Arc::new(move|message|{
            let scene=if message.starts_with("Contrôle du modèle")||message.starts_with("Vérification du modèle"){8}else{9};
            bridge.send(json!({"type":"progress","scene":scene,"title":if scene==8{"Contrôle du modèle local"}else{"Essai de l’intelligence locale"},"detail":message}));
        }),true).await?;
        ensure!(!token.is_cancelled(), "Installation interrompue.");
        result["edition"] = json!(owned::EDITION);
        result["application_sha256"] = json!(receipt.sha256);
        result["installateur_sha256"] = json!(installer_sha);
        result["ouverture"] = json!(false);
        result["fichiers"] = json!(list.files.len());
        result["poids_empruntes"] = json!(borrow);
        let evidence = self
            .data
            .join(format!("installation-{}.json", platform::id()));
        let context = checked_calibration(&result, &evidence)?;
        let profile = Calibration {
            edition: owned::EDITION.into(),
            model,
            context,
            cpu: result["backend"] == "CPU",
        };
        policy::write_new(
            &tmp.0.join(owned::CALIBRATION),
            &serde_json::to_vec(&profile)?,
        )?;
        ensure!(
            calibrated(&tmp.0) == Some((model, context, profile.cpu)),
            "Paramètres de démarrage illisibles."
        );
        {
            let mut state = self.state.lock().unwrap();
            ensure!(!token.is_cancelled(), "Installation interrompue.");
            *state = RunState::Activating;
        }
        self.bridge.send(json!({"type":"progress","scene":9,"title":"Création des raccourcis","detail":"Les trois échanges sont validés."}));
        // La qualification peut durer plusieurs minutes. Je refuse de remplacer
        // une version devenue plus récente pendant ce délai.
        maintenance::authorize(dir, self.diagnostic, update)?;
        let mut registration = (!self.diagnostic).then(|| owned::Registration::capture(dir));
        let active = owned::Activation::switch(dir, &tmp.0)?;
        let real = dir.join(owned::APP);
        let installed = ModelPath {
            model,
            weights: path.weights,
            engine: real.join("moteur"),
        };
        ensure!(
            installed.present() && real.join(owned::APPLICATION).is_file(),
            "Vérification finale incomplète."
        );
        let opened: Result<()> = async {
            if let Some(snapshot) = registration.as_mut() {
                snapshot.apply(shortcut)?;
                self.bridge.send(json!({"type":"progress","scene":9,"title":"Ouverture d’Issou.AI","detail":"J’attends la fenêtre et le moteur local…"}));
                handoff::launch(&real).await?;
            } else {
                owned::register(dir, shortcut, true)?;
            }
            Ok(())
        }.await;
        if let Err(e) = opened {
            drop(active);
            if let Some(snapshot) = registration {
                snapshot
                    .restore()
                    .with_context(|| format!("{e:#} · Restauration des raccourcis incomplète"))?;
            }
            return Err(e);
        }
        result["ouverture"] = json!(!self.diagnostic);
        if let Some(snapshot) = registration
            && let Err(e) = snapshot.release_previous_reminders()
        {
            result["anciensRappels"] = json!(e.to_string());
        }
        if let Err(e) = active.commit() {
            result["nettoyage"] = json!(e.to_string());
        }
        if let Err(e) = policy::write_new(&evidence, &serde_json::to_vec_pretty(&result)?) {
            result["rapport"] = json!(e.to_string());
        }
        Ok(result)
    }
}

impl Controller for Installer {
    fn receive(&self, v: Value) -> Result<()> {
        let s = &self.0;
        match v["action"].as_str().unwrap_or_default() {
            "ready" => {
                let root = s.current();
                let maintenance = maintenance::detect(&root, s.diagnostic)?;
                s.bridge
                    .send(json!({"type":"welcome","version":owned::PUBLIC_VERSION,
                    "pilot":s.diagnostic,"maintenance":maintenance}));
            }
            "inspect" => s.inspect()?,
            "voiceStatus" => {
                // L’installateur n’ouvre aucun périphérique et n’exécute pas de commande vocale.
                let mut status = crate::planning::voice::status();
                status["type"] = json!("voiceStatus");
                s.bridge.send(status);
            }
            "choose" if !s.diagnostic => {
                s.idle()?;
                if let Some(parent) = rfd::FileDialog::new()
                    .set_title("Choisir un dossier parent pour Issou.AI")
                    .pick_folder()
                {
                    let root = if parent.file_name().is_some_and(|s| s == "IssouAI") {
                        parent
                    } else {
                        parent.join("IssouAI")
                    };
                    check_folder(&root)?;
                    ensure!(root != s.data, "Conservez le programme séparé des données.");
                    *s.root.lock().unwrap() = root;
                    s.inspect()?;
                }
            }
            "install" | "update" => s.begin(
                serde_json::from_value(v["model"].clone())?,
                v["borrow"] == true,
                v["shortcut"] == true,
                v["action"] == "update",
            )?,
            "pause" => {
                if let RunState::Running(c) = &*s.state.lock().unwrap() {
                    c.cancel()
                }
            }
            "remove" if !s.diagnostic => {
                s.idle()?;
                if crate::desktop::ask_native(
                    "Retirer Issou.AI ?",
                    "Le programme et les raccourcis seront retirés. Les conversations et les créations resteront accessibles sur le disque.",
                ) {
                    let models = crate::desktop::ask_native(
                        "Modèles de langage",
                        "Supprimer aussi les modèles téléchargés dans cette installation ? Les poids empruntés resteront intacts.",
                    );
                    owned::remove(&s.current(), models, false)?;
                    s.bridge.send(json!({"type":"removed"}));
                }
            }
            "openDir" => crate::desktop::directory(&s.current())?,
            "evidence" => crate::desktop::directory(&s.data)?,
            _ => bail!("Action inconnue pour l’installateur."),
        }
        Ok(())
    }
    fn shutdown(&self) {
        if let RunState::Running(c) = &*self.0.state.lock().unwrap() {
            c.cancel();
        }
    }
    fn allow_close(&self) -> bool {
        let state = self.0.state.lock().unwrap();
        match &*state {
            RunState::Running(c) => {
                c.cancel();
                false
            }
            RunState::Activating => false,
            _ => true,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn calibration_reservee_aux_fenetres_confirmees() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let evidence = tmp.path().join("installation-essai.json");
        let mut rapport = json!({"contexte_demande":8192,"contexte_confirme":false,"contexte":null,"ouverture":false});
        assert!(checked_calibration(&rapport, &evidence).is_err());
        assert_eq!(
            serde_json::from_slice::<Value>(&fs::read(evidence)?)?,
            rapport
        );
        rapport["contexte"] = json!(8192);
        assert!(calibration_context(&rapport).is_err());
        rapport["contexte_confirme"] = json!(true);
        assert_eq!(calibration_context(&rapport)?, 8192);
        rapport["contexte"] = json!(4096);
        assert!(calibration_context(&rapport).is_err());
        rapport["contexte_demande"] = json!(4096);
        assert_eq!(calibration_context(&rapport)?, 4096);
        Ok(())
    }

    #[test]
    fn reparation_retient_le_modele_et_le_contexte_eprouves() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        let models = policy::checked_dir(root, "modeles")?;
        let suggested = |saved| suggested_model(root, saved, owned::EDITION, Model::Large);
        assert_eq!(suggested(None), Model::Large);
        fs::write(models.join(Model::Small.asset().name), b"petit")?;
        assert_eq!(suggested(None), Model::Small);
        fs::write(models.join(Model::Large.asset().name), b"grand")?;
        let dir = policy::checked_dir(root, owned::APP)?;
        let calibration = dir.join(owned::CALIBRATION);
        for (edition, context, valid) in [
            ("ancien", 4096, false),
            (owned::EDITION, 65536, false),
            (owned::EDITION, 4096, true),
        ] {
            fs::write(
                &calibration,
                serde_json::to_vec(&Calibration {
                    edition: edition.into(),
                    context,
                    model: Model::Small,
                    cpu: true,
                })?,
            )?;
            assert_eq!(
                calibrated(&dir),
                valid.then_some((Model::Small, 4096, true))
            );
        }
        assert_eq!(suggested(None), Model::Small);
        assert_eq!(suggested(Some(Model::Large)), Model::Large);
        fs::write(&calibration, b"incomplet")?;
        assert!(calibrated(&dir).is_none());
        Ok(())
    }
    #[test]
    fn choix_des_modeles_compte_seulement_les_octets_manquants() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        let dir = policy::checked_dir(root, "modeles")?;
        let light = Model::Light.asset();
        let (_, part) = download::paths(&dir, light)?;
        fs::write(&part, b"abcd")?;
        let choices = json!(model_choices(&dir, true)?);
        let choices = choices.as_array().unwrap();
        assert_eq!(choices.len(), Model::ALL.len());
        let choice = |model| choices.iter().find(|c| c["id"] == json!(model)).unwrap();
        assert_eq!(choice(Model::Light)["need"], light.size - 4);
        assert_eq!(choice(Model::Large)["need"], Model::Large.asset().size);
        assert_eq!(choice(Model::Small)["need"], 0);
        assert_eq!(choice(Model::Small)["borrow"], true);
        assert_eq!(choice(Model::Light)["borrow"], false);
        assert_eq!(choice(Model::Light)["name"], Model::Light.title());
        assert_eq!(choice(Model::Light)["size"], light.size);
        // Des fichiers témoins suffisent à vérifier la reprise du choix.
        fs::write(dir.join(light.name), b"poids")?;
        assert_eq!(
            suggested_model(root, None, "ancien", Model::Large),
            Model::Light
        );
        fs::write(dir.join(Model::Large.asset().name), b"poids")?;
        let app = policy::checked_dir(root, owned::APP)?;
        fs::write(
            app.join(owned::CALIBRATION),
            serde_json::to_vec(&Calibration {
                edition: "ancien".into(),
                model: Model::Light,
                context: 4096,
                cpu: true,
            })?,
        )?;
        assert_eq!(
            suggested_model(root, None, "ancien", Model::Large),
            Model::Light
        );
        assert_eq!(calibrated(&app), None);
        Ok(())
    }

    #[test]
    fn recommandation_tient_compte_du_disque_et_des_transferts_en_cours() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let dir = temp.path();
        let small = Model::Small.asset();
        let ram = 64 * 1024 * 1024 * 1024;
        let choices = model_choices(dir, false)?;
        assert_eq!(
            recommended(&choices, ram, Model::Large.asset().size),
            Model::Large
        );
        assert_eq!(recommended(&choices, ram, small.size), Model::Small);
        assert_eq!(recommended(&choices, ram, small.size - 1), Model::Light);
        let (_, part) = download::paths(dir, small)?;
        fs::write(part, b"abcd")?;
        assert_eq!(
            recommended(&model_choices(dir, false)?, ram, small.size - 1),
            Model::Small
        );
        assert_eq!(
            recommended(&model_choices(dir, true)?, ram, 0),
            Model::Small
        );
        Ok(())
    }

    #[test]
    fn maintenance_refuse_les_actions_obsoletes_et_preserve_le_dossier() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().join("IssouAI");
        let output = Arc::new(Mutex::new(Value::Null));
        let events = output.clone();
        let mut bridge = crate::bridge::mock();
        bridge.emit = Arc::new(move |message| *events.lock().unwrap() = message);
        let installer = Installer(Arc::new(Setup {
            root: Mutex::new(root.clone()),
            package: Package {
                bytes: b"",
                sha: "",
            },
            borrow: None,
            state: Mutex::new(RunState::Idle),
            bridge,
            diagnostic: false,
            data: tmp.path().into(),
        }));
        let welcome = || -> Result<Value> {
            installer.receive(json!({"action":"ready"}))?;
            Ok(output.lock().unwrap()["maintenance"].clone())
        };
        let update = json!({"action":"update", "model":"light", "borrow":false});
        assert!(welcome()?.is_null());
        assert!(installer.receive(update.clone()).is_err());
        owned::init(&root)?;
        assert!(welcome()?.is_null());
        let program = policy::checked_dir(&root, owned::APP)?;
        let index = program.join("index.json");
        let write = |v: &str, edition: &str| {
            let manifest = json!({
                "version":v, "edition":edition, "files":[
                    {"path":format!("IssouAIV{v}[BETA].exe"),"size":3,"sha256":"0".repeat(64)}
                ]
            });
            fs::write(&index, manifest.to_string())
        };
        write("0.2.0", "beta-20261224.7")?;
        let old = welcome()?;
        assert_eq!(old["status"], "update");
        assert_eq!(old["installedVersion"], "V0.2.0 bêta");
        assert_eq!(old["installedEdition"], "beta-20261224.7");
        assert_eq!(old["edition"], owned::EDITION);
        assert_eq!(old["dir"], json!(root));
        let external = tmp.path().join(Model::Small.asset().name);
        fs::write(&external, b"emprunt")?;
        fs::write(
            program.join("modele-local.txt"),
            external.to_string_lossy().as_bytes(),
        )?;
        let models = policy::checked_dir(&root, "modeles")?;
        fs::write(models.join(Model::Large.asset().name), b"local")?;
        fs::write(
            program.join(owned::CALIBRATION),
            serde_json::to_vec(&Calibration {
                edition: "beta-20261224.7".into(),
                model: Model::Small,
                context: 4096,
                cpu: true,
            })?,
        )?;
        installer.receive(json!({"action":"inspect"}))?;
        let info = output.lock().unwrap().clone();
        assert_eq!(info["type"], "inspection");
        assert_eq!(info["maintenance"], old);
        assert_eq!(info["suggested"], "small");
        assert_eq!(info["borrow"], true);
        assert_eq!(info["models"].as_array().unwrap().len(), Model::ALL.len());
        assert!(
            installer
                .receive(json!({"action":"update","model":"light","borrow":true}))
                .is_err()
        );
        assert!(
            installer
                .receive(json!({"action":"update","model":"small","borrow":false}))
                .is_err()
        );
        maintenance::authorize(&root, false, true)?;
        assert!(
            installer
                .receive(json!({"action":"install","model":"small"}))
                .is_err()
        );
        write(env!("CARGO_PKG_VERSION"), owned::EDITION)?;
        assert_eq!(welcome()?["status"], "current");
        assert!(installer.receive(update.clone()).is_err());
        write("99.0.0", "beta-20261224.1")?;
        assert_eq!(welcome()?["status"], "newer");
        assert!(installer.receive(update.clone()).is_err());
        fs::write(&index, b"incomplet")?;
        assert_eq!(welcome()?["status"], "unknown");
        assert_eq!(welcome()?["canRemove"], false);
        assert!(installer.receive(update).is_err());
        assert!(installer.allow_close());
        assert_eq!(fs::read(index)?, b"incomplet");
        assert_eq!(fs::read(external)?, b"emprunt");
        Ok(())
    }
    #[test]
    fn images_suivent_les_octets() {
        for (n, expected) in [
            (0, 4),
            (24, 4),
            (25, 5),
            (56, 6),
            (64, 6),
            (85, 7),
            (100, 7),
        ] {
            assert_eq!(transfer_scene(n, 100), expected)
        }
    }
    #[test]
    #[ignore = "Vrai paquet de distribution et raccourci de test isolé"]
    fn reparation_paquet_et_retrait_isole() -> Result<()> {
        let target = std::env::current_dir()?.join("target");
        let archive = target.join("issou-package.zip");
        let bytes = Box::leak(fs::read(&archive)?.into_boxed_slice());
        let hash = Box::leak(format!("{:x}", Sha256::digest(&*bytes)).into_boxed_str());
        let pkg = Package { bytes, sha: hash };
        let tmp = tempfile::tempdir_in(&target)?;
        let root = tmp.path().join("Réparation à l’essai").join("IssouAI");
        let c = CancellationToken::new();
        let owner = owned::init(&root)?;
        let models = policy::checked_dir(&root, "modeles")?;
        let tiny = models.join("exemple.gguf");
        fs::write(&tiny, b"abc")?;
        let external = tmp.path().join("notes utilisateur.txt");
        fs::write(&external, b"conserver")?;
        let current = root.join(owned::APP);
        let stage1 = policy::checked_dir(&root, "lot1")?;
        let manifest = stage(&stage1, pkg, &c)?;
        let files_count = manifest.files.len();
        assert!(
            manifest
                .files
                .iter()
                .any(|e| e.path == "integrations/unreal/issou_unreal.py")
        );
        assert!(
            manifest
                .files
                .iter()
                .any(|e| e.path == "integrations/blender/issou_blender.py")
        );
        assert!(
            !manifest
                .files
                .iter()
                .any(|e| e.path.ends_with(".gguf") || e.path.contains("developpement.txt"))
        );
        owned::Activation::switch(&root, &stage1)?.commit()?;
        owned::register(&root, true, true)?;
        assert!(root.join("Issou.AI.lnk").is_file());
        let dll = manifest
            .files
            .iter()
            .find(|f| f.path.starts_with("moteur/") && f.path.ends_with(".dll"))
            .unwrap();
        fs::remove_file(current.join(&dll.path))?;
        assert!(owned::verify(&current, &c).is_err());
        let stage2 = policy::checked_dir(&root, "lot2")?;
        stage(&stage2, pkg, &c)?;
        owned::Activation::switch(&root, &stage2)?.commit()?;
        owned::register(&root, true, true)?;
        assert!(current.join(&dll.path).is_file());
        assert_eq!(owned::verify(&current, &c)?.files.len(), files_count);
        assert_eq!(owned::owner(&root)?.id, owner.id);
        assert_eq!(fs::read(&tiny)?, b"abc");
        owned::remove(&root, false, true)?;
        assert!(!current.exists() && !root.join("Issou.AI.lnk").exists());
        assert_eq!(fs::read(&tiny)?, b"abc");
        assert_eq!(fs::read(external)?, b"conserver");
        println!("ISSOU_REPARATION_OK · {files_count} fichiers, {}", dll.path);
        Ok(())
    }
    #[test]
    fn aucun_paquet_invalide() {
        let d = tempfile::tempdir().unwrap();
        assert!(
            stage(
                d.path(),
                Package {
                    bytes: b"ab",
                    sha: "faux"
                },
                &CancellationToken::new()
            )
            .is_err()
        );
        assert_eq!(fs::read_dir(d.path()).unwrap().count(), 0);
    }
}
