//! Je privilégie les pages sur la bonne version puis je diversifie les sites
//! avant de consacrer du temps aux lectures réseau.
use super::{Source, public_url, shorten, versions};
use std::collections::HashSet;

pub fn site_key(raw: &str) -> String {
    let Ok(url) = public_url(raw) else {
        return String::new();
    };
    let Some(domain) = url.domain() else {
        return String::new();
    };
    // Deux sous-domaines du même éditeur ne valent pas deux confirmations.
    // C'est une clé de classement, jamais une décision d'accès réseau.
    let labels: Vec<_> = domain.split('.').collect();
    let n = labels.len();
    let composite = labels[n - 1].len() == 2
        && matches!(
            labels[n - 2],
            "ac" | "co" | "com" | "edu" | "gov" | "net" | "org"
        );
    labels[n.saturating_sub(if composite { 3 } else { 2 })..].join(".")
}

fn keywords(q: &str) -> Vec<String> {
    q.split_whitespace()
        .filter(|w| w.len() >= 3 && !super::versions::version_word(w))
        .map(str::to_lowercase)
        .filter(|w| {
            !matches!(
                w.as_str(),
                "les" | "des" | "the" | "avec" | "pour" | "sur" | "and"
            )
        })
        .collect()
}

// Les termes du sujet comptent même quand l'éditeur publie en anglais.
// Je les rapproche seulement pour le classement, sans modifier la page citée.
fn mentions(text: &str, term: &str) -> bool {
    let equivalents: &[&str] = match term {
        "ville" | "town" | "city" => &["ville", "town", "city", "settlement"],
        "ligue" | "league" => &["ligue", "league"],
        "capitale" | "capital" => &["capitale", "capital"],
        "dégâts" | "damage" => &["dégâts", "damage"],
        "compétences" | "skills" => &["compétence", "skill"],
        "prix" | "price" => &["prix", "price", "cost"],
        "changements" | "changes" => &["changements", "changes"],
        _ => return text.contains(term),
    };
    equivalents.iter().any(|w| text.contains(w))
}

fn hits(text: &str, terms: &[String]) -> usize {
    terms.iter().filter(|w| mentions(text, w)).count()
}

fn overlap(found: &[String], target: &[String]) -> bool {
    target.iter().any(|v| found.contains(v))
}

/// Je classe les passages séparément. Un tableau de versions ou le menu d'un
/// site ne doit pas faire remonter tous les paragraphes de sa page.
pub(super) fn useful(text: &str, q: &str) -> String {
    let terms = keywords(q);
    let target = versions(q);
    let words: Vec<_> = text.split_whitespace().collect();
    let mut ranked = Vec::new();
    let mut frequency = vec![0usize; terms.len()];
    let mut headings = Vec::new();
    let mut heading = None;
    for (i, chunk) in words.chunks(75).enumerate() {
        let body = chunk.join(" ").to_lowercase();
        let terms_here = terms
            .iter()
            .enumerate()
            .filter_map(|(j, w)| mentions(&body, w).then_some(j))
            .collect::<Vec<_>>();
        let exact = if target.is_empty() {
            false
        } else {
            let found = versions(&body);
            // Je relève le titre AVANT de réordonner les passages. Une
            // autre version (même suffixée) ou un menu interrompt la portée.
            if !found.is_empty() {
                heading = None;
                if found.len() == 1 && target.contains(&found[0]) {
                    heading = release_heading(chunk, &found[0]).map(|text| (i, text));
                }
            }
            headings.push(heading.as_ref().and_then(|(start, title)| {
                (found.is_empty() && i - start <= 5).then(|| title.clone())
            }));
            if !found.is_empty() && !overlap(&found, &target) {
                continue;
            }
            overlap(&found, &target)
        };
        if exact || !terms_here.is_empty() || i == 0 {
            for j in &terms_here {
                frequency[*j] += 1;
            }
            ranked.push((i, exact, terms_here));
        }
    }
    // Une occurrence rare de la caractéristique demandée doit passer devant
    // les mentions répétées du logiciel dans les menus et pieds de page.
    let score = |ids: &[usize]| ids.iter().map(|&j| 1000 / frequency[j]).sum::<usize>();
    ranked.sort_by_cached_key(|(_, exact, ids)| std::cmp::Reverse((score(ids), *exact)));
    if let Some(i) = ranked.iter().position(|(_, exact, _)| *exact) {
        ranked[..=i].rotate_right(1);
    }
    let mut excerpts = Vec::new();
    let mut seen = HashSet::new();
    for (index, _, _) in ranked {
        let start = index * 75;
        let end = (start + 75).min(words.len());
        let body = words[start..end].join(" ");
        let part = match headings.get(index) {
            Some(Some(title)) => shorten(&format!("{title} … {body}"), 900),
            _ => shorten(&body, 900),
        };
        if seen.insert(part.to_lowercase()) {
            excerpts.push(part);
        }
        if excerpts.len() == 4 {
            break;
        }
    }
    excerpts.join(" […] ")
}

// Je ne répète que les mots imprimés dans un véritable intitulé. Une
// mention isolée de la version dans le texte d'un article ne suffit pas.
fn release_heading(chunk: &[&str], v: &str) -> Option<String> {
    static HEADING: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
        r"(?i)\b(?:content update|mise à jour|release notes|patch notes|notes de version|version)\s*[:–-]?\s*v?\d+(?:\.\d+){1,3}[a-z0-9]*\b|\bv?\d+(?:\.\d+){1,3}[a-z0-9]*\s*[:–-]?\s*(?:patch notes|release notes|content update|notes de mise à jour)\b"
    ).unwrap()
    });
    let text = chunk.join(" ");
    let label = HEADING.find(&text)?.as_str();
    if versions(label) != [v] {
        return None;
    }
    Some(label.to_owned())
}

pub(super) fn relevant(text: &str, q: &str) -> bool {
    let terms = keywords(q);
    hits(&text.to_lowercase(), &terms) > 0
        || overlap(&versions(text), &versions(q))
        || terms.is_empty() && text.to_lowercase().contains(&q.to_lowercase())
}

/// Le classement précède l'affectation des numéros de citation par l'agent.
/// Après les redirections, je compte à nouveau les domaines réellement lus.
pub(super) fn ranked(sources: Vec<Source>, q: &str, after_read: bool) -> Vec<Source> {
    let target = versions(q);
    let terms = keywords(q);
    let mut candidates = Vec::new();
    for source in sources {
        let site = site_key(&source.url);
        let title = source.title.to_lowercase();
        let excerpt = source.excerpt.to_lowercase();
        let exact_title = overlap(&versions(&title), &target);
        let exact_text = overlap(&versions(&excerpt), &target);
        if site.is_empty()
            || after_read
                && (excerpt.is_empty()
                    || !target.is_empty() && !exact_title && !exact_text
                    || !relevant(&format!("{title} {excerpt}"), q))
        {
            continue;
        }
        let stem = site.split('.').next().unwrap_or("");
        let publisher = site.ends_with(".gov")
            || site.ends_with(".gouv.fr")
            || terms.iter().any(|w| w.len() >= 4 && stem == w)
            || (stem.len() >= 5 && q.to_lowercase().replace(' ', "").contains(stem));
        let score = (
            exact_title || exact_text,
            publisher,
            source.read,
            exact_text,
            hits(&title, &terms) * 2 + hits(&excerpt, &terms),
        );
        candidates.push((source, site, score));
    }
    candidates.sort_by_key(|(_, _, score)| std::cmp::Reverse(*score));
    let mut urls = HashSet::new();
    let mut sites = HashSet::new();
    let mut distinct = Vec::new();
    let mut extra = Vec::new();
    for (source, site, _) in candidates {
        if !urls.insert(source.url.clone()) {
            continue;
        }
        if sites.insert(site) {
            distinct.push(source);
        } else {
            extra.push(source);
        }
    }
    distinct.extend(extra);
    distinct
}

#[cfg(test)]
mod tests {
    use super::*;

    fn article(url: &str, text: &str, read: bool) -> Source {
        Source {
            title: "Documentation technique".into(),
            url: format!("https://{url}"),
            excerpt: text.into(),
            read,
            provider: "Exa".into(),
        }
    }

    #[test]
    fn diversifie_les_sites_apres_lecture_sans_compter_les_sous_domaines() {
        let sources = vec![
            article("forum.example.com/1", "Python 3.13", true),
            article("www.python.org/notes", "Python 3.13", true),
            article("docs.python.org/manuel", "Python 3.13", true),
            article("python.org/ancien", "Python 3.13.1", true),
            article("forum.example.com/1", "Python 3.13", false),
            article("divers.fr", "", false),
        ];
        let order = ranked(sources, "Python 3.13", true);
        assert_eq!(order.len(), 3);
        assert_eq!(site_key(&order[0].url), "python.org");
        assert_eq!(site_key(&order[1].url), "example.com");
        assert_eq!(site_key(&order[2].url), "python.org");
        assert_eq!(
            site_key("https://docs.exemple.co.uk/guide"),
            "exemple.co.uk"
        );
        assert_ne!(site_key("https://a.com.au/"), site_key("https://b.com.au/"));
    }

    #[test]
    fn les_intertitres_suivent_les_passages_sans_deborder_sur_un_autre_correctif() {
        let fixture = format!(
            "Content Update 6.4.0 {}Build the town of Nordport. {}Version 6.4.0b {} Build the town of Sudport.",
            "test ".repeat(72),
            "test ".repeat(70),
            "test ".repeat(77)
        );
        let out = useful(&fixture, "town 6.4.0");
        let part = out.split(" […] ").find(|x| x.contains("Nordport")).unwrap();
        assert!(part.contains("Content Update 6.4.0"));
        assert!(
            !out.split(" […] ")
                .any(|x| x.contains("Sudport") && x.contains("6.4.0"))
        );
        let menu = format!("Versions 6.4.0 6.4.1 {} City of Sudport.", "x ".repeat(77));
        assert!(
            !useful(&menu, "city 6.4.0")
                .split(" […] ")
                .any(|x| x.contains("Sudport") && x.contains("6.4.0"))
        );
    }

    #[test]
    fn le_mot_rare_de_la_relance_prime_sur_les_menus() {
        let text = format!(
            "{}The capital city was founded by the river. Build the town of Oakdale. {}",
            "Example League patch notes 3.25.0 ".repeat(120),
            "Example League release notes 3.25.0 ".repeat(100)
        );
        let out = useful(&text, "Example League ville 3.25.0");
        assert!(out.contains("3.25.0") && out.contains("Oakdale"), "{out}");
    }

    #[test]
    fn remonte_un_correctif_au_milieu_de_la_page_et_ecarte_les_autres() {
        let text = format!(
            "{}{}{}{}",
            "Path of Exile 3.25.0 ".repeat(75),
            "autre ".repeat(75),
            "Version 3.25.0b correctif des compétences ".repeat(15),
            "paragraphe ".repeat(150)
        );
        let extrait = useful(&text, "Path of Exile 3.25.0b");
        assert!(extrait.contains("3.25.0b correctif"));
        assert!(!extrait.contains("3.25.0 "));
        assert!(extrait.chars().count() < 3700);
    }
}
