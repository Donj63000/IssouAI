//! La mémoire est un ensemble de documents locaux. Seul un passage autorisé
//! entre dans la rédaction. L'index et le texte du modèle ne font jamais foi.
#[cfg(test)]
mod benchmark;
mod index;
#[cfg(test)]
mod precision;
#[cfg(test)]
mod qualification;
mod service;
mod store;
#[cfg(test)]
mod tests;
mod watch;
mod writing;

use serde::{Deserialize, Serialize};
pub(crate) use service::{Library, apply_proposal, command, revalidate};

pub(crate) const FOLDER: &str = "Mémoire permanente";
pub(crate) const MAX_BYTES: usize = 2_000_000;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Rules {
    pub enabled: bool,
    pub web: bool,
    pub keywords: Option<Vec<String>>,
    pub priority: String,
    pub write: String,
    pub versions: u32,
    pub days: u32,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            enabled: true,
            web: false,
            keywords: None,
            priority: "smart".into(),
            write: "read".into(),
            versions: 30,
            days: 30,
        }
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub path: String,
    pub dir: bool,
    pub rev: String,
    pub rules: Rules,
    pub inherited: bool,
    pub pending: bool,
    pub size: u64,
    pub error: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Passage {
    pub id: String,
    pub rev: String,
    pub start: usize,
    pub end: usize,
    pub first_byte: usize,
    pub last_byte: usize,
    pub policy: String,
    pub priority: String,
    // La citation sauvegardée ne contient ni le texte privé ni son chemin.
    #[serde(skip)]
    pub title: String,
    #[serde(skip)]
    pub excerpt: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct Selection {
    pub mode: String,
    #[serde(default)]
    pub ids: Vec<String>,
}

impl Default for Selection {
    fn default() -> Self {
        Self {
            mode: "auto".into(),
            ids: Vec::new(),
        }
    }
}
