//! Je n'extrais les choix durables que des lignes écrites par l'utilisateur.
//! Les réponses, les commandes, les journaux et les pièces jointes ne font
//! jamais autorité pour un autre fil du projet.
use super::*;
use regex::Regex;
use std::sync::LazyLock;

static CHANGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:correction|rectification|corrige|rectifie|finalement|dorénavant|désormais|remplace|plutôt|au lieu de|à la place|nouvelle version|je change|en fait|je confirme|annule)\b").unwrap()
});
static CHOICE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:choix|décision|consigne|contrainte|convention|impératif|on retient|je veux|il faut|garde|conserve|utilise|uniquement|interdit|obligatoire|doit|doivent|jamais|sans|ne pas|s'appellera|s’appellera)\b").unwrap()
});
static PRIVATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:[/\\@]|[a-z]:\\|\b(?:secret|jeton|token|password|mot de passe|clé api|api[_-]?key|autorise|autorisation|accord|permission|accès|administrateur|admin|terminal|commande|powershell|cmd|sudo|winget|exécute|lance|installe|supprime|efface|git reset|git clean|npm run|cargo run)\b)").unwrap()
});
static VERSION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(?:\bv?\d+\.\d+(?:\.\d+)?\b|\bb[ée]ta\b)").unwrap());
static BINARY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)[\p{L}\d._\[\]-]+\.exe\b").unwrap());
static RECALL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:rappelle|redis|retrouve|(?:de |dans |avec |sur )?quel(?:le)?s?|combien|comment|pourquoi|quand|où|donne|affiche|cite|montre|répète|résume|liste)\b").unwrap()
});
// Une demande de format ne remplace ni la couleur, ni le nom, ni la version
// mentionnés dans la question. Je ne classe que la consigne éventuelle
// qui suit le dernier point d'interrogation.
static FORMAT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:réponds?|réponse|appuie-toi|base-toi|à partir de|en te basant)\b").unwrap()
});

pub(super) fn rank(line: &str) -> u8 {
    if CHANGE.is_match(line) {
        3
    } else if VERSION.is_match(line) || line.to_ascii_lowercase().contains(".exe") {
        2
    } else {
        u8::from(CHOICE.is_match(line))
    }
}

fn topics(line: &str) -> Vec<&'static str> {
    let lower = line.to_lowercase();
    let mut keys = Vec::new();
    // Deux noms enregistrés séparément peuvent porter le même numéro.
    // Nommer l'installateur ne remplace ni l'application ni sa version.
    for file in BINARY.find_iter(&lower) {
        let name = file.as_str();
        keys.push(if name.contains("install") || name.contains("setup") {
            "installateur"
        } else {
            "application"
        });
    }
    if VERSION.is_match(&BINARY.replace_all(line, "")) {
        keys.push("version");
    }
    for (topic, words) in [
        ("langage", &["langage", "en python", "en rust"][..]),
        ("stockage", &["base de données", "sqlite", "postgresql"][..]),
        ("couleur", &["couleur", "thème", "palette"][..]),
        ("port", &[" port ", "port="][..]),
        (
            "nom",
            &[
                "nom du projet",
                "nom de l’application",
                "nom de l'application",
            ][..],
        ),
    ] {
        if words.iter().any(|w| lower.contains(w)) {
            keys.push(topic);
        }
    }
    keys
}

pub(super) fn excluded(t: &Turn) -> bool {
    let workspace = &t.checkpoint.workspace;
    !workspace["command"].is_null()
        || !workspace["system"].is_null()
        || matches!(
            workspace["plan"]["action"].as_str(),
            Some("terminal" | "inventory" | "drivers" | "tools")
        )
}
pub(super) fn safe_project(input: &str) -> bool {
    !PRIVATE.is_match(input)
}

// Le texte conservé ne doit pas faire passer l'ancienne valeur pour la
// nouvelle lorsqu'une correction donne explicitement les deux.
fn replacement(line: &str) -> &str {
    static SWAP: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\b(?:remplace[rz]? .+? par |pas .+? mais )").unwrap());
    static BEFORE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\s+(?:au lieu de|et non|plutôt que)\s+").unwrap());
    let line = SWAP.find(line).map_or(line, |m| &line[m.end()..]);
    BEFORE.find(line).map_or(line, |m| &line[..m.start()])
}

#[derive(Default)]
pub(super) struct Decisions {
    replaced: HashSet<&'static str>,
    choices: Vec<(u8, String, String)>,
}

impl Decisions {
    pub(super) fn obsolete(&self, text: &str) -> bool {
        topics(text).iter().any(|key| self.replaced.contains(key))
    }

    // On parcourt les tours du plus récent au plus ancien.
    // Plusieurs lignes d'une même correction peuvent préciser deux noms.
    pub(super) fn read(&mut self, input: &str, id: Option<&str>, project: bool) {
        let mut covered = Vec::new();
        let mut code = false;
        // Je repère les blocs de code avant d'examiner les lignes du message.
        for line in input.lines().map(str::trim) {
            if line.starts_with("```") || line.starts_with("~~~") {
                code = !code;
                continue;
            }
            if code
                || line.is_empty()
                || line.starts_with('>')
                || (project && PRIVATE.is_match(line))
            {
                continue;
            }
            let line = line.rsplit_once('?').map_or(line, |(_, tail)| tail.trim());
            if line.is_empty() || RECALL.is_match(line) || FORMAT.is_match(line) {
                continue;
            }
            let priority = rank(line);
            if priority == 0 || self.obsolete(line) {
                continue;
            }
            covered.extend(topics(line));
            let Some(turn) = id else { continue };
            let value = compact(replacement(line), 360);
            if value.is_empty() || self.choices.iter().any(|(_, _, v)| v == &value) {
                continue;
            }
            // Je borne aussi le travail en mémoire sur les très longs fils.
            if self.choices.len() == 12 {
                let Some(i) = self.choices.iter().rposition(|(p, _, _)| *p < priority) else {
                    continue;
                };
                self.choices.remove(i);
            }
            self.choices.push((priority, turn.to_owned(), value));
        }
        self.replaced.extend(covered);
    }

    pub(super) fn lines(mut self) -> impl Iterator<Item = String> {
        self.choices
            .sort_by_key(|(priority, _, _)| std::cmp::Reverse(*priority));
        self.choices.into_iter().map(|(priority, id, value)| {
            let kind = if priority == 3 {
                "Correction"
            } else {
                "Décision"
            };
            format!("{kind} · {id} · {value}")
        })
    }
}
