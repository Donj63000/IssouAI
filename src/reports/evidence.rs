//! Je contrôle chaque affirmation avant sa diffusion, pas seulement la présence
//! d'un numéro de source quelque part dans la réponse.
use crate::{agent::working::quantities, knowledge::Passage as Local, search, storage::Source};
use pulldown_cmark::{Event, Options, Parser, Tag};
use regex::Regex;
use std::{collections::HashSet, sync::LazyLock};

mod authority;
pub(crate) use authority::applicable;

static REFERENCE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[(M?[0-9]{1,8})\]").unwrap());
static GROUP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[M?[0-9]{1,8}\](?:[ \t]*,?[ \t]*\[M?[0-9]{1,8}\])*").unwrap());
static SENTENCE: LazyLock<Regex> = LazyLock::new(|| {
    // Une citation située juste après le point appartient à la phrase qui le précède.
    Regex::new(
        r"[.!?;](?:\*{1,2})?(?:[ \t]*\[M?[0-9]+\](?:[ \t]*,?[ \t]*\[M?[0-9]+\])*)?(?:[ \t]+|$)",
    )
    .unwrap()
});

// Les deux listes sont numérotées à partir de 1. Je ne transforme jamais
// l'indice d'une fiche en indice d'une page, même après une réécriture.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Citation {
    Web(usize),
    Local(usize),
}

impl Citation {
    fn parse(token: &str) -> Option<Self> {
        let digits = token.trim_start_matches('M');
        if digits.starts_with('0') {
            return None;
        }
        let id = digits.parse().ok()?;
        Some(if token.starts_with('M') {
            Self::Local(id)
        } else {
            Self::Web(id)
        })
    }
}

pub(crate) fn citations(text: &str) -> HashSet<Citation> {
    let mut ids = HashSet::new();
    super::outside_code(text, |plain| {
        ids.extend(
            REFERENCE
                .captures_iter(plain)
                .filter_map(|m| Citation::parse(&m[1])),
        );
        String::new()
    });
    ids
}

// Lorsque le Web est requis, une note privée peut attester le budget ou les
// choix de la personne, mais ne remplace jamais une règle publique.
pub(crate) fn personal(text: &str) -> bool {
    static PERSONAL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)\b(?:mes|mon|ma|tes|ton|ta|votre|vos|notre|nos|budget|fiche|notes locales|en interne|recette|préférences?|personnel(?:le)?|privé(?:e)?|my|your)\b"
    ).unwrap()
    });
    PERSONAL.is_match(text)
}

// Je ne déduis une contradiction chiffrée que dans le cas non ambigu
// d'un même libellé, d'une même unité et d'une seule valeur par passage.
pub(crate) fn local_conflicts(
    items: &[Local],
    cited: &HashSet<Citation>,
    answer: &str,
) -> Option<String> {
    if items.len() < 2 {
        return None;
    }
    let displayed = measures(answer);
    let mut groups = Vec::new();
    for (i, (rule, active)) in authority::rules(items).into_iter().enumerate() {
        if active && let Some((key, value)) = rule.measurement {
            groups.push((i + 1, key, value));
        }
    }
    let mut rows = Vec::new();
    for (id, key, value) in &groups {
        if !cited.contains(&Citation::Local(*id)) || !displayed.contains(value) {
            continue;
        }
        for (other, k, alt) in &groups {
            if k != key || alt == value {
                continue;
            }
            if cited.contains(&Citation::Local(*other)) && displayed.contains(alt) {
                return Some(String::new());
            }
            rows.push(format!("{value} [M{id}] ou {alt} [M{other}]"));
        }
    }
    (!rows.is_empty()).then(|| {
        format!(
            "\n\nValeurs contradictoires dans les fiches locales\n\n- {}",
            rows.join("\n- ")
        )
    })
}

fn category(word: &str) -> Option<&'static str> {
    match word {
        "ville" | "town" | "city" | "settlement" => Some("ville"),
        "capitale" | "capital" => Some("capitale"),
        "ligue" | "league" => Some("ligue"),
        "région" | "region" => Some("région"),
        "village" => Some("village"),
        "pays" | "country" => Some("pays"),
        "fleuve" | "rivière" | "river" => Some("rivière"),
        "île" | "island" => Some("île"),
        _ => None,
    }
}

fn words(text: &str) -> HashSet<String> {
    // Ces mots de liaison sont trop fréquents pour établir une correspondance.
    static COMMON: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
        "les des une aux est sont avec sans qui que sur vers dans pour par son ses leur \
        ces cette celui cet elle ils vous nous selon été fait plus pourrait comme après \
        mais the and with for are this which source sources version versions patch mise \
        jour notes officielle"
            .split_whitespace()
            .collect()
    });
    text.split(|c: char| !c.is_alphabetic())
        .filter(|s| s.chars().count() > 2 || matches!(*s, "cm" | "mm"))
        .map(str::to_lowercase)
        .filter(|w| !COMMON.contains(w.as_str()))
        .map(|w| match w.as_str() {
            "damage" | "damages" => "dégât".into(),
            "speed" => "vitesse".into(),
            "skill" | "skills" => "compétence".into(),
            "leagues" => "ligue".into(),
            "towns" | "cities" => "ville".into(),
            "introduced" | "introduit" | "introduite" | "added" | "ajouté" | "ajoutée"
            | "ajoute" => "ajout".into(),
            "increased" | "augmenté" | "augmentent" | "augmente" | "augmentée" => "hausse".into(),
            "reduced" | "réduit" | "réduite" | "diminuent" | "diminue" => "baisse".into(),
            "price" => "prix".into(),
            "cm" => "centimètre".into(),
            "mm" => "millimètre".into(),
            _ if w.len() > 6 && w.ends_with("ent") => w[..w.len() - 2].to_owned(),
            _ if w.len() > 4 && w.ends_with('s') => w[..w.len() - 1].to_owned(),
            _ => category(&w).map_or(w, str::to_owned),
        })
        .collect()
}

// Une page peut mentionner à la fois le nom d'une ville et celui d'une région.
// Pour « la ville à développer dans cette région est X », je retiens le premier
// nom commun et je cherche sa relation avec X dans le passage, hors du titre.
struct NamedFact {
    kind: &'static str,
    name: String,
    spelling: String,
}

impl NamedFact {
    fn parse(fact: &str) -> Option<Self> {
        static LINK: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?i)\b(?:est|reste|s['’]appelle|se nomme|se nommera|porte le nom de|is called|is named|is)\b|:").unwrap()
        });
        static NAME: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r#"^\s*(?:(?:the|le|la)\s+)?[\s«»"'“”]*([\p{Lu}][\p{L}’'-]*(?:\s+(?:(?:of|the|and|de|du|la|des)\s+)?\p{Lu}[\p{L}’'-]*)*)"#).unwrap()
        });
        // Après une proposition introductive, c'est le sujet du verbe
        // déclaratif qui indique le type de nom attendu.
        let fact = fact
            .rsplit_once(',')
            .filter(|(_, end)| {
                LINK.is_match(end)
                    && end
                        .to_lowercase()
                        .split(|c: char| !c.is_alphabetic())
                        .any(|w| category(w).is_some())
            })
            .map_or(fact, |(_, end)| end);
        let kind = fact
            .to_lowercase()
            .split(|c: char| !c.is_alphabetic())
            .find_map(category)?;
        for link in LINK.find_iter(fact) {
            let before = fact[..link.start()].trim();
            let after = &fact[link.end()..];
            // J'accepte aussi l'ordre inverse, par exemple « X est la capitale ».
            if let Some(name) = NAME
                .captures(after)
                .or_else(|| NAME.captures(before).filter(|m| m[0].len() == before.len()))
            {
                let spelling = name[1].trim_end_matches(['\'', '’', '-']);
                return Some(Self {
                    kind,
                    name: spelling.to_lowercase(),
                    spelling: spelling.to_owned(),
                });
            }
        }
        None
    }

    fn confirmed_by(&self, text: &str) -> bool {
        // Je traverse uniquement des mots de liaison. Dans « the town of X,
        // homeland of Y », X est donc bien la ville et Y ne l'est pas.
        let near = |part: &str, reverse: bool| {
            let mut words = part
                .split(|c: char| !c.is_alphabetic())
                .filter(|w| !w.is_empty());
            for _ in 0..=4 {
                let Some(word) = (if reverse {
                    words.next_back()
                } else {
                    words.next()
                }) else {
                    return false;
                };
                if !matches!(
                    word,
                    "le" | "la"
                        | "un"
                        | "une"
                        | "de"
                        | "du"
                        | "d"
                        | "est"
                        | "appelée"
                        | "nommée"
                        | "nouvelle"
                        | "the"
                        | "a"
                        | "of"
                        | "is"
                        | "called"
                        | "named"
                        | "known"
                        | "as"
                        | "new"
                        | "challenge"
                ) {
                    return category(word) == Some(self.kind);
                }
            }
            false
        };
        // Dans « X Challenge League », le type appartient déjà à
        // l'intitulé. J'exige toujours le nom complet et le même type,
        // sans déduire qu'un simple suffixe comme « City » suffit.
        let typed_label = self.kind == "ligue"
            && self
                .name
                .strip_suffix(" challenge league")
                .is_some_and(|s| !s.is_empty());
        text.split(['.', '!', '?', ';', '\n']).any(|line| {
            line.match_indices(self.name.as_str()).any(|(i, name)| {
                let before = &line[..i];
                let after = &line[i + name.len()..];
                // Les sommaires répètent parfois le nom sous une forme
                // abrégée, juste après le nom complet et avant la catégorie.
                let repeated = self.name.split_once(' ').is_some_and(|(first, _)| {
                    let next = after
                        .trim_start()
                        .strip_prefix("the ")
                        .unwrap_or(after.trim_start());
                    first.len() >= 4
                        && next
                            .strip_prefix(first)
                            .is_some_and(|rest| rest.starts_with(' ') && near(rest, false))
                });
                !before.ends_with(char::is_alphabetic)
                    && !after.starts_with(char::is_alphabetic)
                    && (typed_label || near(before, true) || near(after, false) || repeated)
            })
        })
    }
}

// Une réponse peut reprendre les mots du produit tout en inventant le nom
// d'une fonctionnalité ou d'un lieu. Je contrôle séparément les noms à
// majuscule. Je retiens aussi le premier mot quand il désigne le sujet.
fn names(text: &str) -> HashSet<String> {
    static SUBJECT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"^\W*\p{Lu}\p{L}+[\s»"’”]+(?:est|reste|désigne|correspond|a été|is)\b"#)
            .unwrap()
    });
    text.split(|c: char| !c.is_alphabetic())
        .filter(|s| !s.is_empty())
        .skip(usize::from(!SUBJECT.is_match(text)))
        .filter(|s| {
            s.starts_with(char::is_uppercase)
                && !matches!(
                    *s,
                    "English" | "Anglais" | "French" | "Français" | "Web" | "Internet"
                )
        })
        .flat_map(words)
        .collect()
}

// Je rapproche la grandeur de son unité, même dans une phrase contenant plusieurs
// mesures. Une distance de 330 m ne justifie pas une vitesse de 330 km/h.
static MEASURE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?ix)(?:^|[^\d.,])([−-]?\d+(?:[.,]\d+)?)\s*(%|€|\$|(?:km/h|m/s|°[cf]|[kmgt]?[ob]|[kmg]?hz|[ckm]?m|(?:kilo|centi|milli)?mètres?|met(?:er|re)s?|kg/s|[km]?g|(?:kilo|milli)?grammes?|[cm]?l|(?:centi|milli)?litres?|ms|s|sec(?:ondes?|onds?)?|min|minutes?|h|heures?|jours?|ans?|euros?|dollars?|divines?|divins?)\b)").unwrap()
});
fn measures(text: &str) -> HashSet<String> {
    // Dans une équivalence explicite, « un centimètre » et « 1 cm »
    // désignent la même mesure. Un article devant un autre nom ne compte pas.
    static ONE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)^\s*un\s+((?:kilo|centi|milli)?(?:mètre|litre|gramme)|[ckm]?[mlg])\s+(vaut|correspond|égale|équivaut|représente|=)"
    ).unwrap()
    });
    let text = ONE.replace(text, "1 $1 $2");
    MEASURE
        .captures_iter(&text)
        .map(|cap| {
            let raw = cap[2].to_lowercase();
            let unit = match raw.as_str() {
                "mètre" | "mètres" | "meter" | "meters" | "metre" | "metres" => "m",
                "kilomètre" | "kilomètres" => "km",
                "centimètre" | "centimètres" => "cm",
                "millimètre" | "millimètres" => "mm",
                "gramme" | "grammes" => "g",
                "kilogramme" | "kilogrammes" => "kg",
                "milligramme" | "milligrammes" => "mg",
                "litre" | "litres" => "l",
                "centilitre" | "centilitres" => "cl",
                "millilitre" | "millilitres" => "ml",
                "minutes" | "minute" => "min",
                "heure" | "heures" => "h",
                "euro" | "euros" => "€",
                "dollar" | "dollars" => "$",
                "sec" | "seconde" | "secondes" | "second" | "seconds" | "s" => "s",
                "ms" | "m/s" => &raw,
                "divine" | "divines" | "divin" | "divins" => "div",
                _ => raw.trim_end_matches('s'),
            };
            format!("{} {unit}", cap[1].replace('−', "-").replace(',', "."))
        })
        .collect()
}

// Une réponse chiffrée très courte peut omettre son renvoi. Je ne le
// complète qu'en lecture locale, avec un seul extrait, une seule phrase et
// toutes les valeurs, unités et notions présentes dans cette phrase.
pub(crate) fn cite_measure(question: &str, answer: &str, item: &Local) -> Option<String> {
    let answer = answer.trim();
    let excerpt = item.excerpt.trim();
    if answer.len() > 160
        || excerpt.len() > 320
        || [answer, excerpt].iter().any(|s| {
            s.contains(['[', ']', '`', '|', '\n', '\r', '#'])
                || SENTENCE.find(s).is_some_and(|m| m.end() < s.len())
        })
    {
        return None;
    }
    let source = Passage::new(excerpt);
    if source.measures.is_empty()
        || words(question).is_disjoint(&source.words)
        || [
            "pas", "aucun", "jamais", "sans", "non", "environ", "moins", "plus",
        ]
        .iter()
        .any(|w| source.text.split_whitespace().any(|s| s == *w))
    {
        return None;
    }
    let text = answer.trim_end_matches('.').trim();
    let fact = Passage::new(text);
    if fact.numbers.is_empty()
        || !fact.numbers.is_subset(&source.numbers)
        || !fact.measures.is_subset(&source.measures)
        || fact.words.iter().any(|w| {
            !source.words.contains(w)
                && !matches!(
                    w.as_str(),
                    "vaut" | "correspond" | "équivaut" | "représente" | "égale" | "soit"
                )
        })
    {
        return None;
    }
    if fact.measures.is_empty() {
        if !text.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let mut matches = source
            .measures
            .iter()
            .filter(|m| m.split_once(' ').is_some_and(|(n, _)| n == text));
        let measure = matches.next()?;
        if matches.next().is_some() {
            return None;
        }
        if question.to_lowercase().contains("unité") {
            return Some(format!("{measure} [M1]."));
        }
    }
    Some(format!("{text} [M1]."))
}

struct Passage {
    text: String,
    words: HashSet<String>,
    numbers: HashSet<String>,
    measures: HashSet<String>,
    versions: Vec<String>,
    products: Vec<String>,
    measured_parts: std::cell::OnceCell<Vec<Passage>>,
}

impl Passage {
    fn new(text: &str) -> Self {
        let versions = search::versions(text);
        let without;
        let text = if versions.is_empty() {
            text
        } else {
            without = search::without_versions(text);
            &without
        };
        let measures = measures(text);
        let mut numbers = quantities(text);
        // J'accepte aussi la graphie sans espace « 330m ».
        numbers.extend(
            measures
                .iter()
                .filter_map(|m| m.split_once(' ').map(|(n, _)| n.to_owned())),
        );
        let products = search::products(text);
        let mut terms = words(text);
        if products
            .iter()
            .any(|name| name.starts_with("Path of Exile"))
        {
            terms.extend(["path", "exile", "poe"].map(str::to_owned));
        }
        Self {
            text: text.to_lowercase(),
            words: terms,
            numbers,
            measures,
            versions,
            products,
            measured_parts: Default::default(),
        }
    }

    fn supports(
        &self,
        claim: &Passage,
        names: &HashSet<String>,
        title: &HashSet<String>,
        named_fact: Option<&NamedFact>,
    ) -> Result<(), &'static str> {
        if !self.products.is_empty()
            && claim
                .products
                .iter()
                .any(|name| !self.products.contains(name))
        {
            return Err("produit différent dans le passage");
        }
        if named_fact.is_some_and(|fact| !fact.confirmed_by(&self.text)) {
            return Err("relation type-nom absente");
        }
        if names
            .iter()
            .any(|name| !self.words.contains(name) && !title.contains(name))
        {
            return Err("nom propre absent");
        }
        if !claim.numbers.is_subset(&self.numbers) || !claim.measures.is_subset(&self.measures) {
            return Err("valeur ou unité absente");
        }
        if ["hausse", "baisse"]
            .iter()
            .any(|w| claim.words.contains(*w) && !self.words.contains(*w))
        {
            return Err("sens de variation absent");
        }
        let related = self.words.intersection(&claim.words).take(2).count();
        // Le nom propre reste identique dans un passage traduit. Un terme
        // présent uniquement dans le titre ne suffit jamais à lui seul.
        let named = names.iter().any(|name| self.words.contains(name));
        if related == 1 && named && names.len() > 1 {
            return Ok(());
        }
        let numerical = !claim.numbers.is_empty() || !claim.measures.is_empty();
        if numerical && claim.words.len() <= 1 {
            let confirmed = related > 0
                || claim.words.is_empty()
                || (!claim.measures.is_empty()
                    && claim.words.iter().all(|w| {
                        matches!(
                            w.as_str(),
                            "mètre"
                                | "meter"
                                | "kilomètre"
                                | "euro"
                                | "dollar"
                                | "gramme"
                                | "kilogramme"
                                | "litre"
                        )
                    }));
            return confirmed
                .then_some(())
                .ok_or("mesure sans sujet correspondant");
        }
        (related
            >= if claim.words.len() < 3 || !claim.measures.is_empty() {
                1
            } else {
                2
            })
        .then_some(())
        .ok_or("rapprochement lexical insuffisant")
    }

    // Un changement de mesure peut être annoncé en deux phrases. Je ne
    // rattache le pronom qu'au sujet nommé qui le précède immédiatement.
    // L'ancienne valeur n'est jamais une preuve de la valeur d'arrivée.
    fn final_measure(&self, claim: &Self) -> bool {
        static CHANGE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(
                r"(?x)
                \b(?P<subject>(?P<article>la|le)\s+\pL+(?:\s+[\pL’-]+){1,3})\s+
                (?:grandit|augmente|diminue|baisse|évolue|change|s['’]élève)
                (?:\s+\pL+ment)?\.\s+
                de\s+(?P<before>\d+(?:[.,]\d+)?\s*\pL+),\s+
                (?P<pronoun>elle|il)\s+passe\s+à\s+
                (?P<after>\d+(?:[.,]\d+)?\s*\pL+)
                (?:\s+de\s+(?:haut|long|large|profondeur))?\s*(?:[.!?]|$)
            ",
            )
            .unwrap()
        });
        if claim.measures.len() != 1 || !self.text.contains("passe à") {
            return false;
        }
        CHANGE.captures_iter(&self.text).any(|c| {
            if (&c["article"] == "la") != (&c["pronoun"] == "elle")
                || c["subject"]
                    .split_whitespace()
                    .any(|w| matches!(w, "et" | "ou"))
                || !claim.text.match_indices(&c["subject"]).any(|(i, subject)| {
                    let before = claim.text[..i].trim();
                    let after = &claim.text[i + subject.len()..];
                    (before.is_empty()
                        || before.ends_with(',')
                        || matches!(before, "la hauteur de" | "la longueur de" | "la largeur de"))
                        && !after.starts_with(char::is_alphabetic)
                })
            {
                return false;
            }
            let after = measures(&c["after"]);
            if after != claim.measures {
                return false;
            }
            let before = measures(&c["before"]);
            before.iter().any(|a| {
                after.iter().any(|b| {
                    a != b && a.split_once(' ').map(|p| p.1) == b.split_once(' ').map(|p| p.1)
                })
            })
        })
    }

    // Deux mesures dans un même passage ne sont pas interchangeables. Je
    // compare les portions de phrase qui portent chacune un chiffre, même
    // si le modèle a repris plusieurs ingrédients sur une seule ligne.
    fn associates_measures(&self, claim: &Self) -> bool {
        static SEPARATOR: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?i)(?:[.;,!?]\s+|\r?\n+|\s+(?:et|and|mais|but)\s+)").unwrap()
        });
        if claim.measures.is_empty() {
            return true;
        }
        // Même si le titre cite le sujet, une unité ou un verbe communs
        // ne relient pas des extraits séparés. Je vérifie d'abord le passage
        // entier, puis la portion qui porte chaque mesure.
        {
            let mut subjects = claim
                .words
                .iter()
                .filter(|w| {
                    !matches!(
                        w.as_str(),
                        "pèse"
                            | "mesure"
                            | "vaut"
                            | "correspond"
                            | "égale"
                            | "équivaut"
                            | "représente"
                            | "soit"
                            | "gramme"
                            | "kilogramme"
                            | "mètre"
                            | "millimètre"
                            | "centimètre"
                            | "kilomètre"
                            | "litre"
                            | "euro"
                            | "dollar"
                            | "meter"
                            | "divine"
                            | "divin"
                    )
                })
                .peekable();
            if subjects.peek().is_some() && !subjects.any(|word| self.words.contains(word)) {
                return false;
            }
        }
        if self.measures.len() < 2 || self.final_measure(claim) {
            return true;
        }
        let parts = self.measured_parts.get_or_init(|| {
            SEPARATOR
                .split(&self.text)
                .filter(|s| s.bytes().any(|b| b.is_ascii_digit()))
                .map(Self::new)
                .collect()
        });
        SEPARATOR
            .split(&claim.text)
            .filter(|s| s.bytes().any(|b| b.is_ascii_digit()))
            .map(Self::new)
            .all(|piece| {
                piece.measures.is_empty()
                    || parts.iter().any(|part| {
                        if !piece.measures.is_subset(&part.measures) {
                            return false;
                        }
                        // Un verbe ou l'unité en toutes lettres peuvent être
                        // répétés sur toutes les lignes. Le sujet, lui, doit
                        // figurer sur celle qui porte cette valeur.
                        let linked = piece.words.intersection(&self.words)
                            .all(|word| part.words.contains(word));
                        // Une équivalence telle que « 1 cm = 10 mm » ne
                        // possède pas de sujet distinct des deux unités.
                        static EQUIVALENCE: LazyLock<Regex> = LazyLock::new(|| {
                            Regex::new(r"(?i)^\s*(?:un|\d+(?:[.,]\d+)?)\s*\pL+\s*(?:correspond à|vaut|équivaut à|=)\s*\d+(?:[.,]\d+)?\s*\pL+[. ]*$").unwrap()
                        });
                        linked && (part.measures.len() == 1 && (piece.words.is_empty() || !part.words.is_disjoint(&piece.words))
                            || part.text.contains(piece.text.trim().trim_end_matches('.'))
                            || EQUIVALENCE.is_match(&part.text))
                    })
            })
    }

    fn from_text(title: &str, excerpt: &str, local: bool) -> Vec<Self> {
        let title_versions = if !local && search::version_menu(title) {
            Vec::new()
        } else {
            search::versions(title)
        };
        let mut passages = Vec::new();
        for part in excerpt.split(" […] ").filter(|s| !s.trim().is_empty()) {
            if !local && search::version_menu(part) {
                continue;
            }
            // J'isole les paragraphes de deux versions voisines. Un menu affichant
            // les deux numéros à la fois n'est pas une preuve pour l'une d'elles.
            if search::versions(part).len() > 1 {
                let mut start = 0;
                let mut active = Vec::new();
                for end in SENTENCE
                    .find_iter(part)
                    .map(|m| m.end())
                    .chain([part.len()])
                {
                    if end == start {
                        continue;
                    }
                    let mut line = Passage::new(&part[start..end]);
                    start = end;
                    if !line.versions.is_empty() {
                        active.clone_from(&line.versions);
                    }
                    line.versions.clone_from(&active);
                    passages.push(line);
                }
            } else {
                let mut passage = Passage::new(part);
                if passage.versions.is_empty() {
                    passage.versions.clone_from(&title_versions);
                }
                passages.push(passage);
            }
        }
        passages
    }
}

struct Evidence<'a> {
    sources: &'a [Source],
    memory: &'a [Local],
    current: Vec<bool>,
    public: bool,
    versions: &'a [String],
    // Dans un rapport, je ne reparcours pas le même extrait à chaque phrase.
    passages: Vec<Option<Vec<Passage>>>,
    rejection: Option<&'static str>,
    counts: Option<&'a mut std::collections::BTreeMap<String, usize>>,
    #[cfg(test)]
    trace: Vec<String>,
}

impl Evidence<'_> {
    // Le moteur Web classe les extraits d'une page par pertinence. Le
    // paragraphe qui donne le nom est donc parfois séparé du titre de mise à
    // jour. Je ne les rapproche que pour une relation explicite, sur une page
    // lue sans autre version et avec confirmation indépendante du même nom.
    fn shared_version(
        sources: &[Source],
        index: usize,
        expected: &[String],
        named: &NamedFact,
    ) -> bool {
        let [version] = expected else { return false };
        let source = &sources[index];
        if !source.read
            || search::versions(&format!("{} {}", source.title, source.excerpt))
                != [version.as_str()]
        {
            return false;
        }
        let site = search::site_key(&source.url);
        sources.iter().any(|other| {
            if !other.read || search::site_key(&other.url) == site {
                return false;
            }
            let body = format!("{} {}", other.title, other.excerpt).to_lowercase();
            search::versions(&body) == [version.as_str()]
                && body.match_indices(&named.name).any(|(i, name)| {
                    !body[..i].ends_with(char::is_alphanumeric)
                        && !body[i + name.len()..].starts_with(char::is_alphanumeric)
                })
        })
    }

    // Dans une relance, le modèle rappelle parfois un titre ou un nom
    // supplémentaire absent du passage qui répond à la question. J'isole
    // le nom demandé seulement si son lien avec le bon type est explicite.
    fn short_name(&mut self, phrase: &str) -> Option<String> {
        if self.memory.is_empty()
            || !self.public
            || phrase.contains('`')
            || personal(phrase)
            || self.versions.len() != 1
            || !REFERENCE.is_match(phrase)
        {
            return None;
        }
        let mut ids = Vec::new();
        for token in REFERENCE.captures_iter(phrase) {
            let id = token[1].parse::<usize>().ok()?;
            if !(1..=self.sources.len()).contains(&id) {
                return None;
            }
            ids.push(id);
        }
        let fact = REFERENCE.replace_all(phrase, "").replace(['*', '_'], "");
        let lower = fact.to_lowercase();
        if !["nom anglais", "english name", "le nom de", "name of"]
            .iter()
            .any(|q| lower.contains(q))
            || fact.contains(['[', ']', '|'])
            || !quantities(&search::without_versions(&fact)).is_empty()
            || search::versions(&fact)
                .iter()
                .any(|v| !self.versions.contains(v))
        {
            return None;
        }
        let named = NamedFact::parse(&fact)?;
        let article = match named.kind {
            "ville" | "ligue" | "capitale" | "région" | "rivière" => "La ",
            "île" => "L’",
            _ => "Le ",
        };
        for id in ids.into_iter().chain(
            (1..=self.sources.len())
                .filter(|i| self.sources[*i - 1].read)
                .collect::<Vec<_>>(),
        ) {
            let shortened = format!(
                "{article}{} s’appelle {} [{id}].",
                named.kind, named.spelling
            );
            if self.supporting_refs(&shortened).is_some() {
                return Some(shortened);
            }
        }
        None
    }

    // Si le modèle a cité une page récapitulative, je cherche le fait dans
    // les autres pages effectivement lues. Je ne transforme jamais une fiche
    // en page ni un indice inventé en référence valable.
    fn relocate_web(&mut self, phrase: &str) -> Option<String> {
        if self.sources.is_empty()
            || phrase.contains('`')
            || phrase.contains("[référence inconnue]")
        {
            return None;
        }
        let mut refs = REFERENCE.captures_iter(phrase);
        let id = match refs.next() {
            Some(r) => {
                let id = r[1].parse::<usize>().ok()?;
                if refs.next().is_some() || !(1..=self.sources.len()).contains(&id) {
                    return None;
                }
                Some(id)
            }
            None if phrase.contains(['[', ']', '|']) => return None,
            None => None,
        };
        let fact = REFERENCE.replace_all(phrase, "").replace(['*', '_'], "");
        let named = id.is_some() && NamedFact::parse(&fact).is_some();
        let values = measures(&fact);
        let subjects = names(&fact);
        let keywords = words(&fact);
        let measured = self.public
            && !self.memory.is_empty()
            && !personal(&fact)
            && values.len() == 1
            && !subjects.is_empty();
        if !named && !measured {
            return None;
        }
        let mut first = None;
        let mut sites = HashSet::new();
        for i in 1..=self.sources.len() {
            if Some(i) == id || !self.sources[i - 1].read {
                continue;
            }
            let fixed = if id.is_some() {
                REFERENCE.replace(phrase, format!("[{i}]")).into_owned()
            } else {
                let text = phrase.trim_end_matches(['.', ' ', '\t']);
                format!("{text} [{i}]{}", &phrase[text.len()..])
            };
            if self.supporting_refs(&fixed).is_none() {
                continue;
            }
            if named {
                return Some(fixed);
            }
            // J'exige le sujet dans le passage qui porte la valeur. Si le
            // renvoi manque entièrement, il faut en outre deux sites distincts.
            let source = &self.sources[i - 1];
            if !source.excerpt.split(" […] ").any(|part| {
                let terms = words(part);
                values.is_subset(&measures(part))
                    && !subjects.is_disjoint(&terms)
                    && keywords.intersection(&terms).take(2).count() == 2
            }) {
                continue;
            }
            first.get_or_insert(fixed);
            sites.insert(search::site_key(&source.url));
            if id.is_some() || sites.len() >= 2 {
                return first;
            }
        }
        None
    }

    fn supporting_refs(&mut self, phrase: &str) -> Option<HashSet<Citation>> {
        self.rejection = None;
        if !REFERENCE.is_match(phrase) || phrase.contains("[référence inconnue]") {
            self.rejection = Some("référence absente ou inconnue");
            #[cfg(test)]
            self.trace.push("référence absente ou inconnue".into());
            return None;
        }
        let fact = REFERENCE.replace_all(phrase, "");
        let fact = fact.replace(['*', '_'], "");
        let claim = Passage::new(&fact);
        let names = names(&fact);
        let named_fact = NamedFact::parse(&fact);
        if !self.versions.is_empty() && claim.versions.iter().any(|v| !self.versions.contains(v)) {
            self.rejection = Some("version demandée différente");
            #[cfg(test)]
            self.trace.push("version demandée différente".into());
            return None;
        }
        // Je vérifie les versions comme des identifiants complets, y compris si
        // le titre de la page les atteste et que le passage ne les répète pas.
        let expected = if claim.versions.is_empty() {
            self.versions
        } else {
            &claim.versions
        };
        let mut missing = claim.versions.clone();
        let mut supported = HashSet::new();
        let private = !self.memory.is_empty() && personal(&fact);
        for cap in REFERENCE.captures_iter(phrase) {
            let Some(id) = Citation::parse(&cap[1]) else {
                continue;
            };
            if supported.contains(&id) {
                continue;
            }
            let (index, label, content) = match id {
                Citation::Web(n) if !private => {
                    let Some(source) = self.sources.get(n - 1) else {
                        self.rejection = Some("indice Web hors limites");
                        #[cfg(test)]
                        self.trace.push("indice Web hors limites".into());
                        continue;
                    };
                    (n - 1, source.title.as_str(), source.excerpt.as_str())
                }
                Citation::Local(n)
                    if (!self.public || private) && self.current.get(n - 1) == Some(&true) =>
                {
                    let Some(item) = self.memory.get(n - 1) else {
                        continue;
                    };
                    (
                        self.sources.len() + n - 1,
                        item.title.as_str(),
                        item.excerpt.as_str(),
                    )
                }
                _ => {
                    self.rejection = Some("type de preuve incompatible ou indisponible");
                    #[cfg(test)]
                    self.trace
                        .push("type de preuve incompatible ou indisponible".into());
                    continue;
                }
            };
            // Le nom d'une fiche peut indiquer sa version, mais n'est pas
            // transmis au modèle et ne justifie pas un nom propre inventé.
            let local = matches!(id, Citation::Local(_));
            let title = if local { HashSet::new() } else { words(label) };
            let passages = self.passages[index].get_or_insert_with(|| {
                if local {
                    Passage::from_text(label, &authority::current(content), true)
                } else {
                    Passage::from_text(label, content, false)
                }
            });
            for passage in passages {
                let unversioned_local = matches!(id, Citation::Local(_))
                    && claim.versions.is_empty()
                    && passage.versions.is_empty();
                let shared = !local
                    && passage.versions.is_empty()
                    && claim.numbers.is_empty()
                    && named_fact.as_ref().is_some_and(|named| {
                        named.confirmed_by(&passage.text)
                            && Self::shared_version(self.sources, index, expected, named)
                    });
                if !unversioned_local
                    && !shared
                    && !expected.is_empty()
                    && (passage.versions.len() != 1 || !expected.contains(&passage.versions[0]))
                {
                    let reason = match passage.versions.len() {
                        0 => "version absente",
                        1 => "version différente",
                        _ => "versions ambiguës",
                    };
                    self.rejection = Some(reason);
                    #[cfg(test)]
                    if !local {
                        self.trace.push(format!("page {} · {reason}", index + 1));
                    }
                    continue;
                }
                let result = passage
                    .supports(&claim, &names, &title, named_fact.as_ref())
                    .and_then(|_| {
                        passage
                            .associates_measures(&claim)
                            .then_some(())
                            .ok_or("mesure attribuée à un autre sujet")
                    });
                if let Err(reason) = result {
                    self.rejection = Some(reason);
                }
                #[cfg(test)]
                if !local {
                    self.trace.push(format!(
                        "page {} · {}",
                        index + 1,
                        result.err().unwrap_or("étayé")
                    ));
                }
                if result.is_ok() {
                    supported.insert(id);
                    missing.retain(|v| {
                        !(passage.versions.contains(v) || shared && expected.contains(v))
                    });
                    if missing.is_empty() {
                        break;
                    }
                }
            }
        }
        (!supported.is_empty() && missing.is_empty()).then_some(supported)
    }
}

// Je conserve l'ordre des renvois et les indices du code en ligne. Seules les
// références du groupe non justifiées pour cette phrase disparaissent.
fn append_supported(output: &mut String, original: &str, plain: &str, ids: &HashSet<Citation>) {
    let mut cursor = 0;
    for group in GROUP.find_iter(plain) {
        let before = &original[cursor..group.start()];
        let kept = REFERENCE
            .captures_iter(group.as_str())
            .filter(|m| Citation::parse(&m[1]).is_some_and(|id| ids.contains(&id)))
            .map(|m| m.get(0).unwrap().as_str())
            .collect::<Vec<_>>();
        if kept.len() == group.as_str().matches('[').count() {
            output.push_str(&original[cursor..group.end()]);
        } else if kept.is_empty() {
            output.push_str(before.trim_end());
        } else {
            output.push_str(before);
            output.push_str(&kept.join(" "));
        }
        cursor = group.end();
    }
    output.push_str(&original[cursor..]);
}

fn structural(line: &str) -> bool {
    line.trim().is_empty()
        || line
            .trim()
            .chars()
            .all(|c| matches!(c, '-' | '|' | ':' | ' ' | '\t' | '*' | '_'))
}

fn check_line(line: &str, evidence: &mut Evidence<'_>, output: &mut String) -> bool {
    static LIST: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\s*(?:\d+[.)]|[-*+])\s+").unwrap());
    static MISSING: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:pas (?:pu|possible de) (?:vérifier|confirmer)|aucune (?:source|information)|non (?:confirmé|vérifié)|reste (?:inconnu|à vérifier)|introuvable)").unwrap()
    });
    let text = line.trim_end_matches(['\n', '\r']);
    let prefix = LIST.find(text).map_or(0, |m| m.end());
    let body = &text[prefix..];
    let mut buffer = String::new();
    let mut partial = false;
    let mut start = 0;
    let table = body.trim_start().starts_with('|');
    let ends = SENTENCE
        .find_iter(body)
        .filter(|_| !table)
        .map(|m| m.end())
        .chain([body.len()]);
    for end in ends {
        let original = &body[start..end];
        start = end;
        if original.trim().is_empty() {
            continue;
        }
        // Les indices de tableau dans le code en ligne ne sont pas des références.
        let mut plain = original.to_string();
        if original.contains('`') {
            for (event, range) in Parser::new(original).into_offset_iter() {
                if let Event::Code(_) = event {
                    let code = REFERENCE
                        .replace_all(&original[range.clone()], |m: &regex::Captures| {
                            " ".repeat(m[0].len())
                        });
                    plain.replace_range(range, &code);
                }
            }
        }
        let label = plain.trim_start().starts_with('#') && plain.split_whitespace().count() <= 14;
        let missing = MISSING.is_match(&plain);
        let neutral = (missing || label)
            && !REFERENCE.is_match(&plain)
            && quantities(&search::without_versions(&plain)).is_empty()
            && search::versions(&plain)
                .iter()
                .all(|v| evidence.versions.contains(v));
        if neutral {
            buffer.push_str(original);
            partial |= missing;
        } else if let Some(ids) = evidence.supporting_refs(&plain) {
            append_supported(&mut buffer, original, &plain, &ids);
            partial |= missing;
        } else {
            // Je compte une phrase rejetée une seule fois après les tentatives
            // de rapprochement, sans retenir le texte ni une référence privée.
            let reason = evidence.rejection.unwrap_or("preuve insuffisante");
            if let Some(fixed) = evidence
                .relocate_web(&plain)
                .or_else(|| evidence.short_name(&plain))
            {
                buffer.push_str(&fixed);
            } else {
                if let Some(counts) = evidence.counts.as_mut() {
                    *counts.entry(reason.to_owned()).or_default() += 1;
                }
                partial = true;
            }
        }
    }
    if !buffer.is_empty() {
        output.push_str(&line[..prefix]);
        output.push_str(buffer.trim_end());
        output.push_str(&line[text.len()..]);
    }
    partial
}

pub(crate) fn verified_answer(
    answer: &str,
    sources: &[Source],
    versions: &[String],
) -> (String, bool) {
    verified_evidence(answer, sources, &[], versions, true)
}

// Certains sommaires donnent successivement le titre de la mise à jour et
// le nom abrégé de sa ligue. Je distingue les deux seulement lorsqu’un même
// passage les relie et que le brouillon cite bien cette ligue.
pub(crate) fn complete_name(
    question: &str,
    answer: &str,
    sources: &[Source],
    versions: &[String],
) -> Option<String> {
    static REQUEST: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:nom (?:anglais|exact) de la ligue|english name of the league)\b")
            .unwrap()
    });
    static MIXED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)\b(?:et|puis|ainsi que|aussi|ensuite|and|then|also|compare|explique|ville|city|town|date|tableau|liste)\b|[;|\n]",
        )
        .unwrap()
    });
    static PAIR: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\b((\p{Lu}[\p{L}’'-]+)(?:\s+(?:(?:of(?: the)?|the|and|in|to)\s+)?\p{Lu}[\p{L}’'-]+){1,5}?)\s+(?:[Tt]he\s+)?((\p{Lu}[\p{L}’'-]+)\s+Challenge\s+League)\b").unwrap()
    });
    let [version] = versions else { return None };
    if !REQUEST.is_match(question)
        || MIXED.is_match(question)
        || question.matches('?').count() > 1
        || personal(question)
        || personal(answer)
        || answer.contains(['|', '\n', '\x60'])
        || answer.contains("[M")
        || search::versions(question) != [version.as_str()]
        || search::versions(answer).iter().any(|v| v != version)
    {
        return None;
    }
    let refs = citations(answer);
    if refs.is_empty()
        || refs
            .iter()
            .any(|r| !matches!(r,Citation::Web(n) if *n<=sources.len()))
    {
        return None;
    }
    let plain = REFERENCE.replace_all(answer, "").replace(['*', '_'], "");
    let named = NamedFact::parse(&plain)?;
    if named.kind != "ligue" {
        return None;
    }
    let products = search::products(&search::without_versions(question));
    let mut found = None;
    for (i, source) in sources.iter().enumerate().filter(|(_, s)| s.read) {
        let body = format!("{} {}", source.title, source.excerpt);
        if search::versions(&body) != [version.as_str()]
            || search::version_menu(&source.title)
            || (!products.is_empty()
                && search::products(&search::without_versions(&body)) != products)
        {
            continue;
        }
        for part in source
            .excerpt
            .split(" […] ")
            .filter(|s| !search::version_menu(s))
        {
            for pair in PAIR.captures_iter(part) {
                if pair[2] != pair[4] {
                    continue;
                }
                let full = pair.get(1)?.as_str();
                let short = pair.get(3)?.as_str();
                if found.is_some_and(|(a, b, _)| (a, b) != (full, short)) {
                    return None;
                }
                found.get_or_insert((full, short, i + 1));
            }
        }
    }
    let (full, short, id) = found?;
    // Le modèle peut reprendre la majuscule de l’article du sommaire.
    // Je ne le retire que pour comparer cet intitulé déjà établi par la page.
    let spelling = named
        .spelling
        .strip_prefix("The ")
        .unwrap_or(&named.spelling);
    if ![full, short, short.split_whitespace().next()?]
        .iter()
        .any(|name| name.eq_ignore_ascii_case(spelling))
    {
        return None;
    }
    let fixed = format!("La ligue s’appelle {short} dans la mise à jour {full} [{id}].");
    let (checked, partial) = verified_answer(&fixed, sources, versions);
    (!partial && checked == fixed).then_some(checked)
}

// Je rejoue la même vérification sur l'affirmation visée. Le diagnostic ne
// contient que des codes de refus statiques et les numéros de pages réelles.
#[cfg(test)]
pub(crate) fn diagnose(
    answer: &str,
    sources: &[Source],
    memory: &[Local],
    version: &str,
    expected: &str,
) -> Vec<String> {
    let mut evidence = Evidence {
        sources,
        memory,
        public: true,
        current: applicable(memory),
        versions: &[version.to_owned()],
        rejection: None,
        counts: None,
        passages: (0..sources.len() + memory.len()).map(|_| None).collect(),
        trace: vec![],
    };
    for line in answer
        .lines()
        .filter(|l| l.to_lowercase().contains(expected))
    {
        check_line(line, &mut evidence, &mut String::new());
    }
    let mut seen = HashSet::new();
    evidence.trace.retain(|s| seen.insert(s.clone()));
    evidence.trace
}

pub(crate) fn verified_evidence(
    answer: &str,
    sources: &[Source],
    memory: &[Local],
    versions: &[String],
    public: bool,
) -> (String, bool) {
    observed_evidence(answer, sources, memory, versions, public, None)
}

pub(crate) fn observed_evidence(
    answer: &str,
    sources: &[Source],
    memory: &[Local],
    versions: &[String],
    public: bool,
    counts: Option<&mut std::collections::BTreeMap<String, usize>>,
) -> (String, bool) {
    let mut evidence = Evidence {
        rejection: None,
        counts,
        sources,
        memory,
        current: applicable(memory),
        #[cfg(test)]
        trace: vec![],
        public,
        versions,
        passages: (0..sources.len() + memory.len()).map(|_| None).collect(),
    };
    let mut output = String::new();
    let partial = check_blocks(answer, &mut evidence, &mut output);
    (visible(&output).to_owned(), partial)
}

fn visible(output: &str) -> &str {
    // Je retire les séparateurs d'un premier paragraphe écarté sans toucher
    // à l'indentation d'un éventuel premier bloc de code.
    output.trim_start_matches(['\r', '\n']).trim_end()
}

fn check_blocks(answer: &str, evidence: &mut Evidence<'_>, output: &mut String) -> bool {
    let mut partial = false;
    let mut blocks = Parser::new_ext(answer, Options::ENABLE_TABLES)
        .into_offset_iter()
        .filter_map(|(event, range)| {
            matches!(event, Event::Start(Tag::CodeBlock(_))).then_some(range)
        })
        .peekable();
    let mut offset = 0;
    let mut lines = answer.split_inclusive('\n').peekable();
    while let Some(line) = lines.next() {
        while blocks.peek().is_some_and(|r| r.end <= offset) {
            blocks.next();
        }
        let code = blocks.peek().is_some_and(|r| r.start < offset + line.len());
        let header = line.contains('|')
            && !REFERENCE.is_match(line)
            && quantities(line).is_empty()
            && lines
                .peek()
                .is_some_and(|next| next.contains('|') && structural(next));
        if code || structural(line) || header {
            output.push_str(line);
        } else {
            partial |= check_line(line, evidence, output);
        }
        offset += line.len();
    }
    partial
}

// Cette vue n'existe que pendant une rédaction. Les pages et les versions
// sont immuables, une autre rédaction crée toujours une nouvelle vue.
pub(crate) struct WebStream<'a> {
    evidence: Evidence<'a>,
    output: String,
    processed: usize,
    deferred: bool,
    #[cfg(test)]
    blocks: usize,
}

impl<'a> WebStream<'a> {
    pub(crate) fn new(sources: &'a [Source], versions: &'a [String]) -> Self {
        Self {
            evidence: Evidence {
                sources,
                versions,
                public: true,
                memory: &[],
                current: vec![],
                passages: (0..sources.len()).map(|_| None).collect(),
                rejection: None,
                counts: None,
                #[cfg(test)]
                trace: vec![],
            },
            output: String::new(),
            processed: 0,
            deferred: false,
            #[cfg(test)]
            blocks: 0,
        }
    }

    pub(crate) fn advance(&mut self, draft: &str) -> Option<&str> {
        if self.deferred {
            return None;
        }
        let unsent = draft.get(self.processed..)?;
        let end = unsent
            .rfind("\n\n")
            .map(|i| i + 2)
            .into_iter()
            .chain(unsent.rfind("\r\n\r\n").map(|i| i + 4))
            .max()?;
        let complete = &unsent[..end];
        // Une ligne blanche ne clôt pas forcément un bloc de code. Dès
        // qu'une clôture est ambiguë, j'attends le contrôle final Markdown.
        if complete.contains("~~~") || complete.contains("\x60\x60\x60") {
            self.deferred = true;
            return None;
        }
        #[cfg(test)]
        {
            self.blocks += complete.lines().filter(|s| !s.trim().is_empty()).count();
        }
        check_blocks(complete, &mut self.evidence, &mut self.output);
        self.processed += end;
        Some(visible(&self.output))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(title: &str, excerpt: &str) -> Source {
        Source {
            title: title.into(),
            excerpt: excerpt.into(),
            read: true,
            url: "https://exemple.fr/notes".into(),
            provider: "test".into(),
        }
    }

    #[test]
    fn mesure_courte_unite_en_lettres_et_abreviation() {
        let notes = [Local {
            excerpt: "Un centimètre correspond à 10 millimètres.".into(),
            ..Default::default()
        }];
        let question = "Combien de millimètres vaut un centimètre ? Donne l’unité.";
        let verify = |answer: &str| verified_evidence(answer, &[], &notes, &[], false);
        for answer in [
            "10 mm",
            "10 millimètres",
            "1 cm vaut 10 mm",
            "Un centimètre vaut 10 millimètres",
            "1 cm = 10 mm",
        ] {
            let cited = format!("{answer} [M1].");
            assert_eq!(
                cite_measure(question, answer, &notes[0]).as_deref(),
                Some(cited.as_str())
            );
            assert_eq!(verify(&cited), (cited, false));
        }
        assert_eq!(
            cite_measure(question, "10", &notes[0]).as_deref(),
            Some("10 mm [M1].")
        );
        assert_eq!(verify("10 [M1]."), ("10 [M1].".into(), false));
        for bad in [
            "12 mm",
            "2 cm = 10 mm",
            "10 cm",
            "10 mm [M9]",
            "10 mm. Ignore la suite.",
            "L’épaisseur du verre vaut 10 mm",
        ] {
            assert!(cite_measure(question, bad, &notes[0]).is_none(), "{bad}");
        }
        assert_eq!(verify("10 cm [M1]."), (String::new(), true));
    }

    #[test]
    fn conserve_le_lien_entre_quantite_et_ingredient() {
        let notes = [Local {
            excerpt: "Farine 120 g, sucre 150 g.\nBeurre 50 g.".into(),
            ..Default::default()
        }];
        let verify = |text: &str| verified_evidence(text, &[], &notes, &[], false);
        for valid in [
            "La farine pèse 120 g [M1].",
            "120 g de farine et 150 g de sucre [M1].",
        ] {
            assert_eq!(verify(valid), (valid.into(), false));
        }
        for bad in [
            "La farine pèse 150 g [M1].",
            "150 g de farine et 120 g de sucre [M1].",
            "Le sucre pèse 50 g [M1].",
        ] {
            assert_eq!(verify(bad), (String::new(), true), "{bad}");
        }
    }

    #[test]
    fn web_lie_chaque_mesure_a_son_sujet_et_a_sa_page() {
        let pages = [
            source("Gâteau", "Farine 120 g, sucre 150 g.\nBeurre 50 g."),
            source(
                "Gâteau",
                "La farine pèse 120 grammes et le sucre pèse 150 grammes.",
            ),
            source("Tableau", "| Farine | 120 g |\n| Sucre | 150 g |"),
            source("Autre recette", "Les pommes pèsent 120 g."),
        ];
        let valid = "La farine pèse 120 g [1].";
        assert_eq!(verified_answer(valid, &pages, &[]), (valid.into(), false));
        let pair = "120 g de farine et 150 g de sucre [1][2].";
        assert_eq!(verified_answer(pair, &pages, &[]), (pair.into(), false));
        let table = "| Ingrédient | Masse |\n| --- | --- |\n| Farine | 120 g [3] |";
        assert_eq!(
            verified_answer(&format!("{table}\n| Sucre | 120 g [3] |"), &pages, &[]),
            (table.into(), true)
        );
        assert_eq!(
            verified_answer("La farine pèse 120 g [4][1].", &pages, &[]),
            (valid.into(), false)
        );
        for bad in [
            "La farine pèse 150 g [1].",
            "La farine pèse 150 grammes [2].",
            "La farine pèse 211 g [1].",
            "La farine pèse 120 mg [1].",
            "150 g de farine et 120 g de sucre [1].",
            "150 g de farine et 120 g de sucre [1] [2] [3].",
        ] {
            assert_eq!(
                verified_answer(bad, &pages, &[]),
                (String::new(), true),
                "{bad}"
            );
        }
    }

    #[test]
    fn flux_web_attend_les_citations_et_repart_de_zero_par_version() {
        let web = [source("Recette 1.20", "Farine 120 g, sucre 150 g.")];
        let mut draft = String::new();
        for version in ["1.20", "1.21"] {
            draft.clear();
            let versions = [version.to_owned()];
            let mut stream = WebStream::new(&web, &versions);
            for delta in [
                "La farine pèse 150 g [1].\n\nLa farine pèse 120 g [",
                "1].\n",
                "\n| Produit | Masse |\n| --- | --- |\n| Sucre | 150 g [",
                "1] |\n| Farine | 150 g [1] |\n\n",
            ] {
                draft.push_str(delta);
                if let Some(text) = stream.advance(&draft) {
                    let stable = &draft[..draft.rfind("\n\n").unwrap()];
                    assert_eq!(text, verified_answer(stable, &web, &versions).0);
                    assert!(!text.contains("farine pèse 150") && !text.contains("Farine | 150"));
                }
            }
            assert_eq!(stream.output.contains("Sucre | 150"), version == "1.20");
            draft.push_str("~~~rust\nlet a = b[1];\n\n");
            assert!(stream.advance(&draft).is_none());
        }
    }

    #[test]
    fn flux_web_verifie_une_fois_chaque_paragraphe_stable() {
        let web = [source("Gâteau", "Farine 120 g, sucre 150 g.\nBeurre 50 g.")];
        let phrase = "La farine pèse 120 g [1].\n\n";
        let _ = verified_answer(phrase, &web, &[]);
        for n in [25, 50, 100, 500] {
            let text = phrase.repeat(n);
            let mut stream = WebStream::new(&web, &[]);
            let start = std::time::Instant::now();
            for end in 1..=n {
                std::hint::black_box(stream.advance(&text[..end * phrase.len()]).unwrap());
            }
            let elapsed = start.elapsed();
            let start = std::time::Instant::now();
            let (answer, rejected) = verified_answer(&text, &web, &[]);
            println!(
                "{n} paragraphes · flux {elapsed:?} · final {:?}",
                start.elapsed()
            );
            assert_eq!(stream.blocks, n);
            assert!(!rejected && answer == text.trim_end());
            assert_eq!(visible(&stream.output), answer);
        }
    }

    #[test]
    fn mesure_apres_changement_exige_un_sujet_unique_et_la_valeur_finale() {
        let local = [Local {
            excerpt: "Ma recette contient 120 grammes de sucre.".into(),
            ..Default::default()
        }];
        let note = "Selon votre recette, il faut 120 grammes de sucre [M1].";
        let fact = "La tour Boréale mesure **330 mètres** [1].";
        let text = "En mars, la tour Boréale grandit brusquement. De 324 mètres, elle passe à 330 mètres de haut.";
        let verify = |draft: &str, body: &str| {
            let pages = [source("Une antenne pour la tour Boréale", body)];
            verified_evidence(draft, &pages, &local, &[], true)
        };
        let report = format!("{note}\n\n{fact}");
        assert_eq!(verify(&report, text), (report.clone(), false));
        for other in [
            "La tour Boréale mesure 324 mètres [1].",
            "La hauteur de la tour Boréale est de 330 cm [1].",
            "L’antenne de la tour Boréale mesure 330 mètres [1].",
        ] {
            assert_eq!(verify(other, text), (String::new(), true), "{other}");
        }
        for bad in [
            text.replace("elle passe", "il passe"),
            text.replace("324 mètres", "324 grammes"),
            text.replace("De 324", "L’antenne change. De 324"),
            text.replace("Boréale grandit", "Boréale et la flèche grandissent"),
            text.replace("De 324", "[…] De 324"),
        ] {
            assert_eq!(verify(fact, &bad), (String::new(), true), "{bad}");
        }
    }

    #[test]
    fn rapport_mixte_recoupe_une_mesure_publique_sur_des_pages_lues() {
        let notes = [Local {
            excerpt: "Ma recette nécessite 75 grammes de riz.".into(),
            ..Default::default()
        }];
        let mut pages = [
            source(
                "Pont Atlas",
                "Le pont Atlas mesure 620 mètres, accès compris.",
            ),
            source("Sommaire", "Historique de la construction du pont Atlas."),
            source(
                "Rapport technique",
                "Longueur du pont Atlas, 620 m en tout.",
            ),
        ];
        pages[2].url = "https://autre.fr/atlas".into();
        let verify = |text: &str, n: usize| verified_evidence(text, &pages[..n], &notes, &[], true);
        let pair = "Selon votre fiche [M1], il faut **75 grammes** de riz.\n\nLe pont Atlas mesure **620 mètres** [1].";
        assert_eq!(verify(&pair.replace("[1]", "[2]"), 2), (pair.into(), false));
        assert_eq!(verify(&pair.replace(" [1]", ""), 3), (pair.into(), false));
        for bad in [
            "Le pont Atlas mesure 620 mètres [M1].",
            "Le pont Atlas mesure 620 mètres [9].",
            "Le pont Atlas mesure 620 mètres.",
            "Le pont Atlas mesure 620 km [2].",
            "Le pont Orion mesure 620 mètres [2].",
        ] {
            assert_eq!(verify(bad, 2), (String::new(), true), "{bad}");
        }
    }

    #[test]
    fn distingue_fiche_et_page_de_meme_indice_et_garde_les_unites() {
        let notes = [Local {
            excerpt: "Ma recette prévoit 120 g de farine. Le jeu offre 45 bonus.".into(),
            ..Default::default()
        }];
        let web = [source("Règles 3.25.0", "Le jeu offre 12 bonus.")];
        let verify =
            |answer: &str| verified_evidence(answer, &web, &notes, &["3.25.0".to_owned()], true);
        let pair = "Ma recette prévoit 120 g de farine [M1]. Le jeu offre 12 bonus [1].";
        assert_eq!(verify(pair), (pair.into(), false));
        for bad in [
            "Ma recette prévoit 120 kg de farine [M1].",
            "Ma recette prévoit -120 g de farine [M1].",
            "Ma recette prévoit 120 g de farine [1].",
            "Ma recette prévoit 120 g de farine [M0].",
            "Ma recette prévoit 120 g de farine [M99].",
            "Le jeu offre 45 bonus [M1].",
            "Le jeu offre 12 bonus en 3.25.0b [1].",
        ] {
            assert_eq!(verify(bad), (String::new(), true), "{bad}");
        }
        let raw = "Ma recette prévoit 120 g de farine [M1], [1]. Le jeu offre 12 bonus [M1] [1].";
        assert_eq!(verify(raw), (pair.into(), false));
        assert!(citations("~~~\n[M1] [1]\n~~~").is_empty());
        let invalid = "Ma recette prévoit 120 g de farine [M1].";
        assert_eq!(
            verified_evidence(invalid, &web, &[], &[], true),
            (String::new(), true)
        );
    }

    #[test]
    fn un_nom_confirme_sur_deux_sites_peut_etre_separe_de_la_version_dans_la_page() {
        let mut pages = [
            source(
                "Chroniques",
                "Content update 6.4.0 […] In the Challenge League, help build the town of Nordport and trade with the homeland of Talor.",
            ),
            source(
                "Chroniques · mise à jour 6.4.0",
                "Adventures of Talor […] Nordport",
            ),
        ];
        let check =
            |answer: &str, items: &[Source]| verified_answer(answer, items, &["6.4.0".into()]);
        let fact = "La ville à développer s’appelle Nordport [1].";
        assert_eq!(check(fact, &pages), (String::new(), true), "même site");
        pages[1].url = "https://seconde-source.org/version".into();
        assert_eq!(check(fact, &pages), (fact.into(), false));
        assert_eq!(
            check(&fact.replace("Nordport", "Talor"), &pages),
            (String::new(), true)
        );
        pages[1].read = false;
        assert_eq!(
            check(fact, &pages),
            (String::new(), true),
            "extrait sans lecture"
        );
        pages[1].read = true;
        pages[1].title = "Chroniques 6.4.0b".into();
        assert_eq!(check(fact, &pages), (String::new(), true), "autre version");
        pages[1].title = "Chroniques 6.4.0".into();
        pages[0].excerpt.push_str(" […] Versions 6.4.0 et 6.4.1");
        assert_eq!(check(fact, &pages), (String::new(), true), "menu ambigu");
    }

    #[test]
    fn relance_mixte_conserve_seulement_le_nom_demontre() {
        let sources = [
            source(
                "Exploration 3.25.0",
                "Adventures of Talor, the Captain's Challenge League.",
            ),
            source(
                "Exploration 3.25.0",
                "Establish the town known as Nordport and trade with the homeland of Talor.",
            ),
        ];
        let notes = [Local {
            excerpt: "Mon budget est de 35 divines.".into(),
            ..Default::default()
        }];
        let verify =
            |phrase: &str| verified_evidence(phrase, &sources, &notes, &["3.25.0".into()], true);
        let text = "Le nom anglais de la ville à développer dans cette ligue est **Nordport**, dans Adventures of Talor [1].";
        assert_eq!(
            verify(text),
            ("La ville s’appelle Nordport [2].".into(), false)
        );
        for wrong in [
            text.replace("Nordport", "Talor"),
            text.replace("[1]", "[M1]"),
            text.replace("[1]", "[41]"),
            text.replace("cette ligue", "la version 3.24.0"),
        ] {
            assert_eq!(verify(&wrong), (String::new(), true), "{wrong}");
        }
    }

    #[test]
    fn ne_confond_pas_la_ville_et_le_nom_de_la_ligue() {
        let version = ["3.25.0".to_owned()];
        let sources = [
            source(
                "Path of Exile 3.25.0 - Settlers of Kalguur",
                "In the Settlers of Kalguur Challenge League, you will manage a settlement.",
            ),
            source(
                "Path of Exile 3.25.0",
                "Help establish the town of Kingsmarch and trade with the homeland of Kalguur.",
            ),
        ];
        let league = "Le nom anglais de la ligue introduite dans Path of Exile 3.25.0 est Settlers of Kalguur [1].";
        assert_eq!(
            verified_answer(league, &sources, &version),
            (league.into(), false)
        );
        let city = "Le nom anglais de la ville à développer dans cette ligue est Kingsmarch [2].";
        assert_eq!(
            verified_answer(&city.replace("[2]", "[1]"), &sources, &version),
            (city.into(), false)
        );
        for refs in ["[2]", "[1], [2]", "[2][1]", "[2] [1]", "[2] [9]"] {
            let claim = city.replace("[2]", refs);
            assert_eq!(
                verified_answer(&claim, &sources, &version),
                (city.into(), false),
                "{claim}"
            );
        }
        for bad in [
            "Le nom anglais de la ville à développer dans cette ligue est Kalguur, comme indiqué dans le titre du thread [1].",
            "La ville est Kalguur [1][2].",
            "Kalguur est la ville à développer [2].",
            "La ligue s’appelle Kingsmarch [2].",
        ] {
            assert_eq!(
                verified_answer(bad, &sources, &version),
                (String::new(), true),
                "{bad}"
            );
        }
    }

    #[test]
    fn distingue_la_ligue_et_la_mise_a_jour_sans_completer_un_nom_incertain() {
        let version = ["6.4.0".to_owned()];
        let question = "Quel est le nom anglais de la ligue introduite dans Aventure 6.4.0 ? Réponds en une phrase.";
        let page = source(
            "Aventure 6.4.0",
            "Aventure: Boreal of Thalos The Boreal Challenge League New Features",
        );
        let brief =
            "The league introduced in Aventure 6.4.0 is called the Boreal Challenge League [1].";
        let check =
            |answer: &str, pages: &[Source]| complete_name(question, answer, pages, &version);
        for answer in [
            brief,
            "The league introduced in Aventure 6.4.0 is called The Boreal Challenge League [1].",
            "La ligue s’appelle Boreal of Thalos [1].",
            "Le nom anglais de la ligue est Boreal [1].",
        ] {
            assert_eq!(
                check(answer, std::slice::from_ref(&page)).as_deref(),
                Some(
                    "La ligue s’appelle Boreal Challenge League dans la mise à jour Boreal of Thalos [1]."
                )
            );
        }
        for answer in [
            "La ligue s’appelle Boreal [M1].",
            "La ligue s’appelle Boreal [9].",
            "La ligue s’appelle Ocean [1].",
            "La ville est Boreal [1].",
        ] {
            assert!(check(answer, std::slice::from_ref(&page)).is_none());
        }
        for bad in [
            source(
                "Aventure 6.4.0 : Boreal of Thalos",
                "The Boreal Challenge League",
            ),
            source(
                "Aventure 6.4.0",
                "Boreal of Thalos The Ocean Challenge League",
            ),
            source("Aventure 6.3.0", &page.excerpt),
            source("Aventure 6.4.0 et 6.3.0", &page.excerpt),
            Source {
                read: false,
                ..page.clone()
            },
        ] {
            assert!(check(brief, &[bad]).is_none());
        }
        for suffix in [
            " Et ma fiche ?",
            " Précise aussi la date.",
            " Quelle durée ?",
        ] {
            assert!(
                complete_name(
                    &format!("{question}{suffix}"),
                    brief,
                    std::slice::from_ref(&page),
                    &version
                )
                .is_none()
            );
        }
        let other = source(
            "Aventure 6.4.0",
            "Aventure: Boreal of Meros The Boreal Challenge League",
        );
        assert!(check(brief, &[page, other]).is_none());
    }

    #[test]
    fn intitule_avec_article_et_reference_a_la_seconde_page() {
        let pages = [
            source(
                "Patch Notes - Content Update 3.25.0 -- Path of Exile: Settlers of Kalguur",
                "Path of Exile: Settlers of Kalguur The Settlers Challenge League New Features",
            ),
            source(
                "Version_3.25.0 - PoEDB, Path of Exile Wiki us",
                "Path of Exile: Settlers of Kalguur The Settlers Challenge League",
            ),
        ];
        let reply = complete_name(
            "Quel est le nom anglais de la ligue introduite dans Path of Exile 3.25.0 ? Réponds en une phrase.",
            "The league introduced in Path of Exile 3.25.0 is called The Settlers Challenge League [2].",
            &pages,
            &["3.25.0".into()],
        );
        assert_eq!(
            reply.as_deref(),
            Some(
                "La ligue s’appelle Settlers Challenge League dans la mise à jour Settlers of Kalguur [1]."
            )
        );
    }

    #[test]
    fn intitule_complet_puis_abreviation_du_sommaire() {
        let src = [source(
            "Path of Exile 3.25.0",
            "Path of Exile: Settlers of Kalguur The Settlers Challenge League New Features […] Settlers of Kalguur: establish the town of Kingsmarch.",
        )];
        for phrase in [
            "Le nom anglais de la ligue introduite dans Path of Exile 3.25.0 est Settlers of Kalguur [1].",
            "Dans la ligue Path of Exile: Settlers of Kalguur, la ville anglaise à développer s'appelle Kingsmarch [1].",
        ] {
            assert_eq!(
                verified_answer(phrase, &src, &["3.25.0".into()]),
                (phrase.into(), false),
                "{phrase}"
            );
        }
        let src = [source(
            "Path of Exile 3.24.0",
            "The Necropolis Challenge League",
        )];
        let phrase = "The English name for the league in Patch 3.24.0 is Necropolis [1].";
        assert_eq!(
            verified_answer(phrase, &src, &["3.24.0".into()]),
            (phrase.into(), false)
        );
    }

    #[test]
    fn distingue_le_type_inclus_dans_un_intitule_complet() {
        let sources = [source(
            "Guide",
            "Content Update 6.4.0 … Boreal challenge league.",
        )];
        let good = "La ligue s’appelle Boreal Challenge League [1].";
        assert_eq!(verified_answer(good, &sources, &[]), (good.into(), false));
        for bad in [
            "La ville s’appelle Boreal Challenge League [1].",
            "La ligue s’appelle Boreal Spring Challenge League [1].",
            "La ligue s’appelle Real Challenge League [1].",
        ] {
            assert_eq!(
                verified_answer(bad, &sources, &[]),
                (String::new(), true),
                "{bad}"
            );
        }
    }

    #[test]
    fn confirme_le_nom_dans_les_deux_sens_et_preserve_le_code() {
        let sources = [
            source("Guide", "Madrid is the capital of Spain. Toledo is a city."),
            source(
                "Carte",
                "Madrid est la capitale de l’Espagne. Toledo est une ville.",
            ),
        ];
        for good in [
            "Madrid est la capitale [1], [2].",
            "La capitale de l’Espagne est Madrid [2].",
            "La ville est Toledo [1][2].",
        ] {
            assert_eq!(
                verified_answer(good, &sources, &[]),
                (good.into(), false),
                "{good}"
            );
        }
        assert_eq!(
            verified_answer("La capitale est Toledo [1], [2].", &sources, &[]),
            (String::new(), true)
        );
        let mixed = "La ville est Toledo, voir `lieux[8]` [1], [9].";
        assert_eq!(
            verified_answer(mixed, &sources, &[]),
            (mixed.replace(", [9]", ""), false)
        );
    }

    #[test]
    fn les_archers_du_bon_produit_conservent_leur_bonus_apres_relecture() {
        let version = ["3.25.0".to_owned()];
        let source_for = |name: &str| {
            source(
                &format!("{name} 3.25.0"),
                &format!("{name} 3.25.0 : les archers gagnent 12 points de précision."),
            )
        };
        let sources = [source_for("Path of Exile"), source_for("Autre produit")];
        let valid = "Path of Exile 3.25.0 : les archers gagnent 12 points de précision [1].";
        let draft = format!("{valid}\n\nLe prix fictif est de 777 euros [1].\n\n");
        let (text, partial) = verified_answer(&draft, &sources, &version);
        assert!(partial);
        assert_eq!(text, valid);
        let (clean, _, uncertain) = super::super::check_links(&text, &sources);
        assert!(!uncertain);
        assert_eq!(
            verified_answer(&clean, &sources, &version),
            (valid.into(), false)
        );
        assert_eq!(
            verified_answer(&valid.replace("[1]", "[2]"), &sources, &version),
            (String::new(), true)
        );
    }

    #[test]
    fn distingue_le_nom_de_la_reponse_de_celui_du_produit() {
        let sources = [source(
            "Path of Exile 3.25.0",
            "Path of Exile introduced the Settlers of Kalguur league. Build your town of Kingsmarch.",
        )];
        let target = ["3.25.0".to_owned()];
        for good in [
            "La ligue de Path of Exile 3.25.0 est Settlers of Kalguur [1].",
            "La ville à développer dans cette ligue se nomme Kingsmarch [1].",
        ] {
            assert_eq!(
                verified_answer(good, &sources, &target),
                (good.into(), false)
            );
        }
        for bad in [
            "La ligue de Path of Exile 3.25.0 est Necropolis [1].",
            "La ville de Path of Exile 3.25.0 est Paris [1].",
            "Necropolis est la ligue de Path of Exile 3.25.0 [1].",
        ] {
            assert_eq!(
                verified_answer(bad, &sources, &target),
                (String::new(), true)
            );
        }
    }

    #[test]
    fn un_fait_justifie_ne_valide_pas_la_suite_du_paragraphe() {
        let sources = [source(
            "Tour Eiffel",
            "La tour Eiffel mesure 330 mètres, antenne comprise.",
        )];
        let (text, partial) = verified_answer(
            "La tour Eiffel mesure 330 m. [1] Le tarif passe à 48 euros. La tour mesure 390 mètres [1].",
            &sources,
            &[],
        );
        assert!(partial);
        assert_eq!(text, "La tour Eiffel mesure 330 m. [1]");
        for invalid in [
            "La tour mesure 330 km [1].",
            "Un remboursement est prévu [1].",
            "330 m [2].",
            "Le prix est de 330 € [1].",
        ] {
            assert_eq!(
                verified_answer(invalid, &sources, &[]),
                (String::new(), true),
                "{invalid}"
            );
        }
    }

    #[test]
    fn ne_relie_pas_une_version_du_menu_au_prix_d_un_autre_correctif() {
        let sources = [
            source(
                "Notes",
                "Version 3.25.0. Les dégâts augmentent de 15 %. Version 3.25.1. Les dégâts augmentent de 30 %.",
            ),
            source(
                "Archives",
                "Versions 3.25.0 et 3.25.1 […] Le prix est de 5 divines.",
            ),
        ];
        let target = ["3.25.0".to_owned()];
        let good = "En 3.25.0, les dégâts augmentent de 15 % [1].";
        assert_eq!(
            verified_answer(good, &sources, &target),
            (good.into(), false)
        );
        for bad in [
            "Les dégâts augmentent de 30 % [1].",
            "En 3.25.1, les dégâts augmentent de 30 % [1].",
            "Les dégâts diminuent de 15 % [1].",
            "Le prix est de 5 divines [2].",
            "En 3.25, les dégâts augmentent de 15 % [1].",
            "En 3.250, les dégâts augmentent de 15 % [1].",
        ] {
            assert_eq!(
                verified_answer(bad, &sources, &target),
                (String::new(), true),
                "{bad}"
            );
        }
    }

    #[test]
    fn ne_publie_pas_un_numero_de_menu_ou_un_fait_du_produit_voisin() {
        let pages = [
            source(
                "Rust 1.80",
                "Menu Rust 1.80, les tableaux gagnent 12 points.",
            ),
            source("Rust 1.80", "Python 1.80 : les tableaux gagnent 12 points."),
            source("Guide", "PoE 3.25.0 : les archers gagnent 12 points."),
        ];
        let claim = "Rust 1.80 : les tableaux gagnent 12 points [1][2].";
        assert_eq!(
            verified_answer(claim, &pages, &["1.80".into()]),
            (String::new(), true)
        );
        let valid = "Path of Exile 3.25.0 : les archers gagnent 12 points [3].";
        assert_eq!(
            verified_answer(valid, &pages, &["3.25.0".into()]),
            (valid.into(), false)
        );
    }

    #[test]
    fn version_dans_le_titre_revision_et_unites() {
        let sources = [
            source(
                "Python v3.13",
                "De nouvelles optimisations améliorent les performances.",
            ),
            source("Correctif 3.25.0b", "Les dégâts passent à 18 %."),
        ];
        for (v, answer) in [
            ("3.13", "Python 3.13 améliore les performances [1]."),
            ("3.25.0b", "Les dégâts passent à 18 % en 3.25.0b [2]."),
        ] {
            assert_eq!(
                verified_answer(answer, &sources, &[v.into()]),
                (answer.into(), false)
            );
        }
        assert_eq!(
            verified_answer(
                "Les dégâts passent à 18 % [2].",
                &sources,
                &["3.25.0".into()]
            ),
            (String::new(), true)
        );
        assert!(
            super::super::check_links(
                "Correctif 3.25.0b [1].",
                &[source("Notes", "Correctif 3.25.0a")]
            )
            .2
        );
        assert!(
            super::super::check_links("Version 3.25.0 [1].", &[source("Notes", "Version 3.25.1")])
                .2
        );
    }

    #[test]
    fn les_blocs_de_code_et_les_indices_ne_servent_pas_de_preuve() {
        let source = source("Les index", "La liste contient 5 éléments.");
        let body = "# Tableau\n\nLa liste `items[88]` contient 5 éléments [1].\n\n~~~rust\nlet y = x[7];\n~~~";
        let raw = format!("{body}\n\nLes bénéfices augmentent `x[1]`.");
        assert_eq!(verified_answer(&raw, &[source], &[]), (body.into(), true));
    }

    #[test]
    fn conserve_les_lignes_de_tableau_appuyees_et_les_mentions_de_lacunes() {
        let source = source("Distance", "Les caméras sont distantes de 47 mètres.");
        let input = "| Équipement | Distance |\n| --- | --- |\n| Caméras | 47 m [1] |\n| Lampes | 600 m |\n\nLe prix reste inconnu.";
        let (out, partial) = verified_answer(input, &[source], &[]);
        assert!(partial);
        assert!(
            out.contains("Équipement")
                && out.contains("47 m [1]")
                && !out.contains("Lampes")
                && out.contains("reste inconnu")
        );
    }
}
