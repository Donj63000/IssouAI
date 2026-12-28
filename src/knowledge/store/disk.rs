//! Je verrouille les répertoires utilisés et contrôle les fichiers sur leur
//! handle, y compris si un éditeur ou l'Explorateur agit en parallèle.
use super::*;
use std::fs::OpenOptions;
use std::io::{ErrorKind, Read};
use std::os::windows::{
    fs::{MetadataExt, OpenOptionsExt},
    io::AsRawHandle,
};
use std::path::{Component, Prefix};
use windows_sys::Win32::Storage::FileSystem::*;

pub(super) fn allowed(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(stem, ext)| {
        !stem.trim().is_empty()
            && (ext.eq_ignore_ascii_case("txt") || ext.eq_ignore_ascii_case("md"))
    })
}

pub(super) fn validate(data: &[u8]) -> Result<&str> {
    ensure!(
        data.len() <= MAX_BYTES,
        "La fiche dépasse la limite de {MAX_BYTES} octets."
    );
    let text = std::str::from_utf8(data).context("Le fichier doit être enregistré en UTF-8.")?;
    ensure!(
        !text
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t' | '\x0c')),
        "Fichier binaire ou caractères de contrôle incompatibles."
    );
    Ok(text)
}

fn information(file: &File) -> Result<BY_HANDLE_FILE_INFORMATION> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // Le fichier reste ouvert durant la vérification des attributs.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    ensure!(
        info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT == 0,
        "Lien ou jonction refusé."
    );
    Ok(info)
}

pub(super) fn pin(path: &Path) -> Result<File> {
    let file = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)?;
    ensure!(
        information(&file)?.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0,
        "Le dossier a été remplacé."
    );
    Ok(file)
}

pub(super) fn pin_profile(path: &Path) -> Result<Vec<File>> {
    ensure!(path.is_absolute(), "Profil local attendu.");
    let mut here = PathBuf::new();
    let mut guards = Vec::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix)
                if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)) =>
            {
                here.push(component)
            }
            Component::RootDir => here.push(component),
            Component::Normal(_) => {
                here.push(component);
                guards.push(pin(&here)?);
            }
            _ => bail!("Chemin du profil local refusé."),
        }
    }
    ensure!(!guards.is_empty(), "Choisis un sous-dossier du disque.");
    Ok(guards)
}

pub(super) fn lock(path: &Path) -> Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .context("Le catalogue de mémoire est déjà utilisé ou inaccessible.")?;
    ensure!(
        information(&file)?.nNumberOfLinks == 1,
        "Verrou de mémoire redirigé."
    );
    Ok(file)
}

pub(in crate::knowledge) fn check_regular(path: &Path) -> Result<()> {
    match OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
    {
        Ok(f) => ensure!(
            information(&f)?.nNumberOfLinks == 1 && f.metadata()?.is_file(),
            "Fichier redirigé ou à liens multiples."
        ),
        Err(e) if e.kind() == ErrorKind::NotFound => (),
        Err(e) => return Err(e.into()),
    }
    Ok(())
}

pub(super) fn parents(root: &Path, path: &str) -> Result<Vec<File>> {
    policy::relative(path)?;
    let mut handles = vec![pin(root)?];
    let mut here = root.to_path_buf();
    for part in parent(path).split('/').filter(|s| !s.is_empty()) {
        here.push(part);
        handles.push(pin(&here)?);
    }
    Ok(handles)
}

pub(super) fn identity(file: &File) -> Result<String> {
    let f = information(file)?;
    // NTFS peut réattribuer la date de création de l'ancien fichier au nouveau
    // lorsqu'on reprend un nom tout juste libéré. Je la garde pour le cache,
    // mais seul le couple volume et numéro de fichier identifie le déplacement.
    Ok(format!(
        "{:08x}{:08x}{:08x}",
        f.dwVolumeSerialNumber, f.nFileIndexHigh, f.nFileIndexLow
    ))
}

pub(super) fn snapshot(path: &Path, node: &mut Node) -> Result<String> {
    let mut f = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let info = information(&f)?;
    let meta = f.metadata()?;
    ensure!(
        info.nNumberOfLinks == 1 && meta.is_file(),
        "Lien physique ou dossier refusé."
    );
    ensure!(meta.len() <= MAX_BYTES as u64, "Fichier trop volumineux.");
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    (&mut f)
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    validate(&bytes)?;
    ensure!(
        meta.len() == bytes.len() as u64,
        "Le fichier est en cours de modification."
    );
    node.identity = identity(&f)?;
    node.size = meta.len();
    node.created = meta.creation_time();
    node.modified = meta.last_write_time();
    node.hash = sha(&bytes);
    Ok(String::from_utf8(bytes)?)
}

pub(super) fn verified_text(root: &Path, node: &Node) -> Result<String> {
    let _locks = parents(root, &node.path)?;
    verify_file(&root.join(&node.path), node)
}

pub(super) fn verify_file(path: &Path, node: &Node) -> Result<String> {
    let mut copy = Node::default();
    let text = snapshot(path, &mut copy)?;
    ensure!(
        copy.hash == node.hash && copy.identity == node.identity,
        "Conflit de révision. La fiche a changé dans Windows. Actualise la mémoire avant de continuer."
    );
    Ok(text)
}

pub(super) fn exists(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}
