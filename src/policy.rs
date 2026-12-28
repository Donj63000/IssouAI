//! Les noms produits par le modèle, par les extensions et par les archives ne sont jamais des chemins de confiance.
use crate::{model::digest, platform::id, storage::Artifact};
use anyhow::{Context, Result, bail, ensure};
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use tokio_util::sync::CancellationToken;

pub fn leaf(s: &str) -> bool {
    let base = s
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    !(s.is_empty()
        || s.len() > 180
        || s.ends_with(['.', ' '])
        || s.starts_with(' ')
        || s.chars().any(|c| {
            c.is_control()
                || "\\/:*?\"<>|".contains(c)
                || (0x202a..=0x202e).contains(&(c as u32))
                || (0x2066..=0x2069).contains(&(c as u32))
        })
        || ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$", "CLOCK$"].contains(&base.as_str())
        || (base.starts_with("COM") || base.starts_with("LPT"))
            && base.chars().count() == 4
            && base.ends_with(|c: char| c.is_ascii_digit() || "¹²³".contains(c)))
}
pub fn relative(s: &str) -> Result<()> {
    ensure!(
        s.len() <= 360 && s.split('/').count() <= 12 && s.split('/').all(leaf),
        "Nom de fichier non autorisé."
    );
    Ok(())
}
pub fn regular(p: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(p)?;
    ensure!(
        meta.file_attributes() & 0x400 == 0,
        "Lien ou jonction de dossier refusé."
    );
    Ok(())
}
pub fn safe_join(root: &Path, s: &str) -> Result<PathBuf> {
    relative(s)?;
    regular(root)?;
    let mut path = root.to_path_buf();
    for part in s.split('/') {
        path.push(part);
        match regular(&path) {
            Ok(()) => {}
            Err(e)
                if e.downcast_ref::<std::io::Error>()
                    .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(path)
}
pub fn checked_dir(root: &Path, rel: &str) -> Result<PathBuf> {
    let p = safe_join(root, rel)?;
    fs::create_dir_all(&p)?;
    safe_join(root, rel)
}
pub fn bounded(path: &Path, max: u64) -> Result<Vec<u8>> {
    regular(path)?;
    let file = fs::File::open(path)?;
    ensure!(
        file.metadata()?.is_file() && file.metadata()?.len() <= max,
        "Fichier trop grand ou inaccessible."
    );
    let mut data = Vec::new();
    file.take(max + 1).read_to_end(&mut data)?;
    ensure!(data.len() as u64 <= max, "La taille du fichier a changé.");
    Ok(data)
}
pub fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut f = OpenOptions::new().create_new(true).write(true).open(path)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    Ok(())
}
pub fn publish(tmp: &Path, dest: &Path) -> Result<()> {
    // MoveFileW échoue si un fichier est apparu depuis le choix du nom.
    use crate::platform::wide;
    if unsafe {
        windows_sys::Win32::Storage::FileSystem::MoveFileW(wide(tmp).as_ptr(), wide(dest).as_ptr())
    } == 0
    {
        return Err(std::io::Error::last_os_error())
            .context("Impossible de publier le fichier sans écrasement");
    }
    Ok(())
}
pub fn atomic_new(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = path.with_file_name(format!(".{}.tmp", id()));
    write_new(&tmp, bytes)?;
    let result = publish(&tmp, path);
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
pub fn record(root: &Path, rel: &str, kind: &str) -> Result<Artifact> {
    let path = safe_join(root, rel)?;
    let size = fs::metadata(&path)?.len();
    let sha = digest(&path, &CancellationToken::new(), |_| {})?;
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    Ok(Artifact {
        kind: kind.into(),
        name,
        path: rel.into(),
        sha,
        size,
    })
}
pub fn known_file(root: &Path, f: &Artifact) -> Result<PathBuf> {
    let path = safe_join(root, &f.path)?;
    ensure!(
        path.file_name().is_some_and(|n| n == f.name.as_str()) && path.is_file(),
        "Fichier déplacé ou manquant."
    );
    ensure!(
        fs::metadata(&path)?.len() == f.size
            && digest(&path, &CancellationToken::new(), |_| {})? == f.sha,
        "Le fichier a changé depuis sa création. Ouvrez son dossier pour l’examiner."
    );
    Ok(path)
}
pub fn save_copy(src: &Path, dest: &Path, original: &str) -> Result<PathBuf> {
    let ext = Path::new(original)
        .extension()
        .context("Extension inconnue")?;
    let dest = dest.with_extension(ext);
    if dest.exists() {
        bail!("Un fichier porte déjà ce nom. Choisissez un autre nom.")
    }
    let mut file = fs::File::open(src)?;
    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&dest)?;
    if let Err(e) = std::io::copy(&mut file, &mut out).and_then(|_| out.sync_all()) {
        drop(out);
        let _ = fs::remove_file(&dest);
        return Err(e.into());
    }
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refuse_chemins_speciaux() {
        for value in [
            "../sortir.py",
            "C:/temp",
            "%:/ab",
            "/tmp",
            "//réseau",
            "x\\y",
            "cOn.py",
            "com1.txt",
            "LPT²",
            "a.txt:flux",
            "test./x",
            "a\0b.py",
            "CON .txt",
            "a/../b",
            "./f",
            " test",
            "a/",
            "b/.. ",
        ] {
            assert!(relative(value).is_err(), "{value}")
        }
        for value in [
            "projet/Aïoli.py",
            "tests/été.py",
            "a b/README.md",
            ".gitignore",
        ] {
            relative(value).unwrap()
        }
    }
    #[test]
    fn conserve_les_originaux() -> Result<()> {
        let d = tempfile::tempdir()?;
        let p = d.path().join("exemple.md");
        atomic_new(&p, b"premier")?;
        let object = record(d.path(), "exemple.md", "md")?;
        assert!(atomic_new(&p, b"deux").is_err());
        assert_eq!(fs::read(&p)?, b"premier");
        let copy = save_copy(&p, &d.path().join("texte.exe"), "exemple.md")?;
        assert_eq!(copy.extension().unwrap(), "md");
        assert!(save_copy(&p, &copy, "exemple.md").is_err());
        fs::write(&p, b"modifie")?;
        assert!(known_file(d.path(), &object).is_err());
        Ok(())
    }
}
