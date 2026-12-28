//! Les droits, les reçus de patch et le journal restent dans le profil privé.
//! Je protège ces données avec le compte Windows, indépendamment du dépôt.
use super::*;
use std::ptr::{null, null_mut};
use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};

const MAX_RECORD: usize = 32 * 1024 * 1024;
const ACCESS: &str = "droits.bin";
const TABS: &str = "onglets.bin";
const MAX_TABS: usize = 12;

#[derive(Serialize, Deserialize)]
struct Record {
    project: Project,
    epoch: String,
}

pub(super) struct Profile {
    dir: PathBuf,
    _lock: File,
    _guards: Vec<File>,
}

// DPAPI rattache les données au compte Windows courant. Le rôle du fichier
// et son projet font partie de la vérification pour refuser une substitution.
fn protect(input: &[u8], context: &[u8], encrypt: bool) -> Result<Vec<u8>> {
    fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB {
            cbData: data.len() as u32,
            pbData: data.as_ptr().cast_mut(),
        }
    }
    ensure!(
        !input.is_empty() && input.len() <= MAX_RECORD,
        "Enregistrement de projet invalide."
    );
    let mut output = CRYPT_INTEGER_BLOB::default();
    // Les deux tranches sont conservées jusqu'au retour de l'API synchrone.
    // La mémoire de sortie allouée par Windows est libérée exclusivement par LocalFree.
    unsafe {
        let ok = if encrypt {
            CryptProtectData(
                &blob(input),
                null(),
                &blob(context),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &blob(input),
                null_mut(),
                &blob(context),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 {
            return Err(std::io::Error::last_os_error())
                .context("État du projet altéré ou inaccessible pour ce compte Windows.");
        }
        let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData.cast());
        ensure!(
            bytes.len() <= MAX_RECORD,
            "Enregistrement de projet trop volumineux."
        );
        Ok(bytes)
    }
}

impl Profile {
    fn open(data: &Path, id: &str, create: bool) -> Result<Self> {
        Self::open_mode(data, id, create, false)
    }

    fn open_mode(data: &Path, id: &str, create: bool, inspection: bool) -> Result<Self> {
        ensure!(storage::valid_id(id), "Identifiant de projet invalide.");
        let (mut dir, mut guards) = directory(data)?;
        for part in ["Espaces", id] {
            dir.push(part);
            if create {
                match fs::create_dir(&dir) {
                    Err(e) if e.kind() == ErrorKind::AlreadyExists => (),
                    r => r?,
                }
            }
            guards.push(pin(&dir)?);
        }
        // Un seul écrivain, y compris si un second processus démarre sur le même profil.
        let lock = OpenOptions::new()
            .read(true)
            .write(!inspection)
            .create(!inspection)
            .truncate(false)
            .share_mode(0)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(dir.join("verrou"))
            .context("Un autre accès au projet est en cours.")?;
        ensure!(
            information(&lock)?.nNumberOfLinks == 1,
            "Verrou de projet redirigé."
        );
        Ok(Self {
            dir,
            _lock: lock,
            _guards: guards,
        })
    }
    pub(super) fn read<T: serde::de::DeserializeOwned>(&self, file: &str) -> Result<Option<T>> {
        let path = self.dir.join(file);
        let Some(bytes) = bytes(&path, MAX_RECORD)? else {
            return Ok(None);
        };
        let key = path.to_string_lossy().to_lowercase();
        let data = protect(&bytes, key.as_bytes(), false)?;
        Ok(Some(serde_json::from_slice(&data)?))
    }
    pub(super) fn write<T: Serialize>(&self, file: &str, value: &T) -> Result<()> {
        let path = self.dir.join(file);
        let key = path.to_string_lossy().to_lowercase();
        let output = protect(&serde_json::to_vec(value)?, key.as_bytes(), true)?;
        let tmp = self.dir.join(format!(".{}.tmp", platform::id()));
        if let Err(e) = policy::write_new(&tmp, &output) {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
        // Le fichier temporaire est unique et sur le même volume que la destination.
        let ok = unsafe {
            MoveFileExW(
                platform::wide(&tmp).as_ptr(),
                platform::wide(&path).as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };
        if ok == 0 {
            let e = std::io::Error::last_os_error();
            let _ = fs::remove_file(&tmp);
            return Err(e).context("Impossible d'enregistrer l'état du projet.");
        }
        Ok(())
    }
    pub(super) fn remove(&self, file: &str) -> Result<()> {
        let path = self.dir.join(file);
        policy::regular(&path)?;
        Ok(fs::remove_file(path)?)
    }
    fn persist(&self, project: &mut Project) -> Result<()> {
        let next = Record {
            project: project.clone(),
            epoch: platform::id(),
        };
        self.write(ACCESS, &next)?;
        project.epoch = next.epoch;
        Ok(())
    }
    fn state(&self) -> Result<Option<Project>> {
        let Some(mut record) = self.read::<Record>(ACCESS)? else {
            return Ok(None);
        };
        let p = &mut record.project;
        ensure!(
            self.dir.file_name().is_some_and(|s| s == p.id.as_str())
                && matches!(p.level.as_str(), "project" | "extended")
                && storage::valid_id(&record.epoch),
            "Droits de projet invalides."
        );
        p.epoch = record.epoch;
        p.data = self.dir.parent().unwrap().parent().unwrap().to_path_buf();
        Ok(Some(record.project))
    }
}

fn selected(data: &Path, path: &Path) -> Result<Grant> {
    let (root, guards) = directory(path)?;
    ensure!(
        !overlaps(&root, data),
        "Le projet et le profil privé d'Issou.AI doivent rester séparés."
    );
    let name = root
        .file_name()
        .and_then(|s| s.to_str())
        .context("Choisis un dossier de projet.")?
        .to_owned();
    for var in [
        "SystemRoot",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramData",
    ] {
        if let Some(folder) = std::env::var_os(var) {
            ensure!(
                !overlaps(&root, Path::new(&folder)),
                "Dossier système protégé."
            );
        }
    }
    for var in ["USERPROFILE", "LOCALAPPDATA", "APPDATA"] {
        if let Some(folder) = std::env::var_os(var) {
            let path = PathBuf::from(folder.to_string_lossy().to_lowercase());
            ensure!(
                !path.starts_with(root.to_string_lossy().to_lowercase()),
                "Sélectionne un projet précis."
            );
        }
    }
    ensure!(
        !root
            .components()
            .filter_map(|c| c.as_os_str().to_str())
            .any(|n| matches!(
                n.to_lowercase().as_str(),
                ".ssh" | ".codex" | ".aws" | ".gnupg" | ".git" | ".kube" | ".azure" | ".docker"
            )),
        "Le dossier contient des données privées."
    );
    let id = identity(&root, guards.last().unwrap())?;
    Ok(Grant { id, name, root })
}

impl Project {
    pub fn open(data: &Path, root: &Path) -> Result<Self> {
        let (data, _pins) = directory(data)?;
        let grant = selected(&data, root)?;
        let profile = Profile::open(&data, &grant.id, true)?;
        if let Some(p) = profile.state()? {
            ensure!(p.root == grant.root, "Le projet sélectionné a changé.");
            p.recover(&profile)?;
            return Ok(p);
        }
        let mut p = Self {
            id: grant.id,
            name: grant.name,
            root: grant.root,
            grants: Vec::new(),
            level: "project".to_owned(),
            epoch: String::new(),
            inspection: false,
            data,
        };
        profile.persist(&mut p)?;
        Ok(p)
    }
    pub fn load(data: &Path, id: &str) -> Result<Self> {
        let profile = Profile::open(data, id, false)?;
        let p = profile.state()?.context("Projet introuvable.")?;
        let _guard = p.location("", true)?;
        p.recover(&profile)?;
        Ok(p)
    }
    // La lecture ordinaire peut restaurer un patch interrompu. Lors d'un
    // diagnostic, je signale ce cas sans toucher aux versions du projet.
    fn inspect(data: &Path, id: &str) -> Result<(Self, Profile)> {
        let profile = Profile::open_mode(data, id, false, true)?;
        ensure!(
            !profile.dir.join(journal::PENDING).try_exists()?,
            "Opération du projet à reprendre."
        );
        let mut p = profile.state()?.context("Projet introuvable.")?;
        let _guard = p.location("", true)?;
        p.inspection = true;
        Ok((p, profile))
    }
    pub(crate) fn load_for_inspection(data: &Path, id: &str) -> Result<Self> {
        Ok(Self::inspect(data, id)?.0)
    }
    pub(super) fn authorize_read(&self) -> Result<Profile> {
        if !self.inspection {
            return self.authorize(&self.data);
        }
        let (current, profile) = Self::inspect(&self.data, &self.id)?;
        ensure!(&current == self, "Les autorisations du projet ont changé.");
        Ok(profile)
    }
    pub(super) fn authorize(&self, data: &Path) -> Result<Profile> {
        ensure!(
            !self.inspection,
            "Projet ouvert en lecture seule pour le diagnostic."
        );
        let profile = Profile::open(data, &self.id, false)?;
        ensure!(
            profile.state()?.as_ref() == Some(self),
            "Les autorisations du projet ont changé. Rouvre le projet."
        );
        let _guard = self.location("", true)?;
        self.recover(&profile)?;
        Ok(profile)
    }
    // Je ne mémorise que les chemins relatifs autorisés. L’éditeur relit
    // chaque fichier avec les contrôles habituels avant d’en afficher le texte.
    fn tab_paths(&self, paths: Vec<String>, active: String) -> (Vec<String>, String) {
        let mut tabs = Vec::new();
        for path in paths.into_iter().take(MAX_TABS) {
            if tabs.contains(&path) {
                continue;
            }
            let Ok(location) = self.location(&path, false) else {
                continue;
            };
            if fs::symlink_metadata(&location.path)
                .is_ok_and(|m| m.is_file() && m.len() <= FILE_LIMIT as u64)
            {
                tabs.push(path);
            }
        }
        let focus = if tabs.contains(&active) {
            active
        } else {
            tabs.first().cloned().unwrap_or_default()
        };
        (tabs, focus)
    }
    pub fn save_tabs(&self, paths: Vec<String>, active: String) -> Result<()> {
        ensure!(paths.len() <= MAX_TABS, "Trop d’onglets à mémoriser.");
        let profile = self.authorize(&self.data)?;
        profile.write(TABS, &self.tab_paths(paths, active))
    }
    pub fn open_tabs(&self) -> Result<(Vec<String>, String)> {
        let profile = self.authorize(&self.data)?;
        let (paths, active) = profile.read(TABS)?.unwrap_or_default();
        Ok(self.tab_paths(paths, active))
    }
    fn edit(&mut self, data: &Path, change: impl FnOnce(&mut Project) -> Result<()>) -> Result<()> {
        let profile = self.authorize(data)?;
        let mut updated = self.clone();
        change(&mut updated)?;
        if updated != *self {
            profile.persist(&mut updated)?;
            *self = updated;
        }
        Ok(())
    }
    pub fn set_level(&mut self, data: &Path, level: &str) -> Result<()> {
        ensure!(
            matches!(level, "project" | "extended"),
            "Le mode Complet ne peut pas être mémorisé."
        );
        self.edit(data, |p| {
            p.level = level.to_owned();
            Ok(())
        })
    }
    pub fn grant(&mut self, data: &Path, path: &Path) -> Result<()> {
        self.edit(data, |p| {
            let grant = selected(&p.data, path)?;
            if !p.grants.contains(&grant) {
                ensure!(
                    p.grants.len() < 24,
                    "Limite de 24 dossiers supplémentaires atteinte."
                );
                ensure!(
                    !overlaps(&p.root, &grant.root)
                        && p.grants
                            .iter()
                            .all(|other| !overlaps(&other.root, &grant.root)),
                    "Sélectionne un dossier distinct des accès existants."
                );
                p.grants.push(grant);
            }
            p.level = "extended".to_owned();
            Ok(())
        })
    }
    pub fn revoke(&mut self, data: &Path, id: &str) -> Result<()> {
        self.edit(data, |p| {
            let index = p
                .grants
                .iter()
                .position(|g| g.id == id)
                .context("Dossier non autorisé.")?;
            p.grants.remove(index);
            if p.grants.is_empty() {
                p.level = "project".to_owned();
            }
            Ok(())
        })
    }
}

#[test]
fn onglets_chiffres_et_autorisations() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let data = tmp.path().join("Profil");
    let root = tmp.path().join("Projet");
    let other = tmp.path().join("Extension");
    for path in [&data, &root, &other] {
        fs::create_dir(path)?;
    }
    let mut p = Project::open(&data, &root)?;
    p.grant(&data, &other)?;
    let grant = p.grants[0].id.clone();
    let note = format!("@{grant}/note.md");
    let name = "temperature.rs".to_string();
    fs::write(root.join(&name), "version initiale")?;
    fs::write(root.join(".env"), "exclu")?;
    fs::write(other.join("note.md"), "référence")?;
    let mut tabs = vec![name.clone(), note.clone()];
    tabs.extend([".env".to_owned(), name.clone(), "../Profil".to_owned()]);
    p.save_tabs(tabs, note.clone())?;
    let encrypted = fs::read(data.join("Espaces").join(&p.id).join(TABS))?;
    assert!(!encrypted.windows(name.len()).any(|s| s == name.as_bytes()));
    assert!(
        p.save_tabs(vec![name.clone(); MAX_TABS + 1], name.clone())
            .is_err()
    );
    let q = Project::load(&data, &p.id)?;
    assert_eq!(q.open_tabs()?, (vec![name.clone(), note.clone()], note));
    p.revoke(&data, &grant)?;
    assert!(q.open_tabs().is_err());
    assert_eq!(p.open_tabs()?, (vec![name.clone()], name.clone()));
    fs::remove_file(root.join(name))?;
    assert_eq!(p.open_tabs()?, (Vec::<String>::new(), String::new()));
    Ok(())
}
