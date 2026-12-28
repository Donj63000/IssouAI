//! Je départage des mesures comparables à partir des mentions de la fiche.
//! Les dates du système de fichiers et l'ordre du classement ne font pas foi.
use super::{LazyLock, Local, MEASURE, Regex, measures, search, words};
use chrono::NaiveDate;
use std::{borrow::Cow, collections::HashSet};

static REPLACEMENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"(?i)\b(?:(?:ce|cette|la|le)\s+(?:nouvelle?\s+)?(?:consigne|fiche|texte|règle|procédure|valeur)\s+)?(?:annule\s+et\s+)?remplace(?:\s+explicitement)?\s+(?:la|le|les|l['’]|une?|celui|celle|tou[ts]e?|[-−]?\d+)\b[^.;\r\n]*"
).unwrap()
});

// Je n'utilise pas l'ancienne valeur mentionnée dans « remplace 45 min »
// comme justification d'une durée encore en vigueur.
pub(super) fn current(text: &str) -> Cow<'_, str> {
    REPLACEMENT.replace_all(text, " ")
}

#[derive(PartialEq, Eq)]
pub(super) struct Key {
    words: HashSet<String>,
    versions: Vec<String>,
    codes: HashSet<String>,
    unit: String,
}

pub(super) struct Rule {
    pub(super) measurement: Option<(Key, String)>,
    valid: bool,
    since: Option<NaiveDate>,
    priority: u8,
    replaces: bool,
    previous: HashSet<String>,
}

fn date(s: &str) -> Option<NaiveDate> {
    ["%Y-%m-%d", "%d/%m/%Y", "%d-%m-%Y"]
        .into_iter()
        .find_map(|fmt| NaiveDate::parse_from_str(s, fmt).ok())
}

fn rule(item: &Local, today: NaiveDate) -> Rule {
    static VALIDITY: LazyLock<Regex> = LazyLock::new(|| {
        let day = r"(?:\d{4}-\d{2}-\d{2}|\d{1,2}[-/]\d{1,2}[-/]\d{4})";
        Regex::new(&format!(
            r"(?ix)\b(?:
            (?:valide|valable|applicable|en\s+vigueur|date\s+d['’]effet|validité)
            (?:\s+(?:à\s+partir\s+du|à\s+compter\s+du|depuis(?:\s+le)?|dès\s+le|du|le))?
            |à\s+(?:partir|compter)\s+du)
            \s*[:=]?\s*({day})(?:\s+au\s+({day}))?
            |\b(?:(?:valide|valable|applicable|en\s+vigueur)\s+)?jusqu['’]au\s+({day})"
        ))
        .unwrap()
    });
    let clean = current(&item.excerpt);
    let mut since = None;
    let mut until = None;
    let mut valid = !item.excerpt.is_empty();
    for cap in VALIDITY.captures_iter(&clean) {
        if let Some(start) = cap.get(1).and_then(|s| date(s.as_str())) {
            since = Some(start);
        }
        if let Some(end) = cap
            .get(2)
            .or_else(|| cap.get(3))
            .and_then(|s| date(s.as_str()))
        {
            until = Some(end);
        }
    }
    valid &= since.is_none_or(|d| d <= today) && until.is_none_or(|d| today <= d);
    let content = VALIDITY.replace_all(&clean, " ");
    let values = measures(&content);
    let measurement = if values.len() == 1 {
        values.into_iter().next().and_then(|value| {
            let unit = value.split_once(' ')?.1.to_owned();
            let label = MEASURE.replace_all(&content, " ");
            let words = words(&label);
            let codes = label
                .split(|c: char| !c.is_alphanumeric())
                .filter(|s| s.bytes().any(|b| b.is_ascii_digit()))
                .map(str::to_lowercase)
                .collect::<HashSet<_>>();
            if words.is_empty() && codes.is_empty() {
                return None;
            }
            Some((
                Key {
                    words,
                    versions: search::versions(&label),
                    codes,
                    unit,
                },
                value,
            ))
        })
    } else {
        None
    };
    let replacement = REPLACEMENT.find(&item.excerpt);
    Rule {
        measurement,
        valid,
        since,
        priority: match item.priority.as_str() {
            "high" => 2,
            "extra" => 0,
            _ => 1,
        },
        replaces: replacement.is_some(),
        previous: replacement
            .map(|m| measures(m.as_str()))
            .unwrap_or_default(),
    }
}

impl Rule {
    fn supersedes(&self, other: &Self) -> bool {
        let (Some((a, _)), Some((b, value))) = (&self.measurement, &other.measurement) else {
            return false;
        };
        if !self.valid || a != b {
            return false;
        }
        if let (Some(now), Some(then)) = (self.since, other.since)
            && now != then
        {
            return now > then;
        }
        if self.replaces != other.replaces {
            return self.replaces && (self.previous.is_empty() || self.previous.contains(value));
        }
        (self.since, self.priority) > (other.since, other.priority)
    }
}

pub(super) fn rules(items: &[Local]) -> Vec<(Rule, bool)> {
    let today = chrono::Local::now().date_naive();
    let rules: Vec<_> = items.iter().map(|p| rule(p, today)).collect();
    let active: Vec<_> = rules
        .iter()
        .map(|r| r.valid && !rules.iter().any(|alt| alt.supersedes(r)))
        .collect();
    rules.into_iter().zip(active).collect()
}

pub(crate) fn applicable(items: &[Local]) -> Vec<bool> {
    if items.is_empty() {
        return vec![];
    }
    rules(items).into_iter().map(|(_, active)| active).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reports::{citations, local_conflicts, verified_evidence};

    fn note(text: &str, priority: &str) -> Local {
        Local {
            excerpt: text.to_owned(),
            priority: priority.to_owned(),
            ..Default::default()
        }
    }

    #[test]
    fn une_consigne_remplacee_ne_peut_plus_justifier_de_mesure() {
        let old = note("Référence T42. Cuisson 45 min.", "high");
        let new = note(
            "Référence T42. Cuisson 38 min. Ce texte remplace la fiche précédente.",
            "smart",
        );
        let facts = [old.clone(), new];
        assert_eq!(applicable(&facts), [false, true]);
        let good = "La cuisson dure 38 min [M2].";
        assert_eq!(
            verified_evidence(good, &[], &facts, &[], false),
            (good.into(), false)
        );
        assert!(local_conflicts(&facts, &citations(good), good).is_none());
        let explicit = [
            old,
            note("Référence T42. Cuisson 38 min, remplace 45 min.", "smart"),
        ];
        assert_eq!(applicable(&explicit), [false, true]);
        for id in ["M1", "M2"] {
            let bad = format!("La cuisson dure 45 min [{id}].");
            assert_eq!(
                verified_evidence(&bad, &[], &explicit, &[], false),
                (String::new(), true)
            );
        }
    }

    #[test]
    fn les_priorites_ne_tranchent_que_des_fiches_comparables() {
        let facts = [
            note("Référence T42. Cuisson 45 min.", "extra"),
            note("Référence T42. Cuisson 38 min.", "high"),
            note("Référence T31. Cuisson 45 min.", "smart"),
            note("Référence T42. Refroidissement 52 min.", "smart"),
        ];
        assert_eq!(applicable(&facts), [false, true, true, true]);
        let equal = [
            note("Cuisson 45 min.", "high"),
            note("Cuisson 38 min.", "high"),
        ];
        let answer = "Cuisson 45 min [M1].";
        assert!(
            local_conflicts(&equal, &citations(answer), answer)
                .unwrap()
                .contains("38 min [M2]")
        );
    }

    #[test]
    fn dates_explicites_sans_utiliser_le_nom_la_revision_ou_la_date_windows() {
        let mut old = note(
            "Référence P22. Cuisson 45 min. Valide depuis le 01/01/2001.",
            "high",
        );
        old.title = "2099-12-31.txt".to_owned();
        let items = [
            old,
            note(
                "Référence P22. Cuisson 38 min. En vigueur à partir du 2002-02-01.",
                "smart",
            ),
            note(
                "Référence P22. Cuisson 37 min. Applicable à compter du 2999-01-01.",
                "high",
            ),
            note(
                "Autre réglage 19 min. Valable du 01/02/2003 au 01/03/2003.",
                "high",
            ),
            note(
                "Autre réglage 18 min. Valable jusqu’au 01/03/2004.",
                "smart",
            ),
        ];
        assert_eq!(applicable(&items), [false, true, false, false, false]);
    }
}
