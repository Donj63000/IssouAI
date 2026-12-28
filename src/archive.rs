//! Extraction bornée dans un dossier de préparation neuf. Les répertoires relatifs sont contrôlés un par un.
use crate::policy;
use anyhow::{Result, ensure};
use std::collections::HashSet;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek};
use std::path::Path;
use tokio_util::sync::CancellationToken;

pub fn unpack<R: Read + Seek>(
    source: R,
    dir: &Path,
    max: u64,
    cancel: &CancellationToken,
    accept: impl Fn(&str) -> bool,
) -> Result<u64> {
    let mut zip = zip::ZipArchive::new(source)?;
    ensure!(
        !zip.is_empty() && zip.len() <= 10_000,
        "Nombre de fichiers incorrect."
    );
    let mut total = 0u64;
    let mut unique = HashSet::new();
    for i in 0..zip.len() {
        ensure!(!cancel.is_cancelled(), "Décompression interrompue.");
        let f = zip.by_index(i)?;
        let name = f.name().trim_end_matches('/');
        policy::relative(name)?;
        ensure!(
            !f.is_symlink() && f.enclosed_name().is_some() && unique.insert(name.to_lowercase()),
            "Entrée d’archive ambiguë."
        );
        if !f.is_dir() {
            ensure!(accept(name), "Composant refusé dans le paquet · {name}");
        }
        total = total
            .checked_add(f.size())
            .filter(|&n| n <= max)
            .ok_or_else(|| anyhow::anyhow!("Paquet trop volumineux."))?;
    }
    for i in 0..zip.len() {
        ensure!(!cancel.is_cancelled(), "Extraction interrompue.");
        let mut f = zip.by_index(i)?;
        let name = f.name().trim_end_matches('/');
        if f.is_dir() {
            policy::checked_dir(dir, name)?;
            continue;
        }
        if let Some((folder, _)) = name.rsplit_once('/') {
            policy::checked_dir(dir, folder)?;
        }
        let path = policy::safe_join(dir, name)?;
        let mut out = OpenOptions::new().create_new(true).write(true).open(path)?;
        let expected = f.size();
        let size = std::io::copy(&mut (&mut f).take(expected + 1), &mut out)?;
        ensure!(expected == size, "Longueur incorrecte pour un composant.");
    }
    Ok(total)
}
pub fn create(files: &[(String, Vec<u8>)], path: &Path) -> Result<()> {
    use std::io::Write;
    let file = File::create_new(path)?;
    let mut zip = zip::ZipWriter::new(file);
    for (name, bytes) in files {
        policy::relative(name)?;
        zip.start_file(
            name,
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated),
        )?;
        zip.write_all(bytes)?;
    }
    zip.finish()?.sync_all()?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn archive_bornee() -> Result<()> {
        let d = tempfile::tempdir()?;
        let p = d.path().join("essai.zip");
        create(&[("dossier/f.txt".into(), b"hello".to_vec())], &p)?;
        let c = CancellationToken::new();
        assert!(unpack(File::open(&p)?, d.path(), 4, &c, |_| true).is_err());
        assert!(unpack(File::open(&p)?, d.path(), 8, &c, |_| false).is_err());
        assert!(!d.path().join("dossier").exists());
        assert_eq!(unpack(File::open(&p)?, d.path(), 5, &c, |_| true)?, 5);
        assert!(unpack(File::open(&p)?, d.path(), 5, &c, |_| true).is_err());
        Ok(())
    }
}
