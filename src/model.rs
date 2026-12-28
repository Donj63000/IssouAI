//! Je ne charge que des poids et des exécutables dont je connais l'origine.
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Copy, Clone, Serialize, Deserialize, Eq, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Model {
    #[default]
    Large,
    Small,
    Light,
}

#[derive(Clone, Copy, Debug)]
pub struct Asset {
    pub name: &'static str,
    pub size: u64,
    pub sha: &'static str,
    pub url: &'static str,
}

impl Model {
    pub const ALL: [Self; 3] = [Self::Large, Self::Small, Self::Light];

    pub fn asset(self) -> Asset {
        match self {
            Self::Large => Asset {
                name: "Qwen3.8-27B-UD-Q4_K_M.gguf",
                size: 16_564_259_744,
                sha: "1bce504dfecd84153666928a41d8a66706f0158d3a317bc5196b72819d7dc529",
                url: "https://huggingface.co/unsloth/Qwen3.8-27B-GGUF/resolve/acb953b129cc8c4f412388eef58489503e5eabe8/Qwen3.8-27B-UD-Q4_K_M.gguf",
            },
            Self::Small => Asset {
                name: "Qwen3.5-9B-Q4_K_M.gguf",
                size: 5_680_522_464,
                sha: "03b74727a860a56338e042c4420bb3f04b2fec5734175f4cb9fa853daf52b7e8",
                url: "https://huggingface.co/unsloth/Qwen3.5-9B-GGUF/resolve/3885219b6810b007914f3a7950a8d1b469d598a5/Qwen3.5-9B-Q4_K_M.gguf",
            },
            Self::Light => Asset {
                name: "Qwen3.5-4B-Q4_K_M.gguf",
                size: 2_740_937_888,
                sha: "00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4",
                url: "https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/e87f176479d0855a907a41277aca2f8ee7a09523/Qwen3.5-4B-Q4_K_M.gguf",
            },
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Self::Large => "Qwen 3.8 27B",
            Self::Small => "Qwen 3.5 9B",
            Self::Light => "Qwen 3.5 4B",
        }
    }
}

pub const MANIFEST: &str = include_str!("../resources/llama-b13605.sha256");
pub const MICROSOFT: &str = include_str!("../resources/vc143.sha256");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelPath {
    pub engine: PathBuf,
    pub weights: PathBuf,
    pub model: Model,
}

impl ModelPath {
    // Quand le 9B est emprunté, les autres modèles restent dans le dossier
    // de l'installation. Je ne cherche rien à côté du fichier prêté.
    pub fn for_model(&self, model: Model) -> Self {
        let mut path = self.clone();
        if model != self.model {
            path.model = model;
            if let Some(root) = self.engine.parent().and_then(installed) {
                path.weights = root.join("modeles").join(model.asset().name);
            } else {
                path.weights.set_file_name(model.asset().name);
            }
        }
        path
    }

    pub fn at(root: &Path, model: Model) -> Self {
        Self {
            engine: root.join("moteur"),
            weights: root.join("modeles").join(model.asset().name),
            model,
        }
    }
    pub fn present(&self) -> bool {
        self.engine.join("llama-server.exe").is_file()
            && self
                .weights
                .metadata()
                .is_ok_and(|m| m.is_file() && m.len() == self.model.asset().size)
    }
    pub fn verify(&self, cancel: &CancellationToken, progress: impl Fn(u64, u64)) -> Result<()> {
        verify_engine(&self.engine, cancel)?;
        let asset = self.model.asset();
        verify(&self.weights, asset, cancel, progress)
    }

    // J’utilise uniquement l’en-tête du fichier déjà vérifié. Je ne charge ni
    // les tenseurs ni le vocabulaire pour estimer la mémoire de la fenêtre.
    pub(crate) fn context_info(&self) -> Result<ContextInfo> {
        let mut bytes = Vec::new();
        File::open(&self.weights)?
            .take(128 * 1024)
            .read_to_end(&mut bytes)?;
        Ok(ContextInfo::from_gguf(&bytes).unwrap_or_default())
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ContextInfo {
    pub limit: Option<u32>,
    pub cache_bytes_per_token: Option<u64>,
}

impl ContextInfo {
    // Les fichiers publiés sont des GGUF. Leurs champs scalaires sont
    // placés avant le vocabulaire. Si une valeur manque, je reste prudent au
    // lieu de déduire la capacité du 27B de celle du 9B.
    fn from_gguf(mut bytes: &[u8]) -> Option<Self> {
        fn take<'a>(src: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
            let (field, rest) = src.split_at_checked(n)?;
            *src = rest;
            Some(field)
        }
        fn integer(src: &mut &[u8]) -> Option<u32> {
            Some(u32::from_le_bytes(take(src, 4)?.try_into().ok()?))
        }
        fn length(src: &mut &[u8]) -> Option<usize> {
            usize::try_from(u64::from_le_bytes(take(src, 8)?.try_into().ok()?)).ok()
        }
        fn string<'a>(src: &mut &'a [u8]) -> Option<&'a str> {
            let n = length(src)?;
            std::str::from_utf8(take(src, n)?).ok()
        }
        fn skip(src: &mut &[u8], kind: u32, count: usize) -> Option<()> {
            let width = match kind {
                0 | 1 | 7 => 1,
                2 | 3 => 2,
                4..=6 => 4,
                10..=12 => 8,
                8 => {
                    for _ in 0..count {
                        string(src)?;
                    }
                    return Some(());
                }
                _ => return None,
            };
            take(src, count.checked_mul(width)?)?;
            Some(())
        }

        if take(&mut bytes, 4)? != b"GGUF" || !matches!(integer(&mut bytes)?, 2 | 3) {
            return None;
        }
        let _tensors = length(&mut bytes)?;
        let count = length(&mut bytes)?;
        let mut fields = std::collections::BTreeMap::new();
        let mut architecture = "";
        for _ in 0..count {
            let key = string(&mut bytes)?;
            if key.starts_with("tokenizer.") {
                break;
            }
            match integer(&mut bytes)? {
                4 => {
                    fields.insert(key, integer(&mut bytes)?);
                }
                8 if key == "general.architecture" => architecture = string(&mut bytes)?,
                9 => {
                    let kind = integer(&mut bytes)?;
                    let n = length(&mut bytes)?;
                    skip(&mut bytes, kind, n)?;
                }
                kind => skip(&mut bytes, kind, 1)?,
            }
        }
        let get = |suffix: &str| {
            fields
                .get(format!("{architecture}.{suffix}").as_str())
                .copied()
                .filter(|&n| n > 0)
        };
        // Je compte deux octets par composante de clé et de valeur. Les états
        // des couches récurrentes et les tampons sont couverts par la marge fixe.
        let cache_bytes_per_token = (|| {
            let layers = get("block_count")?.div_ceil(get("full_attention_interval").unwrap_or(1));
            let kv =
                u64::from(get("attention.key_length")?) + u64::from(get("attention.value_length")?);
            (2 * kv)
                .checked_mul(u64::from(get("attention.head_count_kv")?))?
                .checked_mul(u64::from(layers))
        })();
        Some(Self {
            limit: get("context_length"),
            cache_bytes_per_token,
        })
    }
}

pub fn verify_engine(engine: &Path, cancel: &CancellationToken) -> Result<()> {
    for line in MANIFEST.lines().filter(|s| !s.is_empty()) {
        let (sha, name) = line.split_once(' ').context("Manifeste moteur incomplet")?;
        ensure!(
            digest(&engine.join(name), cancel, |_| {})? == sha,
            "Moteur modifié ou endommagé ({name}). Réparez l’installation."
        );
    }
    for f in fs::read_dir(engine)? {
        let f = f?;
        let n = f.file_name().to_string_lossy().to_lowercase();
        if let Some((sha, _)) = MICROSOFT
            .lines()
            .filter_map(|s| s.split_once(' '))
            .find(|(_, name)| *name == n)
        {
            ensure!(
                digest(&f.path(), cancel, |_| {})? == sha,
                "Bibliothèque Microsoft altérée · {n}"
            );
            continue;
        }
        if n.ends_with(".dll")
            && !MANIFEST
                .lines()
                .any(|l| l.split_whitespace().nth(1) == Some(n.as_str()))
        {
            bail!("Bibliothèque inattendue dans le dossier du moteur ({n}).")
        }
    }
    Ok(())
}

#[derive(Debug)]
pub struct Damaged(String);
impl std::fmt::Display for Damaged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Damaged {}

pub fn verify(
    path: &Path,
    asset: Asset,
    cancel: &CancellationToken,
    progress: impl Fn(u64, u64),
) -> Result<()> {
    let size = fs::metadata(path)
        .with_context(|| format!("{} introuvable", asset.name))?
        .len();
    if size != asset.size {
        bail!(Damaged(format!(
            "Taille incorrecte pour {} ({size} octets au lieu de {}).",
            asset.name, asset.size
        )))
    }
    let sum = digest(path, cancel, |pos| progress(pos, size))?;
    if sum != asset.sha {
        bail!(Damaged(format!(
            "Contrôle d’intégrité refusé pour {}. Le fichier ne sera pas utilisé.",
            asset.name
        )))
    }
    Ok(())
}

pub fn digest(path: &Path, cancel: &CancellationToken, progress: impl Fn(u64)) -> Result<String> {
    let mut f = File::open(path).with_context(|| {
        format!(
            "Impossible de lire {}",
            path.file_name().unwrap_or_default().to_string_lossy()
        )
    })?;
    let mut h = Sha256::new();
    let mut buf = vec![0; 1024 * 1024];
    let mut n = 0;
    loop {
        ensure!(!cancel.is_cancelled(), "Vérification interrompue.");
        let len = f.read(&mut buf)?;
        if len == 0 {
            break;
        }
        h.update(&buf[..len]);
        n += len as u64;
        if n % (64 * 1024 * 1024) == 0 {
            progress(n)
        }
    }
    progress(n);
    Ok(format!("{:x}", h.finalize()))
}

pub fn local_data() -> Result<PathBuf> {
    let appdata = std::env::var_os("LOCALAPPDATA").context("Profil Windows indisponible")?;
    Ok(PathBuf::from(appdata).join("IssouAI"))
}

pub fn exe_dir() -> Result<PathBuf> {
    Ok(std::env::current_exe()?
        .parent()
        .context("Dossier de l’exécutable introuvable")?
        .to_owned())
}

// Le raccourci développeur fournit ISSOU_MODELS. Je ne grave aucun chemin personnel dans les binaires.
pub fn installed(exe: &Path) -> Option<PathBuf> {
    let parent = exe.parent()?;
    (exe.file_name()?.to_str()? == "application" && parent.join(".issou-install.json").is_file())
        .then(|| parent.to_owned())
}
fn first_model(root: &Path) -> Model {
    let dir = root.join("modeles");
    Model::ALL
        .into_iter()
        .find(|m| dir.join(m.asset().name).is_file())
        .unwrap_or_default()
}

pub fn from_installation(exe: &Path, root: &Path) -> ModelPath {
    if let Ok(bytes) = crate::policy::bounded(&exe.join("modele-local.txt"), 1024) {
        if let Ok(raw) = String::from_utf8(bytes) {
            let path = PathBuf::from(raw);
            if path.is_absolute()
                && path
                    .file_name()
                    .is_some_and(|s| s == Model::Small.asset().name)
                && path.is_file()
            {
                return ModelPath {
                    engine: exe.join("moteur"),
                    weights: path,
                    model: Model::Small,
                };
            }
        }
    }
    let mut m = ModelPath::at(root, first_model(root));
    m.engine = exe.join("moteur");
    m
}
pub fn discover() -> Result<ModelPath> {
    if let Some(root) = installed(&exe_dir()?) {
        return Ok(from_installation(&exe_dir()?, &root));
    }
    if let Some(path) = std::env::var_os("ISSOU_MODELS") {
        return Ok(ModelPath::at(Path::new(&path), Model::Small));
    }
    let exe = exe_dir()?;
    if exe.join("moteur/llama-server.exe").is_file() {
        return Ok(ModelPath::at(&exe, first_model(&exe)));
    }
    // Repérage uniquement depuis un checkout de développement, jamais depuis une installation.
    for dir in exe.ancestors().take(4) {
        if dir.join("Cargo.toml").is_file() && dir.join("src/model.rs").is_file() {
            if let Some(parent) = dir.parent() {
                let Ok(rel) = fs::read_to_string(dir.join("resources/developpement.txt")) else {
                    continue;
                };
                let Ok(()) = crate::policy::relative(rel.trim()) else {
                    continue;
                };
                let small = ModelPath::at(&parent.join(rel.trim()), Model::Small);
                if small.present() {
                    return Ok(small);
                }
            }
        }
    }
    Ok(ModelPath::at(&exe, Model::Large))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fenetre_gguf_et_cache_des_couches_completes() {
        fn string(blob: &mut Vec<u8>, value: &str) {
            blob.extend((value.len() as u64).to_le_bytes());
            blob.extend(value.as_bytes());
        }
        let mut bytes = b"GGUF".to_vec();
        bytes.extend(3u32.to_le_bytes());
        bytes.extend(0u64.to_le_bytes());
        bytes.extend(8u64.to_le_bytes());
        string(&mut bytes, "general.architecture");
        bytes.extend(8u32.to_le_bytes());
        string(&mut bytes, "qwen35");
        string(&mut bytes, "general.tags");
        bytes.extend(9u32.to_le_bytes());
        bytes.extend(8u32.to_le_bytes());
        bytes.extend(1u64.to_le_bytes());
        string(&mut bytes, "texte");
        for (field, n) in [
            ("context_length", 262_144u32),
            ("block_count", 32),
            ("attention.head_count_kv", 4),
            ("attention.key_length", 256),
            ("attention.value_length", 256),
            ("full_attention_interval", 4),
        ] {
            string(&mut bytes, &format!("qwen35.{field}"));
            bytes.extend(4u32.to_le_bytes());
            bytes.extend(n.to_le_bytes());
        }
        let info = ContextInfo::from_gguf(&bytes).unwrap();
        assert_eq!(info.limit, Some(262_144));
        assert_eq!(info.cache_bytes_per_token, Some(32_768));
        assert!(ContextInfo::from_gguf(&bytes[..bytes.len() - 1]).is_none());
        bytes[24..32].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(ContextInfo::from_gguf(&bytes).is_none());
        assert!(ContextInfo::from_gguf(b"abc").is_none());
    }

    #[test]
    fn fichiers_absents_tronques_ou_alteres() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("fichier");
        let a = Asset {
            name: "essai",
            size: 3,
            sha: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            url: "",
        };
        let cancel = CancellationToken::new();
        let check = || verify(&p, a, &cancel, |_, _| {});
        assert!(check().is_err());
        for body in ["ab", "abcd", "bad"] {
            fs::write(&p, body).unwrap();
            assert!(check().is_err())
        }
        fs::write(&p, "abc").unwrap();
        check().unwrap();
        cancel.cancel();
        assert!(check().is_err());
    }
    #[test]
    fn le_pret_du_9b_ne_deplace_pas_les_autres_modeles() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        let exe = root.join("application");
        fs::create_dir(&exe)?;
        fs::write(root.join(".issou-install.json"), b"{}")?;
        let weights = root.join(Model::Small.asset().name);
        fs::write(&weights, b"essai")?;
        fs::write(exe.join("modele-local.txt"), weights.to_str().unwrap())?;
        let path = from_installation(&exe, root);
        assert_eq!(path.for_model(Model::Small).weights, weights);
        for m in [Model::Light, Model::Large] {
            assert_eq!(path.for_model(m).weights, ModelPath::at(root, m).weights);
        }
        Ok(())
    }

    #[test]
    fn installation_legere_et_compatibilite_des_modeles() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        let exe = root.join("application");
        fs::create_dir(root.join("modeles"))?;
        for (m, id) in [
            (Model::Light, "light"),
            (Model::Small, "small"),
            (Model::Large, "large"),
        ] {
            let path = ModelPath::at(root, m);
            fs::write(&path.weights, b"essai")?;
            let local = from_installation(&exe, root);
            assert_eq!(local.model, m);
            assert_eq!(local.weights, path.weights);
            assert_eq!(local.engine, exe.join("moteur"));
            assert!(!local.present());
            assert_eq!(serde_json::to_value(m)?, id);
        }
        Ok(())
    }

    #[test]
    fn manifeste_coherent() {
        assert_eq!(MANIFEST.lines().count(), 31);
        for l in MANIFEST.lines() {
            let (s, n) = l.split_once(' ').unwrap();
            assert_eq!(s.len(), 64);
            assert_eq!(Path::new(n).components().count(), 1);
        }
        for m in Model::ALL {
            let a = m.asset();
            assert!(a.url.ends_with(a.name));
            assert_eq!(a.sha.len(), 64)
        }
    }
}
