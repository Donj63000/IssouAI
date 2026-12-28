//! Je compare le programme actif au paquet embarqué, même hors connexion.
use crate::{owned, policy};
use anyhow::{Result, ensure};
use serde::Serialize;
use std::{cmp::Ordering, path::Path};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Status {
    Update,
    Current,
    Newer,
    Unknown,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Maintenance<'a> {
    status: Status,
    dir: &'a Path,
    installed_version: String,
    pub(super) installed_edition: String,
    edition: &'static str,
    can_remove: bool,
}

fn beta(edition: &str) -> Option<(chrono::NaiveDate, u32)> {
    let (date, revision) = edition.strip_prefix("beta-")?.split_once('.')?;
    if date.len() != 8 || !revision.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some((
        chrono::NaiveDate::parse_from_str(date, "%Y%m%d").ok()?,
        revision.parse().ok()?,
    ))
}

fn compare(installed: &str, previous: &str, version: &str, edition: &str) -> Status {
    // Deux bêtas peuvent partager le numéro Cargo. Le numéro après la date
    // se compare comme un entier, pour que la révision 10 suive bien la 9.
    let order = owned::version_numbers(installed)
        .zip(owned::version_numbers(version))
        .and_then(|(old, new)| match old.cmp(&new) {
            Ordering::Equal => beta(previous).zip(beta(edition)).map(|(a, b)| a.cmp(&b)),
            other => Some(other),
        });
    match order {
        Some(Ordering::Less) => Status::Update,
        Some(Ordering::Equal) => Status::Current,
        Some(Ordering::Greater) => Status::Newer,
        None => Status::Unknown,
    }
}

pub(super) fn detect(dir: &Path, diagnostic: bool) -> Result<Option<Maintenance<'_>>> {
    if diagnostic || !dir.try_exists()? || !dir.join(owned::MARKER).try_exists()? {
        return Ok(None);
    }
    owned::owner(dir)?;
    let program = policy::safe_join(dir, owned::APP)?;
    if !program.try_exists()? {
        // Une préparation interrompue peut déjà avoir déposé des poids.
        return Ok(None);
    }
    // Le marqueur racine reste celui de la toute première installation.
    // Seul le manifeste activé donne la version qui tourne aujourd’hui.
    let mut info = Maintenance {
        status: Status::Unknown,
        dir,
        installed_version: "Version inconnue".into(),
        installed_edition: String::new(),
        edition: owned::EDITION,
        can_remove: false,
    };
    if let Ok(list) = owned::inventory(&program) {
        info.status = compare(
            &list.version,
            &list.edition,
            env!("CARGO_PKG_VERSION"),
            owned::EDITION,
        );
        if owned::version_numbers(&list.version).is_some() {
            info.installed_version = if list.edition.is_empty() {
                format!("V{}", list.version)
            } else {
                format!("V{} bêta", list.version)
            };
        }
        info.installed_edition = list.edition;
        info.can_remove = owned::registered().as_deref() == Some(dir);
    }
    Ok(Some(info))
}

pub(super) fn authorize(dir: &Path, diagnostic: bool, update: bool) -> Result<()> {
    let found = detect(dir, diagnostic)?;
    if update {
        ensure!(
            found.is_some_and(|m| m.status == Status::Update),
            "Aucune mise à jour compatible. Vérifie la version et relance l’installateur."
        );
    } else {
        ensure!(
            found.is_none(),
            "Issou.AI est déjà installé. Relance l’installateur pour accéder à la maintenance."
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn planning_mise_a_jour_depuis_la_derniere_beta_publique() {
        let package =
            |edition| compare("0.4.0", edition, env!("CARGO_PKG_VERSION"), owned::EDITION);
        assert_eq!(package("beta-20261225.3"), Status::Update);
        assert_eq!(package("beta-20261227.1"), Status::Update);
        assert_eq!(
            compare(
                env!("CARGO_PKG_VERSION"),
                owned::EDITION,
                env!("CARGO_PKG_VERSION"),
                owned::EDITION
            ),
            Status::Current
        );
    }

    #[test]
    fn versions_et_revisions_de_beta_se_comparent_numeriquement() {
        let compare_to_package = |v, e| compare(v, e, "0.4.0", "beta-20261225.10");
        assert_eq!(compare_to_package("0.3.0", ""), Status::Update);
        assert_eq!(compare_to_package("0.10.0", ""), Status::Newer);
        assert_eq!(
            compare_to_package("0.4.0", "beta-20261225.9"),
            Status::Update
        );
        assert_eq!(
            compare_to_package("0.4.0", "beta-20261225.10"),
            Status::Current
        );
        assert_eq!(
            compare_to_package("0.4.0", "beta-20261226.1"),
            Status::Newer
        );
        for invalid in ["", "legacy", "beta-20260230.1", "beta-20261225.+1"] {
            assert_eq!(compare_to_package("0.4.0", invalid), Status::Unknown);
        }
        for invalid in ["0.4", "v0.4.0", "0.+4.0", "0.4.0.1", "0.4294967296.0"] {
            assert_eq!(compare_to_package(invalid, ""), Status::Unknown);
        }
    }
}
