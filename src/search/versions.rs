//! Je garde le numéro complet du correctif, y compris les suffixes de préversion.
use regex::Regex;
use std::{collections::HashSet, net::Ipv4Addr, sync::LazyLock};

static VERSION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?ix)\bv?([0-9]{1,5}(?:\.[0-9]{1,5}){1,3}
        (?:[-.]?(?:alpha|beta|preview|pre|rc|dev|hotfix|patch)[.-]?[0-9]{0,4}|[a-z][0-9]{0,3})?)\b",
    )
    .unwrap()
});
static BEFORE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:[€$£¥]|\b(?:eur|usd|gbp|cad|prix|coût|tarif|price|montant|valeur))\s*(?:(?:de|est|à|:|=)\s*)*$").unwrap()
});
static AFTER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\s*(?:[€$£¥%°]|\b(?:eur|usd|gbp|cad|euros?|dollars?|livres?|kg|g|cm|mm|m|km|mètres?|secondes?|ms|go|mo|gb|mb|ghz|mhz|hz|litres?|points?)\b)").unwrap()
});

// J'utilise les mêmes frontières de mots et alias pour le catalogue local
// et les pages Web. « Trust » n'est pas une occurrence de « Rust ».
static PRODUCT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:path\s+of\s+exile(?:\s+2\b)?|poe(?:\s?2\b)?|minecraft|blender|python|rust|excel|unity|ubuntu|windows|android)\b").unwrap()
});

pub(crate) fn products(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for token in PRODUCT.find_iter(text) {
        let name = token.as_str().to_lowercase();
        let name = if name.starts_with("path") || name.starts_with("poe") {
            if name.ends_with('2') && !text[token.end()..].starts_with('.') {
                "Path of Exile 2".to_owned()
            } else {
                "Path of Exile".to_owned()
            }
        } else {
            name
        };
        if !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

pub(crate) fn version_menu(text: &str) -> bool {
    static MENU: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:menu|navigation|archives?|versions? (?:précédentes?|antérieures?|disponibles?)|previous versions?|older versions?)\b").unwrap()
    });
    MENU.is_match(text) && VERSION.is_match(text)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProductVersion {
    pub product: String,
    pub version: String,
}

pub(crate) fn word_in(input: &str, name: &str) -> bool {
    let name = name.to_lowercase();
    input
        .split(|c: char| !c.is_alphanumeric())
        .any(|s| s.to_lowercase() == name)
}

impl ProductVersion {
    pub(crate) fn supported_by(&self, source: &crate::storage::Source, names: &[&str]) -> bool {
        let matches = |part: &str| {
            let found = versions(part);
            if found != [self.version.as_str()] || version_menu(part) {
                return false;
            }
            if self.product.is_empty() {
                return names.is_empty() || names.iter().any(|name| word_in(part, name));
            }
            products(&without_versions(part)) == [self.product.as_str()]
        };
        // Je ne rapproche pas le numéro d'un menu, le nom trouvé ailleurs
        // sur la page et une URL. Je conserve chaque passage avec sa portée.
        if source
            .excerpt
            .split(" […] ")
            .flat_map(str::lines)
            .any(matches)
        {
            return true;
        }
        // L'en-tête d'une page lue peut porter le couple complet pour un
        // extrait sans aucun numéro. Un simple résultat de recherche, un
        // nom concurrent ou un menu ne bénéficient pas de cette portée.
        source.read
            && !source.excerpt.trim().is_empty()
            && (!self.product.is_empty() || !names.is_empty())
            && versions(&source.excerpt).is_empty()
            && matches(&source.title)
            && products(&source.excerpt)
                .iter()
                .all(|product| product == &self.product)
    }
}

// Je parcours le texte d'origine avant de trier ou de dédupliquer les
// numéros. Deux logiciels peuvent porter le même numéro et un logiciel
// peut avoir plusieurs correctifs demandés dans une seule comparaison.
pub(crate) fn product_versions(
    input: &str,
    fallback: &str,
    wanted: &[String],
) -> Vec<ProductVersion> {
    if wanted.is_empty() {
        return Vec::new();
    }
    let mut all = products(&without_versions(input));
    if all.is_empty() {
        all = products(&without_versions(fallback));
    }
    if all.is_empty() {
        all.push(String::new());
    }
    let mut result = Vec::new();
    let mut last = 0;
    let mut active = Vec::new();
    for (token, raw) in candidates(input) {
        let names = products(&input[last..token.start()]);
        last = token.end();
        if !names.is_empty() {
            active = names;
        }
        if !wanted.iter().any(|v| v.eq_ignore_ascii_case(raw)) {
            continue;
        }
        for product in if active.is_empty() { &all } else { &active } {
            let pair = ProductVersion {
                product: product.clone(),
                version: raw.to_ascii_lowercase(),
            };
            if !result.contains(&pair) {
                result.push(pair);
            }
        }
    }
    for version in wanted {
        if !result.iter().any(|p| &p.version == version) {
            for name in &all {
                result.push(ProductVersion {
                    product: name.clone(),
                    version: version.clone(),
                });
            }
        }
    }
    result
}

fn candidates(text: &str) -> impl Iterator<Item = (regex::Match<'_>, &str)> {
    VERSION.captures_iter(text).filter_map(|m| {
        let token = m.get(0)?;
        let raw = m.get(1)?.as_str();
        let left = &text[..token.start()];
        let right = &text[token.end()..];
        // J'écarte les fragments d'adresses, les dates et les suites de chiffres
        // trop longues. Un point final dans une phrase reste possible.
        if left
            .strip_suffix('.')
            .is_some_and(|s| s.ends_with(|c: char| c.is_ascii_digit()))
            || right
                .strip_prefix('.')
                .is_some_and(|s| s.starts_with(|c: char| c.is_ascii_digit()))
            || raw.parse::<Ipv4Addr>().is_ok()
        {
            return None;
        }
        let pieces = raw.split('.').collect::<Vec<_>>();
        if pieces.len() == 3
            && [pieces[0], pieces[2]]
                .iter()
                .any(|s| s.len() == 4 && s.parse::<u16>().is_ok_and(|n| (1900..=2100).contains(&n)))
            && pieces[1]
                .parse::<u16>()
                .is_ok_and(|n| (1..=12).contains(&n))
        {
            return None;
        }
        if pieces.len() == 2 && raw == token.as_str() {
            let start = left.char_indices().rev().nth(40).map_or(0, |(pos, _)| pos);
            if BEFORE.is_match(&left[start..]) || AFTER.is_match(right) {
                return None;
            }
        }
        Some((token, raw))
    })
}

pub fn versions(text: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    candidates(text)
        .map(|(_, raw)| raw.to_ascii_lowercase())
        .filter(|s| seen.insert(s.clone()))
        .collect()
}

/// J'isole les mesures pour qu'une partie du numéro d'un correctif ne soit
/// jamais utilisée comme justificatif d'une quantité dans un rapport.
pub(crate) fn without_versions(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    for (token, _) in candidates(text) {
        out.push_str(&text[cursor..token.start()]);
        out.push(' ');
        cursor = token.end();
    }
    out.push_str(&text[cursor..]);
    out
}

pub fn matches_version(text: &str, version: &str) -> bool {
    let version = version.trim().trim_start_matches(['v', 'V']);
    candidates(text).any(|(_, s)| s.eq_ignore_ascii_case(version))
}

pub(super) fn version_word(word: &str) -> bool {
    word.contains('.') && candidates(word).any(|(token, _)| token.as_str() == word)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alias_et_versions_ne_traversent_pas_un_menu() {
        let versions = ["3.25.0".to_owned(), "3.24.0".to_owned()];
        let pairs = product_versions("PoE 3.25.0 et 3.24.0", "", &versions);
        assert_eq!(pairs.len(), 2);
        let mut page = crate::storage::Source {
            title: "PoE".into(),
            excerpt: "Path of Exile 3.25.0 ouvre la ligue. […] Menu : PoE 3.24.0".into(),
            url: "https://example.org/3.24.0".into(),
            read: true,
            provider: "test".into(),
        };
        assert!(pairs[0].supported_by(&page, &[]));
        assert!(!pairs[1].supported_by(&page, &[]));
        page.excerpt = "PoE2 3.25.0 ouvre la ligue.".into();
        assert!(!pairs[0].supported_by(&page, &[]));
        page.excerpt = "PoE 3.25.0 ouvre la ligue.".into();
        assert!(pairs[0].supported_by(&page, &[]));
        page.excerpt = "Mise à jour des autres jeux".into();
        page.title = "Sommaire 3.25.0".into();
        assert!(!pairs[0].supported_by(&page, &[]));
    }

    #[test]
    fn garde_les_suffixes_et_les_bornes_exactes() {
        assert_eq!(
            versions("PoE V3.25.0b puis 3.25.0B, Python 3.14rc1 et v1.2.3-rc.2."),
            ["3.25.0b", "3.14rc1", "1.2.3-rc.2"]
        );
        assert!(matches_version("Python v3.13.", "3.13"));
        assert!(matches_version("Correctif 3.25.0B", "v3.25.0b"));
        for other in ["3.25", "3.25.0", "3.25.0a", "13.25.0b", "3.25.0b1"] {
            assert!(!matches_version(other, "3.25.0b"), "{other}");
        }
        assert!(!matches_version("3.25.0", "3.25"));
        assert!(!matches_version("3.25.0b", "3.25.0"));
    }

    #[test]
    fn les_montants_mesures_et_adresses_ne_sont_pas_des_versions() {
        assert_eq!(
            versions(
                "Prix de 12.30 ou 4.99 € et $6.20, 2.7 kg, 1.2 m, 2025.11.26, 192.168.1.1. Version 3.13."
            ),
            ["3.13"]
        );
        assert!(!version_word("x3.12"));
        assert!(!version_word("1.2.3.4.5"));
        assert!(version_word("3.25.0b"));
        assert_eq!(
            without_versions("v3.25.0b à 12.50 € puis 3.14rc1 et 5.3 kg."),
            "  à 12.50 € puis   et 5.3 kg."
        );
    }
}
