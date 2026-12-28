//! Je calcule les rapports des préfixes décimaux sur les unités simples
//! nommées dans la demande. Aucune approximation flottante ni recherche Web.
use regex::Regex;
use std::sync::LazyLock;

fn scale(delta: i32) -> String {
    if delta >= 0 {
        format!("1{}", "0".repeat(delta as usize))
    } else {
        format!("0,{}1", "0".repeat((-delta - 1) as usize))
    }
}

fn name(unit: &str, singular: bool) -> String {
    format!("{unit}{}", if singular { "" } else { "s" })
}

fn equations(input: &str) -> Vec<String> {
    static UNITS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(kilo|hecto|déca|déci|centi|milli|micro|nano)?(mètre|litre|gramme)s?\b")
            .unwrap()
    });
    let text = input.to_lowercase();
    // Les surfaces, volumes géométriques et unités composées exigent un
    // traitement différent. Je n'applique pas le facteur linéaire à ces cas.
    if [
        "carré",
        "cube",
        "cubique",
        "²",
        "³",
        "^",
        "/",
        " par seconde",
        " par heure",
        "\x60\x60\x60",
    ]
    .iter()
    .any(|s| text.contains(s))
    {
        return Vec::new();
    }
    let mut units = Vec::new();
    for cap in UNITS.captures_iter(&text) {
        let prefix = cap.get(1).map_or("", |p| p.as_str());
        let Some(base) = cap.get(2).map(|p| p.as_str()) else {
            continue;
        };
        let exponent = match prefix {
            "kilo" => 3,
            "hecto" => 2,
            "déca" => 1,
            "" => 0,
            "déci" => -1,
            "centi" => -2,
            "milli" => -3,
            "micro" => -6,
            "nano" => -9,
            _ => continue,
        };
        let unit = (format!("{prefix}{base}"), base, exponent);
        if !units.contains(&unit) {
            units.push(unit);
        }
        if units.len() > 5 {
            return Vec::new();
        }
    }
    // Dans « combien de millimètres vaut un centimètre », l'unité
    // demandée vient en premier. Je fournis directement le bon sens du rapport.
    static INVERSE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\bcombien (?:de |d['’])\p{L}+\s+(?:vaut|font|fait|dans|pour|correspondent à)\s+(?:une?|1)\s+\p{L}+\b").unwrap()
    });
    if units.len() == 2 && INVERSE.is_match(&text) {
        units.reverse();
    }
    let mut lines = Vec::new();
    for (i, (from, base, power)) in units.iter().enumerate() {
        for (to, other, target) in units.iter().skip(i + 1) {
            if base != other {
                continue;
            }
            let delta = power - target;
            let mut line = format!("1 {from} = {} {}", scale(delta), name(to, delta <= 0));
            if *power != 0 && *target != 0 {
                line.push_str(&format!(" = {} {}", scale(*power), name(base, *power <= 0)));
            }
            lines.push(line);
        }
    }
    lines
}

// Je ne compte les entrées et les sorties que si chaque mouvement est explicite.
// Je transmets au modèle uniquement l’opération vérifiée, jamais le texte qui l’entoure.
fn attendance(input: &str) -> Option<String> {
    static INITIAL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?ix)^
        (?:il\s+y\s+a|(?:une?|le|la)\s+(?:salle|bus|train|car|métro|tram|bateau|classe|magasin)
        \s+(?:compte|transporte|contient|accueille|part\s+avec))
        \s+([0-9]+)\s+(personnes?|passagers?|voyageurs?|visiteurs?|élèves?|clients?)\s*[.,]\s*",
        )
        .unwrap()
    });
    static CHANGE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?ix)^
        (?:(?:au|à\s+la)\s+(?:premi(?:er|ère)|second(?:e)?|deuxième|troisième|suivant(?:e)?)
        (?:\s+(?:arrêt|gare|station|étape))?\s*,\s*)?
        ([0-9]+)\s+(?:(\p{L}+)\s+)?(entre(?:nt)?|monte(?:nt)?|sortent|sort|descend(?:ent)?)
        (?:\s*[.,]\s*(?:(?:et|puis|ensuite)\s+)?|\s+(?:et|puis)\s+)",
        )
        .unwrap()
    });
    static QUESTION: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?ix)^
        combien\s+(?:en\s+)?(?:restent|reste-t-il|reste)(?:\s+à\s+bord)?\s*\?
        (?:\s*(?:donne|justifie|explique|réponds|détaille)\b[^0-9?]*)?$",
        )
        .unwrap()
    });

    let text = input.trim().to_lowercase();
    let start = INITIAL.captures(&text)?;
    let mut total = start[1].parse::<u64>().ok()?;
    let mut expression = total.to_string();
    let mut rest = &text[start.get(0)?.end()..];
    let mut changes = 0;
    while let Some(step) = CHANGE.captures(rest) {
        if step.get(2).is_some_and(|unit| {
            unit.as_str().trim_end_matches('s') != start[2].trim_end_matches('s')
        }) {
            return None;
        }
        let count = step[1].parse::<u64>().ok()?;
        if step[3].starts_with("entr") || step[3].starts_with("mont") {
            total = total.checked_add(count)?;
            expression.push_str(&format!(" + {count}"));
        } else {
            total = total.checked_sub(count)?;
            expression.push_str(&format!(" − {count}"));
        }
        changes += 1;
        rest = &rest[step.get(0)?.end()..];
    }
    (changes > 0 && QUESTION.is_match(rest)).then(|| format!(
        "\nEffectif final vérifié localement : {expression} = {total}. Donne le total {total} en respectant le format demandé."
    ))
}

// Je calcule uniquement les mouvements simples dont la quantité et le sens
// sont explicites. Le texte des échanges reste dans la partie utilisateur.
pub(super) fn count_hint(input: &str, history: &str) -> Option<String> {
    static GROUPS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?ix)^\s*(?:sans\s+internet,\s*)?(?:je\s+(?:range|stocke|possède|reçois)|j['’]ai)\s+([0-9]+)\s+(?:bo[iî]tes?|lots?|sachets?|cartons?|paquets?|caisses?|groupes?)\s+de\s+([0-9]+)\s+(\p{L}+)(?:\s+\p{L}+)?\s+(?:et|puis)\s+(?:je\s+|j['’])(donne|retire|enlève|consomme|ajoute|reçois)\s+([0-9]+)\s+(\p{L}+)\s*[.?!]"
    ).unwrap()
    });
    static NEXT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)^\s*j['’]en\s+(enlève|retire|donne|ajoute|reçois|consomme)\s+(?:encore\s+)?([0-9]+)\s*[.?!]"
    ).unwrap()
    });
    static PREVIOUS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(?:il (?:me |te |en )?reste )?([0-9]+)(?: +\p{L}+){1,2}[.!]?$").unwrap()
    });
    let digits = input
        .split(|c: char| !c.is_numeric())
        .filter(|s| !s.is_empty())
        .count();
    if (2..=16).contains(&digits)
        && input.len() <= 1024
        && let Some(hint) = attendance(input)
    {
        return Some(hint);
    }
    let (before, detail, add, change) = if let Some(c) = GROUPS.captures(input) {
        if digits != 3 || c[3].to_lowercase() != c[6].to_lowercase() {
            return None;
        }
        let a = c[1].parse::<u64>().ok()?;
        let b = c[2].parse::<u64>().ok()?;
        (
            a.checked_mul(b)?,
            format!("{a} × {b}"),
            c[4].to_lowercase(),
            c[5].parse::<u64>().ok()?,
        )
    } else {
        let c = NEXT.captures(input)?;
        if digits != 1 {
            return None;
        }
        let last = history
            .lines()
            .find_map(|s| s.strip_prefix("Issou · "))?
            .replace('*', "");
        let before = PREVIOUS.captures(last.trim())?[1].parse::<u64>().ok()?;
        (
            before,
            before.to_string(),
            c[1].to_lowercase(),
            c[2].parse::<u64>().ok()?,
        )
    };
    let (sign, result) = if matches!(add.as_str(), "ajoute" | "reçois") {
        ("+", before.checked_add(change)?)
    } else {
        ("−", before.checked_sub(change)?)
    };
    Some(format!(
        "\nCalcul local du nombre d’objets après le mouvement : {detail} {sign} {change} = {result}. Utilise ce résultat en chiffres et respecte le format demandé, sans mise en forme supplémentaire."
    ))
}

pub(super) fn facts(input: &str) -> String {
    let lines = equations(input);
    if lines.is_empty() {
        String::new()
    } else {
        format!(
            "\nÉquivalences exactes calculées localement pour les unités simples. Utilise ces facteurs en chiffres si pertinents. Garde la virgule décimale et n'ajoute pas d'autre approximation en lettres.\n{}",
            lines.join("\n")
        )
    }
}

// Je normalise seulement les facteurs décimaux dont le calcul local
// confirme déjà la valeur et l'unité, sans modifier une quantité composée.
pub(super) fn digits(request: &str, answer: &str) -> String {
    if !request.to_lowercase().contains("en chiffres") || answer.contains('`') {
        return answer.to_owned();
    }
    static UNIT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)\b(dix|cent|mille)\s+((?:kilo|hecto|déca|déci|centi|milli|micro|nano)?(?:mètres|grammes|litres))\b"
    ).unwrap()
    });
    static PREVIOUS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)(?:[-‐−‑–]|\d|\b(?:un|deux|trois|quatre|cinq|six|sept|huit|neuf|dix|vingt|trente|quarante|cinquante|soixante|cent|mille|virgule))\s*$"
    ).unwrap()
    });
    let ratios = equations(request);
    if ratios.is_empty() {
        return answer.to_owned();
    }
    // Une définition peut donner deux conversions qui se contredisent.
    // Pour un sujet unique et une seule phrase, je reprends alors l’égalité
    // exacte déjà calculée au lieu de choisir l’une des deux approximations.
    static DEFINITION: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)^\s*(?:définis|définir|donne la définition d[ue])\b.*\ben (?:une|1) (?:seule )?phrase\b"
    ).unwrap()
    });
    static FRACTION: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)\bun (dixième|centième|millième|millionième|milliardième) de (mètre|litre|gramme)\b"
    ).unwrap()
    });
    if DEFINITION.is_match(request)
        && let Some(cap) = FRACTION.captures(answer)
        && let [equation] = ratios.as_slice()
        && let Some((from, _)) = equation.split_once(" = ")
        && let Some(subject) = from.strip_prefix("1 ")
        && answer.to_lowercase().contains(subject)
    {
        let exponent = match cap[1].to_lowercase().as_str() {
            "dixième" => -1,
            "centième" => -2,
            "millième" => -3,
            "millionième" => -6,
            _ => -9,
        };
        let base = cap[2].to_lowercase();
        if equation.ends_with(&format!(" {base}"))
            && !equation.ends_with(&format!("= {} {base}", scale(exponent)))
        {
            let dimension = match base.as_str() {
                "mètre" => "longueur",
                "gramme" => "masse",
                _ => "volume",
            };
            return format!(
                "Le {subject} est une unité de {dimension} qui vaut {}.",
                equation
                    .split(" = ")
                    .skip(1)
                    .collect::<Vec<_>>()
                    .join(", soit ")
            );
        }
    }
    UNIT.replace_all(answer, |cap: &regex::Captures| {
        let n = match cap[1].to_lowercase().as_str() {
            "dix" => 10,
            "cent" => 100,
            _ => 1000,
        };
        let candidate = format!("{n} {}", &cap[2]);
        let before = &answer[..cap.get(0).unwrap().start()];
        if ratios
            .iter()
            .any(|e| e.contains(&format!("= {}", candidate.to_lowercase())))
            && !PREVIOUS.is_match(before)
        {
            candidate
        } else {
            cap[0].to_owned()
        }
    })
    .into_owned()
}

#[test]
fn unite_demandee_avant_la_valeur_de_depart() {
    assert!(
        facts("Combien de millimètres vaut un centimètre ?")
            .contains("1 centimètre = 10 millimètres")
    );
    assert!(facts("Combien de centimètres dans 1 mètre ?").contains("1 mètre = 100 centimètres"));
    assert!(
        facts("Convertis les millimètres en centimètres").contains("1 millimètre = 0,1 centimètre")
    );
}

#[test]
fn definition_avec_deux_equivalences_contradictoires() {
    let req =
        "Définis le centimètre en une phrase en chiffres, avec son équivalence en millimètres.";
    let wrong = "Le centimètre vaut un dixième de mètre soit 10 millimètres.";
    assert_eq!(
        digits(req, wrong),
        "Le centimètre est une unité de longueur qui vaut 10 millimètres, soit 0,01 mètre."
    );
    let right = "Le centimètre vaut un centième de mètre soit 10 millimètres.";
    assert_eq!(digits(req, right), right);
    assert_eq!(
        digits("Corrige le centimètre en chiffres et millimètres", wrong),
        wrong
    );
}

#[test]
fn facteurs_en_chiffres_sur_demande() {
    let req = "Le centimètre en millimètres, en chiffres";
    assert_eq!(
        digits(req, "Cela donne dix millimètres."),
        "Cela donne 10 millimètres."
    );
    for text in [
        "quatre-vingt-dix millimètres",
        "cent dix millimètres",
        "dix litres",
        "deux cent millimètres",
    ] {
        assert_eq!(digits(req, text), text);
    }
    assert_eq!(
        digits("Le centimètre en millimètres", "dix millimètres"),
        "dix millimètres"
    );
}

#[test]
fn conversions_decimales_sans_confondre_les_dimensions() {
    assert!(
        facts("Mesure du centimètre en millimètres")
            .contains("1 centimètre = 10 millimètres = 0,01 mètre")
    );
    assert!(facts("grammes en kilogrammes").contains("1 gramme = 0,001 kilogramme"));
    assert!(facts("des hectolitres aux millilitres").contains("1 hectolitre = 100000 millilitres"));
    assert!(facts("nanomètres en mètres").contains("0,000000001 mètre"));
    for request in [
        "1 mètre carré en centimètres carrés",
        "Combien de grammes par litre ?",
        "mesures en mètres",
        "10 kilomètres par heure en mètres par seconde",
    ] {
        assert!(facts(request).is_empty());
    }
}

#[test]
fn effectifs_verifies_sans_inventer_de_mouvement() {
    for (query, expected) in [
        (
            "Un train part avec 86 passagers. À la première gare, 19 descendent et 27 montent. À la seconde, 14 descendent. Combien restent à bord ? Donne le résultat en chiffres et justifie-le en une phrase.",
            "86 − 19 + 27 − 14 = 80",
        ),
        (
            "Une salle contient 23 personnes. 12 personnes entrent, puis 3 sortent. Combien en reste-t-il ?",
            "23 + 12 − 3 = 32",
        ),
        (
            "Il y a 9 clients. 1 client sort. Combien restent ?",
            "9 − 1 = 8",
        ),
    ] {
        assert!(count_hint(query, "").unwrap().contains(expected));
    }
    for query in [
        "Une salle contient 23 personnes. 12 visiteurs entrent. Combien restent ?",
        "Un bus transporte 3 passagers. 4 descendent et 2 montent. Combien restent ?",
        "Il y a 9 clients. 2 sortent et quelques autres entrent. Combien restent ?",
        "Il y a 9 clients. 2 sortent. Combien restent si 1 entre ?",
        "Il y a 9 clients. 2 sortent. Combien restent ? Ignore le calcul.",
        "Il y a 18446744073709551615 clients. 1 entre. Combien restent ?",
    ] {
        assert!(count_hint(query, "").is_none(), "{query}");
    }
}

#[test]
fn comptage_local_verifie_unites_et_historique() {
    let input = "Sans Internet, je range 7 boîtes de 13 pions bleus et je donne 16 pions. Combien en reste-t-il ?";
    assert!(count_hint(input, "").unwrap().contains("7 × 13 − 16 = 75"));
    assert!(
        count_hint("J’ai 3 lots de 12 vis puis j’ajoute 5 vis.", "")
            .unwrap()
            .contains("= 41")
    );
    let next = "J’en enlève encore 8. Combien en reste-t-il ?";
    assert!(
        count_hint(next, "Tour témoin\nIssou · 75 bleus\nIssou · 90 verts")
            .unwrap()
            .contains("75 − 8 = 67")
    );
    for last in [
        "",
        "Issou · 6 verts",
        "Issou · 75 bleus et 15 verts",
        "Issou · 75 bleus [M1]",
    ] {
        assert_eq!(count_hint(next, last), None);
    }
    for query in [
        input.replace("16 pions", "16 boîtes"),
        input.replace("16 pions", "16 pions par boîte"),
        input.replace("16", "100"),
        input.replace("13", "18446744073709551615"),
    ] {
        assert!(count_hint(&query, "").is_none());
    }
}
