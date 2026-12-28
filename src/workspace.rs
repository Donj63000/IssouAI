//! Les projets sont sélectionnés par l'utilisateur. Un chemin venant du modèle
//! reste relatif à cette sélection, y compris quand une permission a été ajoutée.
use crate::{platform, policy, storage};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{ErrorKind, Read},
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    path::{Component, Path, PathBuf, Prefix},
};
use windows_sys::Win32::Storage::FileSystem::*;

mod journal;
mod patch;
mod profile;
#[cfg(test)]
mod tests;

const FILE_LIMIT: usize = 1_048_576;
const PAGE: usize = 100;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Grant {
    pub id: String,
    pub name: String,
    pub root: PathBuf,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub root: PathBuf,
    pub level: String,
    pub grants: Vec<Grant>,
    // Ces deux valeurs restent exclusivement du côté Rust. Restaurer l'état
    // d'un fil ne permet pas de reconstituer des permissions caduques.
    #[serde(skip)]
    data: PathBuf,
    #[serde(skip)]
    epoch: String,
    // Ce mode n'est jamais enregistré et ne permet pas de publier un patch.
    #[serde(skip)]
    inspection: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    pub path: String,
    pub revision: String,
    pub content: Option<String>,
}

fn digest(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}

fn information(file: &File) -> Result<BY_HANDLE_FILE_INFORMATION> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // Le fichier reste ouvert durant la lecture de ses propres attributs.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    ensure!(
        info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT == 0,
        "Lien, jonction ou fichier redirigé refusé."
    );
    Ok(info)
}

fn pin(path: &Path) -> Result<File> {
    // Je conserve ce handle sans partage de suppression jusqu'à la fin de
    // l'opération pour empêcher le remplacement du répertoire sous mes pieds.
    let f = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)?;
    ensure!(
        information(&f)?.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0,
        "Le dossier a été remplacé par un fichier."
    );
    Ok(f)
}

fn directory(path: &Path) -> Result<(PathBuf, Vec<File>)> {
    ensure!(
        path.is_absolute()
            && matches!(path.components().next(),
        Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))),
        "Choisis un dossier sur un disque local."
    );
    let mut current = PathBuf::new();
    let mut guards = Vec::new();
    for part in path.components() {
        match part {
            Component::Prefix(_) | Component::RootDir => current.push(part),
            Component::Normal(name) if name.to_str().is_some_and(policy::leaf) => {
                current.push(name);
                guards.push(pin(&current).context("Dossier déplacé, redirigé ou inaccessible.")?);
            }
            _ => bail!("Chemin du dossier non autorisé."),
        }
    }
    ensure!(!guards.is_empty(), "Choisis un sous-dossier du disque.");
    let real = fs::canonicalize(&current)?;
    let s = real.to_str().context("Nom de dossier illisible.")?;
    let plain = PathBuf::from(s.strip_prefix(r"\\?\").unwrap_or(s));
    ensure!(
        matches!(plain.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_))),
        "Le dossier doit rester sur un disque local."
    );
    Ok((plain, guards))
}

fn identity(path: &Path, guard: &File) -> Result<String> {
    let info = information(guard)?;
    let birth = info.ftCreationTime;
    let input = format!(
        "{}|{}|{}|{}|{}|{}",
        path.to_string_lossy().to_lowercase(),
        info.dwVolumeSerialNumber,
        info.nFileIndexHigh,
        info.nFileIndexLow,
        birth.dwHighDateTime,
        birth.dwLowDateTime
    );
    Ok(digest(input.as_bytes())[..24].to_owned())
}

fn overlaps(a: &Path, b: &Path) -> bool {
    let a = PathBuf::from(a.to_string_lossy().to_lowercase());
    let b = PathBuf::from(b.to_string_lossy().to_lowercase());
    a.starts_with(&b) || b.starts_with(&a)
}

fn protected(name: &str) -> bool {
    let s = name.to_lowercase();
    let s = s.as_str();
    matches!(
        s,
        ".git"
            | ".hg"
            | ".svn"
            | ".ssh"
            | ".gnupg"
            | ".aws"
            | ".azure"
            | ".kube"
            | ".codex"
            | ".docker"
            | ".pypirc"
            | ".npmrc"
            | ".netrc"
            | "_netrc"
            | ".git-credentials"
            | "node_modules"
            | "target"
            | ".venv"
            | "__pycache__"
            | ".gradle"
            | ".idea"
            | "id_rsa"
            | "id_ed25519"
            | "id_ecdsa"
            | "ntuser.dat"
            | ".issou-install.json"
            | "system volume information"
            | "$recycle.bin"
    ) || s.starts_with(".issou-tx-")
        || s == ".env"
        || s.starts_with(".env.")
        || s.ends_with(".env")
        || s.starts_with("credentials")
        || s.starts_with("secrets.")
        || matches!(
            s.rsplit('.').next(),
            Some(
                "pfx"
                    | "p12"
                    | "pem"
                    | "key"
                    | "kdbx"
                    | "jks"
                    | "keystore"
                    | "der"
                    | "sqlite"
                    | "sqlite3"
                    | "db"
                    | "gguf"
                    | "exe"
                    | "dll"
                    | "pdb"
                    | "sys"
                    | "so"
                    | "dylib"
                    | "zip"
                    | "7z"
                    | "rar"
                    | "jpg"
                    | "png"
                    | "jpeg"
                    | "webp"
                    | "gif"
                    | "ico"
                    | "mp4"
                    | "pdf"
                    | "bin"
            )
        )
}

fn allowed(name: &str) -> bool {
    policy::leaf(name)
        && !protected(name)
        && !name
            .as_bytes()
            .windows(2)
            .any(|p| p[0] == b'~' && p[1].is_ascii_digit())
}

fn check_text(content: &str) -> Result<()> {
    ensure!(
        content.len() <= FILE_LIMIT
            && !content
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t' | '\x0c')),
        "Fichier binaire ou texte trop volumineux."
    );
    ensure!(
        !content.lines().any(|line| {
            (line.contains("-----BEGIN ") && line.contains("PRIVATE KEY-----"))
                || line.split_whitespace().any(|part| {
                    let token = part.trim_start_matches(['\'', '"', '`']);
                    token.len() > 24
                        && ["ghp_", "github_pat_", "sk-proj-", "AKIA", "xoxb-"]
                            .iter()
                            .any(|m| token.starts_with(m))
                })
        }),
        "Clé privée ou jeton détecté. Ce fichier est protégé."
    );
    Ok(())
}

fn bytes(path: &Path, limit: usize) -> Result<Option<Vec<u8>>> {
    let f = match OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
    {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        result => result?,
    };
    let info = information(&f)?;
    ensure!(
        info.nNumberOfLinks == 1 && f.metadata()?.is_file(),
        "Lien physique ou dossier refusé."
    );
    ensure!(
        f.metadata()?.len() <= limit as u64,
        "Fichier trop volumineux."
    );
    let mut out = Vec::new();
    f.take(limit as u64 + 1).read_to_end(&mut out)?;
    ensure!(out.len() <= limit, "Le fichier a changé de taille.");
    Ok(Some(out))
}

fn text(path: &Path) -> Result<Option<String>> {
    let Some(data) = bytes(path, FILE_LIMIT)? else {
        return Ok(None);
    };
    let value = String::from_utf8(data).context("Ce fichier n'est pas un texte UTF-8.")?;
    check_text(&value)?;
    Ok(Some(value))
}

struct Location {
    path: PathBuf,
    missing: Vec<PathBuf>,
    _guards: Vec<File>,
}

impl Project {
    fn location(&self, relative: &str, folder: bool) -> Result<Location> {
        let (root, id, rel) = if let Some(ext) = relative.strip_prefix('@') {
            ensure!(self.level == "extended", "Accès étendu désactivé.");
            let (id, suffix) = ext.split_once('/').unwrap_or((ext, ""));
            let g = self
                .grants
                .iter()
                .find(|g| g.id == id)
                .context("Dossier supplémentaire non autorisé.")?;
            (&g.root, &g.id, suffix)
        } else {
            (&self.root, &self.id, relative)
        };
        ensure!(
            relative.len() <= 1024 && !relative.ends_with('/') && (folder || !rel.is_empty()),
            "Chemin relatif attendu."
        );
        let (mut path, mut guards) = directory(root)?;
        ensure!(
            path == *root && identity(&path, guards.last().unwrap())? == *id,
            "L'identité du dossier a changé. Sélectionne à nouveau le projet."
        );
        let mut missing = vec![];
        if !rel.is_empty() {
            let parts: Vec<_> = rel.split('/').collect();
            ensure!(
                parts.len() <= 40 && parts.iter().all(|n| allowed(n)),
                "Chemin protégé ou invalide."
            );
            for (i, part) in parts.iter().enumerate() {
                path.push(part);
                if folder || i + 1 < parts.len() {
                    match pin(&path) {
                        Ok(f) => guards.push(f),
                        Err(e)
                            if !folder
                                && e.downcast_ref::<std::io::Error>()
                                    .is_some_and(|e| e.kind() == ErrorKind::NotFound) =>
                        {
                            missing.push(path.clone())
                        }
                        Err(e) => return Err(e),
                    }
                }
            }
        }
        Ok(Location {
            path,
            missing,
            _guards: guards,
        })
    }

    pub fn list(&self, path: &str, offset: usize) -> Result<Value> {
        let _guard = self.authorize_read()?;
        let location = self.location(path, true)?;
        let mut sorted = BTreeMap::new();
        for item in fs::read_dir(&location.path)? {
            let item = item?;
            let Ok(name) = item.file_name().into_string() else {
                continue;
            };
            if !allowed(&name) || path.is_empty() && name.starts_with('@') {
                continue;
            }
            let meta = item.metadata()?;
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                continue;
            }
            let dir = meta.is_dir();
            let rel = if path.is_empty() {
                name.clone()
            } else {
                format!("{path}/{name}")
            };
            sorted.insert(
                (!dir, name.to_lowercase(), name.clone()),
                json!({"name":name,"path":rel,"dir":dir}),
            );
            if sorted.len() > offset.saturating_add(PAGE + 1) {
                sorted.pop_last();
            }
        }
        let more = sorted.len() > offset.saturating_add(PAGE);
        let entries: Vec<_> = sorted.into_values().skip(offset).take(PAGE).collect();
        Ok(json!({"path":path,"entries":entries,"more":more}))
    }

    pub fn read(&self, path: &str) -> Result<Value> {
        let _guard = self.authorize_read()?;
        let location = self.location(path, false)?;
        let content = text(&location.path)?.context("Fichier absent.")?;
        let revision = digest(content.as_bytes());
        Ok(json!({"path":path,"content":content,"revision":revision}))
    }
}
