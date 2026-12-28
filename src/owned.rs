//! Je ne remplace ou ne retire que les fichiers du programme inscrits dans son inventaire.
use crate::{
    desktop,
    model::{self, Model},
    platform, policy, prerequisites,
};
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use tokio_util::sync::CancellationToken;
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
use winreg::{RegKey, enums::*};

const REG: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\DonjDev.IssouAI";
pub const MARKER: &str = ".issou-install.json";
pub const APP: &str = "application";
pub const APPLICATION: &str = env!("ISSOU_APPLICATION");
pub const PUBLIC_VERSION: &str = concat!("V", env!("CARGO_PKG_VERSION"), " bêta");
pub const EDITION: &str = env!("ISSOU_EDITION");
const LEGACY: &str = "IssouAI.exe";
pub(crate) const CALIBRATION: &str = "qualification.json";
#[derive(Serialize, Deserialize, Debug)]
pub struct Owner {
    pub product: String,
    pub id: String,
    pub version: String,
}
#[derive(Serialize, Deserialize, Debug)]
pub struct Entry {
    pub path: String,
    pub sha256: String,
    pub size: u64,
}
#[derive(Serialize, Deserialize, Debug)]
pub struct Manifest {
    pub version: String,
    #[serde(default)]
    pub edition: String,
    pub files: Vec<Entry>,
}
impl Manifest {
    // L’inventaire d’une installation peut précéder la version de cet outil.
    // Je limite les anciens noms à la convention exacte de la version déclarée.
    pub(crate) fn application(&self) -> Result<&str> {
        let mut found = self.files.iter().filter(|e| {
            e.path == LEGACY || (e.path.starts_with("IssouAIV") && e.path.ends_with("[BETA].exe"))
        });
        let exe = found.next().context("Application absente du manifeste.")?;
        ensure!(found.next().is_none(), "Plusieurs applications déclarées.");
        ensure!(
            exe.path == LEGACY
                || (version_numbers(&self.version).is_some()
                    && exe.path == format!("IssouAIV{}[BETA].exe", self.version)),
            "Nom de l’application incompatible avec la version déclarée."
        );
        Ok(&exe.path)
    }
}

pub(crate) fn version_numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.');
    let mut numbers = [0; 3];
    for n in &mut numbers {
        let part = parts.next()?;
        if !part.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        *n = part.parse().ok()?;
    }
    parts.next().is_none().then_some(numbers)
}

pub fn owner(dir: &Path) -> Result<Owner> {
    policy::regular(dir)?;
    let owner: Owner =
        serde_json::from_slice(&policy::bounded(&policy::safe_join(dir, MARKER)?, 2000)?)?;
    ensure!(
        owner.product == "DonjDev.IssouAI" && crate::storage::valid_id(&owner.id),
        "Ce dossier n’appartient pas à Issou.AI."
    );
    Ok(owner)
}
pub fn init(dir: &Path) -> Result<Owner> {
    ensure!(
        dir.is_absolute() && dir.file_name().is_some_and(|n| n == "IssouAI"),
        "Choisissez un dossier local « IssouAI »."
    );
    fs::create_dir_all(dir)?;
    policy::regular(dir)?;
    if dir.join(MARKER).exists() {
        return owner(dir);
    }
    ensure!(
        fs::read_dir(dir)?.next().is_none(),
        "Le dossier existe et contient d’autres fichiers. Choisissez un autre emplacement."
    );
    let tag = Owner {
        product: "DonjDev.IssouAI".into(),
        id: platform::id(),
        version: env!("CARGO_PKG_VERSION").into(),
    };
    policy::write_new(&dir.join(MARKER), &serde_json::to_vec(&tag)?)?;
    Ok(tag)
}
pub fn inventory(program: &Path) -> Result<Manifest> {
    let list: Manifest = serde_json::from_slice(&policy::bounded(
        &policy::safe_join(program, "index.json")?,
        2_000_000,
    )?)?;
    ensure!(
        !list.files.is_empty() && list.files.len() <= 12_000,
        "Manifeste invalide."
    );
    list.application()?;
    for f in &list.files {
        policy::relative(&f.path)?;
        ensure!(
            f.sha256.len() == 64 && f.sha256.bytes().all(|c| c.is_ascii_hexdigit()),
            "Empreinte invalide."
        );
    }
    Ok(list)
}
pub fn allowed(name: &str) -> bool {
    name == APPLICATION
        || name == "index.json"
        || name == crate::dev::PYTHON
        || name.starts_with("licences/")
        || name.starts_with("integrations/")
        || name.strip_prefix("moteur/").is_some_and(|s| {
            model::MANIFEST
                .lines()
                .chain(model::MICROSOFT.lines())
                .any(|l| l.split_once(' ').is_some_and(|(_, n)| s == n))
        })
}
pub fn verify(program: &Path, cancel: &CancellationToken) -> Result<Manifest> {
    let list = inventory(program)?;
    ensure!(
        list.version == env!("CARGO_PKG_VERSION") && list.edition == EDITION,
        "Version du programme incompatible."
    );
    for entry in &list.files {
        ensure!(allowed(&entry.path), "Contenu inattendu du programme.");
        let p = policy::safe_join(program, &entry.path)?;
        ensure!(
            p.metadata()?.len() == entry.size && model::digest(&p, cancel, |_| {})? == entry.sha256,
            "Composant endommagé · {}",
            entry.path
        );
    }
    model::verify_engine(&program.join("moteur"), cancel)?;
    ensure!(
        list.files
            .iter()
            .any(|f| f.path == crate::dev::PYTHON && f.sha256 == crate::dev::PYTHON_SHA),
        "Python privé non conforme."
    );
    for line in model::MICROSOFT.lines() {
        let (sha, name) = line.split_once(' ').unwrap();
        ensure!(
            list.files
                .iter()
                .any(|f| f.sha256 == sha && f.path == format!("moteur/{name}")),
            "Prérequis absent · {name}"
        );
    }
    Ok(list)
}
fn delete_on_close(file: &fs::File, enabled: bool) -> Result<()> {
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_DISPOSITION_INFO, FileDispositionInfo, SetFileInformationByHandle,
    };
    let disposition = FILE_DISPOSITION_INFO {
        DeleteFile: enabled,
    };
    // Le fichier reste ouvert jusqu’à la fin de la transaction. Je peux
    // encore annuler la suppression en cas d’échec de l’inscription Windows.
    if unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileDispositionInfo,
            (&disposition as *const FILE_DISPOSITION_INFO).cast(),
            std::mem::size_of_val(&disposition) as u32,
        )
    } == 0
    {
        return Err(std::io::Error::last_os_error()).context("Retrait du programme");
    }
    Ok(())
}

fn finish_removal(files: &[PathBuf], unregister: impl FnOnce() -> Result<()>) -> Result<()> {
    use windows_sys::Win32::Storage::FileSystem::DELETE;
    let handles = files
        .iter()
        .map(|file| {
            fs::File::options()
                .access_mode(DELETE)
                .open(file)
                .with_context(|| format!("Fichier verrouillé · {}", file.display()))
        })
        .collect::<Result<Vec<_>>>()?;
    let mut marked = 0;
    let result = handles
        .iter()
        .try_for_each(|file| {
            delete_on_close(file, true)?;
            marked += 1;
            Ok(())
        })
        .and_then(|()| unregister());
    if let Err(error) = result {
        let mut failure = error;
        for file in &handles[..marked] {
            if let Err(e) = delete_on_close(file, false) {
                failure = failure.context(format!("Restauration incomplète · {e:#}"));
            }
        }
        return Err(failure);
    }
    Ok(())
}

fn clear_program(
    dir: &Path,
    mut files: Vec<PathBuf>,
    unregister: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let manifest = inventory(dir)?;
    let exe = manifest.application()?;
    let mut parents = vec![];
    files.push(policy::safe_join(dir, "index.json")?);
    for f in &manifest.files {
        if f.path == "index.json" || (!allowed(&f.path) && f.path != exe) {
            continue;
        }
        let p = policy::safe_join(dir, &f.path)?;
        if p.is_file() {
            if model::digest(&p, &CancellationToken::new(), |_| {})? != f.sha256 {
                continue;
            }
            files.push(p.clone());
        }
        let mut current = p.parent();
        while let Some(parent) = current.filter(|p| *p != dir && p.starts_with(dir)) {
            parents.push(parent.to_path_buf());
            current = parent.parent();
        }
    }
    let local = policy::safe_join(dir, "modele-local.txt")?;
    if local.is_file()
        && fs::read_to_string(&local).is_ok_and(|s| s.ends_with(Model::Small.asset().name))
    {
        files.push(local);
    }
    if crate::install::calibration_for(dir, &manifest.edition).is_some() {
        files.push(policy::safe_join(dir, CALIBRATION)?);
    }
    // Un dernier poids ou une DLL verrouillée doit laisser aussi les premiers
    // fichiers intacts. Je confie la liste entière à la même transaction.
    finish_removal(&files, unregister)?;
    parents.sort();
    parents.dedup();
    for p in parents.iter().rev() {
        let _ = fs::remove_dir(p);
    }
    let _ = fs::remove_dir(dir);
    Ok(())
}
pub struct Activation {
    current: PathBuf,
    prior: Option<PathBuf>,
    committed: bool,
}
impl Activation {
    pub fn switch(root: &Path, stage: &Path) -> Result<Self> {
        owner(root)?;
        ensure!(
            stage.parent() == Some(root) && stage.is_dir(),
            "Le dossier temporaire a changé."
        );
        let current = policy::safe_join(root, APP)?;
        let prior = if current.exists() {
            // Après une coupure, un inventaire illisible interdit le nettoyage, pas
            // la remise en état. L'ancien dossier reste alors entier en sauvegarde.
            ensure!(
                current.is_dir(),
                "Le dossier du programme est inaccessible."
            );
            let previous = policy::safe_join(root, &format!("precedent-{}", platform::id()))?;
            policy::publish(&current, &previous)?;
            Some(previous)
        } else {
            None
        };
        if let Err(e) = policy::publish(stage, &current) {
            if let Some(previous) = &prior {
                policy::publish(previous, &current)?
            }
            return Err(e);
        }
        Ok(Self {
            current,
            prior,
            committed: false,
        })
    }
    pub fn commit(mut self) -> Result<()> {
        self.committed = true;
        if let Some(previous) = &self.prior {
            if inventory(previous).is_err() {
                bail!(
                    "Ancien inventaire illisible. Le dossier précédent est conservé intégralement."
                );
            }
            clear_program(previous, vec![], || Ok(()))?
        }
        Ok(())
    }
}
impl Drop for Activation {
    fn drop(&mut self) {
        if !self.committed {
            let failed = self
                .current
                .with_file_name(format!("inactif-{}", platform::id()));
            if policy::publish(&self.current, &failed).is_ok() {
                if let Some(p) = &self.prior {
                    let _ = policy::publish(p, &self.current);
                }
                let _ = clear_program(&failed, vec![], || Ok(()));
            }
        }
    }
}
pub(crate) fn registered() -> Option<PathBuf> {
    let reg = RegKey::predef(HKEY_CURRENT_USER).open_subkey(REG).ok()?;
    let dir = PathBuf::from(reg.get_value::<String, _>("InstallLocation").ok()?);
    if !dir.is_absolute() || dir.file_name()? != "IssouAI" {
        return None;
    }
    let id = reg.get_value::<String, _>("IssouOwner").ok()?;
    (owner(&dir).ok()?.id == id).then_some(dir)
}
/// En cas d'échec du premier démarrage je rétablis aussi l'entrée Windows
/// et les liens de l'ancien programme, après le retour du dossier précédent.
pub(crate) struct Registration {
    previous: Option<PathBuf>,
    previous_exe: Option<PathBuf>,
    current: PathBuf,
    links: Vec<LinkChange>,
}
impl Registration {
    pub(crate) fn capture(root: &Path) -> Self {
        // Après la permutation, le même chemin contient déjà le nouveau nom.
        let previous = registered();
        let previous_exe = previous.as_deref().and_then(|dir| executable(dir).ok());
        Self {
            previous,
            previous_exe,
            current: root.to_owned(),
            links: vec![],
        }
    }

    pub(crate) fn apply(&mut self, desktop: bool) -> Result<()> {
        owner(&self.current)?;
        // Le dossier précédent vient de la clé Windows et de son identifiant
        // de propriétaire. Je n’accepte que l’exécutable de cette installation.
        self.links = shortcuts(
            &self.current,
            true,
            desktop,
            None,
            self.previous_exe.as_deref(),
        )?;
        write_registration(&self.current)
    }

    // Je ne retire l'ancien réveil qu'une fois le démarrage du nouveau
    // dossier confirmé. Un retour arrière garde alors son association intacte.
    pub(crate) fn release_previous_reminders(&self) -> Result<()> {
        if let (Some(old), Some(exe)) = (&self.previous, &self.previous_exe)
            && old != &self.current
            && registered().as_ref() == Some(&self.current)
            && executable(old).as_ref().is_ok_and(|path| path == exe)
        {
            crate::planning::reminders::unregister(old, exe)?;
        }
        Ok(())
    }

    pub(crate) fn restore(self) -> Result<()> {
        let links = restore_links(self.links);
        if let Some(old) = &self.previous {
            write_registration(old)?;
        } else if registered().as_ref() == Some(&self.current) {
            RegKey::predef(HKEY_CURRENT_USER).delete_subkey(REG)?;
        }
        links
    }
}
pub fn default_dir() -> Result<PathBuf> {
    if let Some(root) = registered() {
        return Ok(root);
    }
    Ok(model::local_data()?
        .with_file_name("Programs")
        .join("IssouAI"))
}
fn executable(root: &Path) -> Result<PathBuf> {
    let program = policy::safe_join(root, APP)?;
    policy::safe_join(&program, inventory(&program)?.application()?)
}

#[derive(Deserialize)]
struct LinkChange {
    path: PathBuf,
    before: Option<String>,
    after: Option<String>,
}

fn restore_links(changes: Vec<LinkChange>) -> Result<()> {
    // Je restitue les octets d’origine, y compris les options personnalisées.
    // Un lien remplacé entre-temps appartient désormais à son nouvel auteur.
    for change in changes.into_iter().rev() {
        let path = &change.path;
        ensure!(
            path.file_name().is_some_and(|s| s == "Issou.AI.lnk"),
            "Raccourci inattendu."
        );
        match change.after {
            Some(data)
                if path.try_exists()?
                    && policy::bounded(path, 1_048_576)? == STANDARD.decode(data.as_bytes())? => {}
            None if !path.try_exists()? => {}
            _ => continue,
        }
        if let Some(original) = change.before {
            let bytes = STANDARD.decode(original)?;
            if path.try_exists()? {
                let tmp = path.with_file_name(format!("{}.tmp", platform::id()));
                policy::write_new(&tmp, &bytes)?;
                if let Err(e) = fs::rename(&tmp, path) {
                    let _ = fs::remove_file(tmp);
                    return Err(e.into());
                }
            } else {
                policy::atomic_new(path, &bytes)?;
            }
        } else if path.try_exists()? {
            fs::remove_file(path)?;
        }
    }
    Ok(())
}

fn shortcuts(
    root: &Path,
    add: bool,
    desktop_link: bool,
    trial_folder: Option<&Path>,
    previous_exe: Option<&Path>,
) -> Result<Vec<LinkChange>> {
    let exe = executable(root)?;
    let script = r#"
$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[Text.Encoding]::UTF8
$ws=New-Object -ComObject WScript.Shell
function Read-IssouLink($path) {
    if(-not [IO.File]::Exists($path)){return $null}
    $item=Get-Item -LiteralPath $path -Force
    if($item.Length -gt 1048576 -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)){throw 'Raccourci non ordinaire.'}
    [Convert]::ToBase64String([IO.File]::ReadAllBytes($path))
}
$folders=if($env:ISSOU_TRIAL -eq '1'){@($env:ISSOU_TRIAL_FOLDER)}else{@([Environment]::GetFolderPath('Programs'),[Environment]::GetFolderPath('DesktopDirectory'))}
foreach($folder in $folders){
    if(-not $folder){continue}
    $name=Join-Path $folder 'Issou.AI.lnk'
    $link=$ws.CreateShortcut($name)
    $previous=[IO.File]::Exists($name)
    if($previous -and $link.TargetPath -notin @($env:ISSOU_EXE,$env:ISSOU_LEGACY) -and
        (-not $env:ISSOU_PREVIOUS -or $link.TargetPath -ne $env:ISSOU_PREVIOUS)){continue}
    if(!$previous -and ($env:ISSOU_LINK -ne '1' -or ($env:ISSOU_DESKTOP -eq '0' -and $folder -eq [Environment]::GetFolderPath('DesktopDirectory')))){continue}
    $before=Read-IssouLink $name
    try {
        if($env:ISSOU_LINK -eq '1'){
            $link.TargetPath=$env:ISSOU_EXE
            $link.Arguments=''
            $link.WorkingDirectory=[IO.Path]::GetDirectoryName($env:ISSOU_EXE)
            $link.IconLocation=$env:ISSOU_EXE + ',0'
            $link.Description='Issou.AI'
            $link.Save()
            if(![IO.File]::Exists($name) -or $ws.CreateShortcut($name).TargetPath -ne $env:ISSOU_EXE){throw 'Raccourci non verifie.'}
        }else{
            Remove-Item -LiteralPath $name
        }
    } finally {
        @{path=$name; before=$before; after=(Read-IssouLink $name)} | ConvertTo-Json -Compress
    }
}"#;
    let flag = |x: bool| if x { "1" } else { "0" };
    let output = prerequisites::powershell()?
        .arg(script)
        .env("ISSOU_EXE", &exe)
        .env(
            "ISSOU_LEGACY",
            root.join(APP).join(if exe.ends_with(LEGACY) {
                APPLICATION
            } else {
                LEGACY
            }),
        )
        .env("ISSOU_LINK", flag(add))
        .env("ISSOU_DESKTOP", flag(desktop_link))
        .env(
            "ISSOU_PREVIOUS",
            previous_exe.unwrap_or_else(|| Path::new("")),
        )
        .env("ISSOU_TRIAL", flag(trial_folder.is_some()))
        .env("ISSOU_TRIAL_FOLDER", trial_folder.unwrap_or(root))
        .output()?;
    let mut changes = std::str::from_utf8(&output.stdout)?
        .trim_start_matches('\u{feff}')
        .lines()
        .map(serde_json::from_str)
        .collect::<serde_json::Result<Vec<LinkChange>>>()?;
    if !output.status.success() {
        restore_links(changes)?;
        bail!("Windows n’a pas pu mettre à jour les raccourcis.");
    }
    if add && trial_folder.is_none() {
        let identify = changes.iter_mut().try_for_each(|change| -> Result<()> {
            let expected = change.after.as_ref().context("Raccourci absent.")?;
            ensure!(
                policy::bounded(&change.path, 1_048_576)? == STANDARD.decode(expected)?,
                "Le raccourci a été modifié entre-temps."
            );
            let result = crate::planning::reminders::identify_shortcut(&change.path);
            // Je garde l'empreinte finale du lien pour le retour arrière, y
            // compris si l'activation du nouveau programme venait à échouer.
            change.after = Some(STANDARD.encode(policy::bounded(&change.path, 1_048_576)?));
            result
        });
        if let Err(e) = identify {
            restore_links(changes)?;
            return Err(e).context("Identification des raccourcis pour les rappels locaux");
        }
    }
    Ok(changes)
}

pub fn register(root: &Path, desktop_link: bool, trial: bool) -> Result<()> {
    if trial {
        owner(root)?;
        shortcuts(root, true, desktop_link, Some(root), None)?;
        return Ok(());
    }
    let mut registration = Registration::capture(root);
    if let Err(e) = registration.apply(desktop_link) {
        registration.restore()?;
        return Err(e);
    }
    Ok(())
}

fn write_registration(root: &Path) -> Result<()> {
    let tag = owner(root)?;
    // En cas de retour arrière je réinscris la version réellement restaurée.
    let program = policy::safe_join(root, APP)?;
    let list = inventory(&program)?;
    let exe = policy::safe_join(&program, list.application()?)?;
    let (version, edition) = if exe.ends_with(LEGACY) {
        (list.version, "legacy")
    } else {
        (format!("V{} bêta", list.version), list.edition.as_str())
    };
    let (reg, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(REG)?;
    reg.set_value("DisplayName", &"Issou.AI")?;
    reg.set_value("DisplayVersion", &version)?;
    reg.set_value("IssouEdition", &edition)?;
    reg.set_value("Publisher", &"Donj Dev")?;
    reg.set_value("DisplayIcon", &exe.to_string_lossy().as_ref())?;
    reg.set_value("InstallLocation", &root.to_string_lossy().as_ref())?;
    reg.set_value("IssouOwner", &tag.id)?;
    reg.set_value(
        "UninstallString",
        &format!("\"{}\" --desinstaller", exe.display()),
    )?;
    reg.set_value("NoModify", &1u32)?;
    reg.set_value("NoRepair", &1u32)?;
    ensure!(
        registered().as_deref() == Some(root)
            && reg.get_value::<String, _>("IssouEdition")? == edition
            && reg.get_value::<String, _>("UninstallString")?
                == format!("\"{}\" --desinstaller", exe.display()),
        "Inscription Windows incomplète."
    );
    Ok(())
}
pub fn remove(root: &Path, models: bool, trial: bool) -> Result<()> {
    owner(root)?;
    if !trial {
        ensure!(
            registered().as_deref() == Some(root),
            "Le dossier n’est pas celui de l’installation déclarée."
        );
    }
    let program = policy::safe_join(root, APP)?;
    let exe = executable(root)?;
    let mut weights = vec![];
    if models {
        let dir = policy::safe_join(root, "modeles")?;
        if dir.is_dir() {
            for model in Model::ALL {
                let (dest, part) = crate::download::paths(&dir, model.asset())?;
                for file in [dest, part] {
                    if file.is_file() {
                        weights.push(file);
                    }
                }
            }
        }
    }
    let links = shortcuts(root, false, false, trial.then_some(root), None)?;
    let result = clear_program(&program, weights, || {
        if !trial {
            ensure!(
                registered().as_deref() == Some(root),
                "L’installation déclarée a changé."
            );
            crate::planning::reminders::unregister(root, &exe)?;
            RegKey::predef(HKEY_CURRENT_USER).delete_subkey(REG)?;
        }
        Ok(())
    });
    if let Err(e) = result {
        restore_links(links)
            .with_context(|| format!("{e:#} · Restauration des raccourcis incomplète"))?;
        return Err(e);
    }
    if models {
        let _ = fs::remove_dir(root.join("modeles"));
    }
    // Une fois le programme retiré, je laisse sur place tout dossier qui
    // contient encore des fichiers personnels ou dont Windows refuse l’accès.
    if fs::read_dir(root).is_ok_and(|entries| entries.count() == 1) {
        let _ = fs::remove_file(root.join(MARKER));
        let _ = fs::remove_dir(root);
    }
    Ok(())
}
pub fn uninstall_entry() -> Result<bool> {
    let Some(arg) = std::env::args().nth(1) else {
        return Ok(false);
    };
    if !matches!(arg.as_str(), "--desinstaller" | "--assistant-retrait") {
        return Ok(false);
    }
    let root = registered().context("Installation introuvable.")?;
    let exe = std::env::current_exe()?;
    if arg == "--desinstaller" {
        ensure!(
            exe == root.join(APP).join(APPLICATION),
            "Exécutable différent de l’installation active."
        );
        let helper = std::env::temp_dir().join(format!("IssouAI-{}.exe", platform::id()));
        let mut out = fs::File::create_new(&helper)?;
        std::io::copy(&mut fs::File::open(&exe)?, &mut out)?;
        out.sync_all()?;
        drop(out);
        Command::new(helper)
            .arg("--assistant-retrait")
            .current_dir(std::env::temp_dir())
            .spawn()?;
        return Ok(true);
    }
    let filename = exe.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
    if exe.parent() != Some(std::env::temp_dir().as_path())
        || !filename
            .strip_prefix("IssouAI-")
            .is_some_and(crate::storage::valid_id)
    {
        bail!("Assistant de maintenance incorrect.");
    }
    let _guard = desktop::single_instance(false)?;
    if desktop::ask_native(
        "Retirer Issou.AI ?",
        "Le programme et ses raccourcis seront retirés. Tes conversations, documents et projets resteront dans les données locales.",
    ) {
        let models = desktop::ask_native(
            "Modèles de langage",
            "Supprimer aussi les modèles téléchargés dans cette installation et les transferts partiels ? Les fichiers empruntés à d’autres logiciels sont toujours conservés.",
        );
        remove(&root, models, false)?;
        rfd::MessageDialog::new()
            .set_title("Issou.AI")
            .set_description("Le programme a été retiré. Tes créations sont conservées.")
            .show();
    }
    // Seule la copie temporaire de l'assistant, contrôlée ci-dessus, est supprimée après sa fermeture.
    let _=prerequisites::powershell()?.arg("Wait-Process -Id ([int]$env:ISSOU_PROCESS) -Timeout 45 -ErrorAction SilentlyContinue; if(-not (Get-Process -Id ([int]$env:ISSOU_PROCESS) -ErrorAction SilentlyContinue)){Remove-Item -LiteralPath $env:ISSOU_HELPER -ErrorAction SilentlyContinue}")
        .env("ISSOU_PROCESS",std::process::id().to_string()).env("ISSOU_HELPER",&exe)
        .stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW).spawn();
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn program(root: &Path, version: &str, bytes: &[u8]) -> Result<PathBuf> {
        let dir = policy::checked_dir(root, version)?;
        let name = dir.join("IssouAI.exe");
        policy::write_new(&name, bytes)?;
        let f = Entry {
            path: "IssouAI.exe".into(),
            size: bytes.len() as u64,
            sha256: model::digest(&name, &CancellationToken::new(), |_| {})?,
        };
        policy::write_new(
            &dir.join("index.json"),
            &serde_json::to_vec(&Manifest {
                version: "test".into(),
                edition: String::new(),
                files: vec![f],
            })?,
        )?;
        Ok(dir)
    }
    #[test]
    fn migration_de_la_beta_publique_et_retour_arriere_des_raccourcis() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().join("IssouAI");
        let id = init(&root)?.id;
        let prepare = |folder: &str, version: &str, edition: &str| -> Result<PathBuf> {
            let dir = program(&root, folder, version.as_bytes())?;
            let mut list = inventory(&dir)?;
            list.version = version.into();
            list.edition = edition.into();
            list.files[0].path = format!("IssouAIV{version}[BETA].exe");
            fs::rename(dir.join(LEGACY), dir.join(&list.files[0].path))?;
            fs::write(dir.join("index.json"), serde_json::to_vec(&list)?)?;
            Ok(dir)
        };
        let app = prepare(APP, "0.2.0", "beta-20261224.7")?;
        let old = executable(&root)?;
        assert_eq!(old, app.join("IssouAIV0.2.0[BETA].exe"));
        assert!(!allowed("IssouAIV0.2.0[BETA].exe"));
        let mut fake = inventory(&app)?;
        fake.version = "0.1.0".into();
        assert!(fake.application().is_err());
        shortcuts(&root, true, true, Some(&root), None)?;
        let link = root.join("Issou.AI.lnk");
        let original = fs::read(&link)?;
        let prepare_current = || prepare("essai", env!("CARGO_PKG_VERSION"), EDITION);
        let first = Activation::switch(&root, &prepare_current()?)?;
        let changes = shortcuts(&root, true, true, Some(&root), Some(&old))?;
        assert_eq!(changes.len(), 1);
        assert_ne!(fs::read(&link)?, original);
        drop(first);
        restore_links(changes)?;
        assert_eq!(fs::read(&link)?, original);
        assert_eq!(fs::read(&old)?, b"0.2.0");
        let second = Activation::switch(&root, &prepare_current()?)?;
        let prior = second.prior.clone().unwrap();
        shortcuts(&root, true, true, Some(&root), Some(&old))?;
        second.commit()?;
        assert!(!prior.exists());
        assert_eq!(owner(&root)?.id, id);
        assert!(app.join(APPLICATION).is_file());
        assert!(executable(&root)?.ends_with(APPLICATION));
        remove(&root, false, true)?;
        assert!(!app.exists() && !link.exists());
        Ok(())
    }

    #[test]
    fn retrait_reprend_apres_liberation_du_faux_gguf() -> Result<()> {
        let d = tempfile::tempdir()?;
        let root = d.path().join("IssouAI");
        let id = init(&root)?.id;
        let dir = program(&root, APP, b"assistant")?;
        register(&root, true, true)?;
        let shortcut = root.join("Issou.AI.lnk");
        let original = fs::read(&shortcut)?;
        let models = policy::checked_dir(&root, "modeles")?;
        let (first, _) = crate::download::paths(&models, Model::Large.asset())?;
        let (weight, partial) = crate::download::paths(&models, Model::Light.asset())?;
        fs::write(&first, b"premier modele")?;
        fs::write(&weight, b"faux modele")?;
        fs::write(&partial, b"partiel")?;
        let other = models.join("personnel.gguf");
        fs::write(&other, b"etranger")?;
        let lock = fs::File::options().read(true).share_mode(0).open(&weight)?;
        assert!(remove(&root, true, true).is_err());
        assert_eq!(owner(&root)?.id, id);
        assert_eq!(inventory(&dir)?.files.len(), 1);
        assert_eq!(fs::read(dir.join(LEGACY))?, b"assistant");
        assert_eq!(fs::read(&shortcut)?, original);
        assert_eq!(fs::read(&first)?, b"premier modele");
        assert_eq!(fs::read(&partial)?, b"partiel");
        drop(lock);
        remove(&root, true, true)?;
        assert!(!first.exists() && !weight.exists() && !partial.exists());
        assert!(!dir.exists() && !shortcut.exists());
        assert_eq!(fs::read(other)?, b"etranger");
        Ok(())
    }

    #[test]
    fn retrait_conserve_executable_et_inventaire_si_inscription_verrouillee() -> Result<()> {
        let d = tempfile::tempdir()?;
        let dir = program(d.path(), APP, b"assistant")?;
        let index = fs::read(dir.join("index.json"))?;
        let borrowed = dir.join("modele-local.txt");
        fs::write(&borrowed, Model::Small.asset().name)?;
        let result = clear_program(&dir, vec![], || bail!("Registre verrouillé"));
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("Registre verrouillé")
        );
        assert_eq!(fs::read(dir.join(LEGACY))?, b"assistant");
        assert_eq!(fs::read(dir.join("index.json"))?, index);
        assert_eq!(fs::read_to_string(&borrowed)?, Model::Small.asset().name);
        clear_program(&dir, vec![], || Ok(()))?;
        assert!(!dir.exists());
        Ok(())
    }

    #[test]
    fn deplacement_des_liens_restauration_et_preservation_des_liens_etrangers() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let a = temp.path().join("A").join("IssouAI");
        let b = temp.path().join("B").join("IssouAI");
        let other = temp.path().join("C").join("IssouAI");
        let menu = policy::checked_dir(temp.path(), "menu")?;
        for root in [&a, &b, &other] {
            init(root)?;
            program(root, APP, b"faux programme")?;
        }
        let link = menu.join("Issou.AI.lnk");
        shortcuts(&a, true, true, Some(&menu), None)?;
        let original = fs::read(&link)?;
        let previous = executable(&a)?;
        let changes = shortcuts(&b, true, true, Some(&menu), Some(&previous))?;
        assert_eq!(changes.len(), 1);
        assert_ne!(fs::read(&link)?, original);
        // La sauvegarde du lien est rejouée si le nouveau moteur ne démarre pas.
        restore_links(changes)?;
        assert_eq!(fs::read(&link)?, original);
        shortcuts(&a, false, false, Some(&menu), None)?;
        shortcuts(&other, true, true, Some(&menu), None)?;
        let foreign = fs::read(&link)?;
        assert!(shortcuts(&b, true, true, Some(&menu), Some(&previous))?.is_empty());
        assert_eq!(fs::read(link)?, foreign);
        Ok(())
    }

    #[test]
    fn sauvegarde_et_reparation() -> Result<()> {
        let d = tempfile::tempdir()?;
        let root = d.path().join("dossier à part").join("IssouAI");
        init(&root)?;
        let app = program(&root, APP, b"original")?;
        fs::write(app.join("notes.txt"), b"fichier inconnu")?;
        let poids = policy::checked_dir(&root, "modeles")?.join("modele.gguf");
        fs::write(&poids, b"important")?;
        let stage = program(&root, "essai", b"autre")?;
        drop(Activation::switch(&root, &stage)?);
        assert_eq!(fs::read(app.join("IssouAI.exe"))?, b"original");
        assert!(app.join("notes.txt").is_file());
        let next = program(&root, "neuf", b"nouveau")?;
        Activation::switch(&root, &next)?.commit()?;
        assert_eq!(fs::read(app.join("IssouAI.exe"))?, b"nouveau");
        assert_eq!(fs::read(&poids)?, b"important");
        assert!(
            fs::read_dir(&root)?
                .flatten()
                .any(|e| e.path().join("notes.txt").is_file())
        );
        Ok(())
    }
    #[test]
    fn reparation_garde_la_sauvegarde_si_index_illisible() -> Result<()> {
        let d = tempfile::tempdir()?;
        let root = d.path().join("IssouAI");
        init(&root)?;
        let app = program(&root, APP, b"precedent")?;
        fs::write(app.join("index.json"), b"incomplet")?;
        fs::write(app.join("prive.txt"), b"conserver")?;
        let fresh = program(&root, "neuf", b"neuf")?;
        let swap = Activation::switch(&root, &fresh)?;
        let prior = swap.prior.clone().unwrap();
        assert!(swap.commit().is_err());
        assert_eq!(fs::read(prior.join("prive.txt"))?, b"conserver");
        assert_eq!(fs::read(app.join(LEGACY))?, b"neuf");
        Ok(())
    }
    #[test]
    fn refuse_dossier_etranger() -> Result<()> {
        let d = tempfile::tempdir()?;
        let folder = d.path().join("IssouAI");
        fs::create_dir(&folder)?;
        fs::write(folder.join("données perso"), "privé")?;
        assert!(init(&folder).is_err());
        assert!(remove(&folder, true, true).is_err());
        assert_eq!(fs::read_dir(folder)?.count(), 1);
        Ok(())
    }
}
