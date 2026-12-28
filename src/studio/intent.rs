//! Les documents et les noms de fichiers ne choisissent jamais les droits du modèle.
//! Les ordres explicites de la personne priment sur la classification du 9B.
use super::*;
use regex::Regex;
use std::sync::LazyLock;

pub(crate) fn read_only(input: &str) -> bool {
    static READ: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?ix)\b(?:
        lecture\s+seule|read[-\s]only|(?:uniquement|seulement)\s+(?:un|le)\s+plan|
        sans\s+(?:(?:aucune?\s+)?(?:modifications?|[ée]critures?|changements?)|
          [ée]crire|(?:ne\s+)?rien\s+(?:modifier|changer|[ée]crire|toucher|supprimer|appliquer)|
          (?:modifier|changer|toucher|supprimer|appliquer)
          (?:\s+(?:(?:le|la|les|aux?|aucun[e]?|des|mes|ces)\s+)?(?:fichiers?|code|sources?|dossier|projet|quoi\s+que\s+ce\s+soit|rien)|\s*$))|
        (?:ne\s+|n['’])(?:pas\s+|rien\s+)(?:modifier|changer|[ée]crire|toucher|supprimer|appliquer)|
        (?:ne\s+|n['’])(?:modifi\w*|chang\w*|[ée]cri\w*|touch\w*|supprim\w*|appliqu\w*)\s+(?:rien|pas|aucun[e]?)|
        aucune?\s+(?:modification|[ée]criture|changement)|
        (?:interdiction\s+de|interdit\s+de)\s+(?:modifier|changer|toucher|supprimer|appliquer)
    )(?:\b|$)").unwrap()
    });
    READ.is_match(&input.replace(['.', ',', '!', '?', ';'], " "))
}

pub(super) fn project_reference(input: &str) -> bool {
    static REFERENCE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?ix)
        (?:^|[\s«\x22'\x60])(?:\.?[\\/]|[@\w.-]+[\\/])[\w@.-]+|
        \b[\w.-]+\.(?:rs|py|js|mjs|cjs|ts|jsx|tsx|md|txt|toml|json|java|kt|cs|cpp|html|css|yml|yaml)\b|
        \b(?:mon|ce|le|du|notre)\s+(?:projet|dépôt|module|fichier|code)\b|
        \b(?:fonction|classe|méthode|symbole)\s+[\x60\x22«]?[\w_]+\s*\(
    ").unwrap()
    });
    REFERENCE.is_match(input)
}

pub(crate) fn development_order(input: &str) -> bool {
    static ORDER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?ix)^\s*
        (?:(?:peux[-\s]tu|pourrais[-\s]tu|pouvez[-\s]vous|pourriez[-\s]vous|tu\s+peux|merci\s+de)\s+(?:me\s+)?)?
        (?:cr[ée][ée]r?|r[ée]parer?|d[ée]velopper?|impl[ée]menter?|modifier?|corriger?|ajouter?|
           am[ée]liorer?|refactoriser?|programmer?|[ée]cris|[ée]crire|fix|create|implement)\b").unwrap()
    });
    ORDER.is_match(input)
}

pub(super) fn actions(input: &str) -> Vec<&'static str> {
    let normalized = input.trim().to_lowercase();
    let words = normalized
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>();
    let first = words.first().copied().unwrap_or("");
    if read_only(input)
        || matches!(
            first,
            "analyse" | "explique" | "audite" | "conseille" | "planifie" | "pourquoi" | "comment"
        ) && !normalized.contains("puis corrige")
    {
        return vec!["read"];
    }
    if development_order(input) {
        return vec!["develop"];
    }
    if project_reference(input)
        && (normalized.contains("explique") || normalized.contains("analyser"))
    {
        return vec!["read"];
    }
    let mut actions = vec!["read", "develop"];
    for (action, terms) in [
        (
            "terminal",
            &[
                "exécute",
                "execute",
                "commande",
                "terminal",
                "lance",
                "compile",
                "teste",
                "run",
                "powershell",
            ][..],
        ),
        (
            "inventory",
            &[
                "matériel",
                "inventaire",
                "composants",
                "gpu",
                "processeur",
                "pilote",
                "pilotes",
                "carte",
            ],
        ),
        ("drivers", &["driver", "drivers", "pilote", "pilotes"]),
        (
            "tools",
            &["installe", "installer", "installation", "winget", "outils"],
        ),
    ] {
        if terms.iter().any(|w| words.contains(w)) {
            actions.push(action);
        }
    }
    actions
}

const AMBIGUOUS: &str = "Périmètre ambigu. Indique un seul chemin relatif au projet, entre guillemets s’il contient des espaces.";

fn relative(path: &str) -> Result<String> {
    let path = path.replace('\\', "/");
    let path = path.strip_prefix("./").unwrap_or(&path);
    policy::relative(path).context(AMBIGUOUS)?;
    Ok(path.to_owned())
}

// Si la personne a borné la modification, l'absence de chemin exploitable
// interdit l'écriture. Je ne redonne jamais le choix au modèle dans ce cas.
fn target(input: &str, src: &Sources) -> Result<Option<String>> {
    static LIMIT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?ix)\b(?:
        seul\s+fichier\s+[àa]\s+(?:modifier|corriger|changer|r[ée]parer)(?:\s+(?:est|sera))?|
        (?:modifier?|corriger?|changer?|r[ée]parer?|[ée]diter?|toucher?)\s+(?:uniquement|seulement|exclusivement|que)|
        (?:limite|restreins)\s+(?:les\s+)?(?:modifications?|changements?|corrections?)\s+[àa]|
        (?:uniquement|seulement|exclusivement)\s+le\s+fichier
    )\b\s*:?\s*(?:le\s+fichier\s+)?").unwrap()
    });
    static PATH: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^[@\w./\\ -]+?\.[a-z][\w]*(?:\.[\w]+)*").unwrap());
    static OTHER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)[\w/\\-]+\.[a-z][\w]*\b").unwrap());
    static SUFFIX: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?ix)\b(?:modifier?|corriger?|changer?|r[ée]parer?|[ée]diter?)\s+(?:le\s+fichier\s+)?(.+?)\s+(?:uniquement|seulement|exclusivement)\b"
    ).unwrap()
    });
    let mut limits = LIMIT.find_iter(input);
    let rest = if let Some(limit) = limits.next() {
        ensure!(limits.next().is_none(), AMBIGUOUS);
        input[limit.end()..].trim_start()
    } else if let Some(single) = SUFFIX.captures(input) {
        single.get(1).context(AMBIGUOUS)?.as_str()
    } else {
        return Ok(None);
    };
    let (path, tail) = if let Some((open, close)) = [
        ("\\\"", "\\\""),
        ("\"", "\""),
        ("'", "'"),
        ("\x60", "\x60"),
        ("«", "»"),
        ("“", "”"),
        ("‘", "’"),
    ]
    .into_iter()
    .find(|(open, _)| rest.starts_with(*open))
    {
        let (path, tail) = rest[open.len()..].split_once(close).context(AMBIGUOUS)?;
        (path.trim(), tail)
    } else {
        let path = PATH.find(rest).context(AMBIGUOUS)?.as_str();
        (path, &rest[path.len()..])
    };
    ensure!(
        tail.is_empty() || tail.starts_with(|c: char| c.is_whitespace() || ".,!?;:)".contains(c)),
        AMBIGUOUS
    );
    ensure!(!OTHER.is_match(tail), AMBIGUOUS);
    let exact = path.starts_with("./") || path.starts_with(".\\");
    let path = relative(path)?;
    let lower = path.to_lowercase();
    let mut matches = src.keys().filter(|name| {
        let name = name.to_lowercase();
        name == lower
            || !exact && !lower.contains('/') && name.rsplit('/').next() == Some(lower.as_str())
    });
    let target = matches
        .next()
        .context("Fichier à modifier introuvable. Vérifie le chemin relatif au projet.")?;
    ensure!(matches.next().is_none(), AMBIGUOUS);
    Ok(Some(target.clone()))
}

pub(super) fn files(input: &str, src: &Sources, plan: &Value) -> Result<Vec<String>> {
    ensure!(
        actions(input).contains(&"develop"),
        "Lecture seule. Aucun patch autorisé."
    );
    if let Some(target) = target(input, src)? {
        return Ok(vec![target]);
    }
    let mut seen = BTreeSet::new();
    let mut paths = Vec::new();
    for path in file_list(plan) {
        let path = relative(&path)?;
        if seen.insert(path.to_lowercase()) {
            paths.push(path);
        }
    }
    Ok(paths)
}

pub(super) fn check_batch(input: &str, src: &Sources, updates: &[Change]) -> Result<()> {
    let paths = updates.iter().map(|u| u.path.as_str()).collect::<Vec<_>>();
    ensure!(
        files(input, src, &json!(paths))? == paths,
        "Patch refusé. Un fichier sort du périmètre demandé."
    );
    Ok(())
}

pub(super) fn repair_files(input: &str, src: &Sources, proposal: &Value) -> Result<Vec<String>> {
    let paths = files(input, src, proposal)?;
    if let Some(target) = target(input, src)? {
        ensure!(
            file_list(proposal).iter().any(|name| relative(name)
                .is_ok_and(|path| path.to_lowercase() == target.to_lowercase())),
            "La réparation proposée sort du périmètre demandé. Aucune nouvelle écriture."
        );
    }
    Ok(paths)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn intention_et_perimetre_restant_identiques_apres_reprise() {
        let src = Sources::from([("src/calcul.rs".into(), String::new())]);
        let input = "Répare mon convertisseur. Le seul fichier à modifier est src/calcul.rs. Ne modifie ni les tests ni l'interface existante.";
        assert_eq!(actions(input), vec!["develop"]);
        assert_eq!(
            files(input, &src, &json!(["src/main.rs", "Cargo.toml"])).unwrap(),
            vec!["src/calcul.rs"]
        );
        assert_eq!(
            actions("Crée un outil de suivi des pilotes."),
            vec!["develop"]
        );
        assert_eq!(
            actions("Explique le bug sans modifier les sources."),
            vec!["read"]
        );
        assert!(!actions("Je voudrais un résumé.").contains(&"terminal"));
        assert!(actions("Exécute cargo check").contains(&"terminal"));
        assert_eq!(
            files(
                "Modifie le module",
                &src,
                &json!(["./a.rs", "A.rs", "b.rs"])
            )
            .unwrap(),
            vec!["a.rs", "b.rs"]
        );
    }

    #[test]
    fn interdiction_prioritaire_et_chemin_obligatoire_meme_en_reparation() -> Result<()> {
        let src = Sources::from([
            ("src/calcul.rs".into(), "x".into()),
            ("lib/calcul.rs".into(), "x".into()),
            ("src/mon calcul.rs".into(), "x".into()),
        ]);
        let proposal = json!(["lib/calcul.rs", "ailleurs.rs"]);
        for request in [
            "Crée un plan de correction sans rien modifier",
            "Crée un plan de correction sans modifier les fichiers",
            "Modifie main.py en lecture seule",
            "Répare, ne modifie rien",
            "Ajoute une ligne, n’écris rien",
        ] {
            assert_eq!(actions(request), ["read"], "{request}");
            assert!(files(request, &src, &proposal).is_err());
        }
        for request in [
            "Corrige uniquement src/calcul.rs",
            r"Corrige uniquement src\calcul.rs",
            r#"Corrige uniquement "src/calcul.rs""#,
            r#"Modifie uniquement \"src/calcul.rs\""#,
            "Ne modifie que « src/calcul.rs ».",
            "Modifie seulement ./SRC/CALCUL.rs",
            "Corrige src/calcul.rs uniquement",
        ] {
            assert_eq!(
                files(request, &src, &proposal)?,
                ["src/calcul.rs"],
                "{request}"
            );
        }
        assert_eq!(
            files(r"Corrige uniquement src\mon calcul.rs", &src, &proposal)?,
            ["src/mon calcul.rs"]
        );
        assert!(repair_files("Corrige uniquement src/calcul.rs", &src, &proposal).is_err());
        assert_eq!(
            files(r#"Modifie uniquement "src\mon calcul.rs""#, &src, &proposal)?,
            ["src/mon calcul.rs"]
        );
        for path in [
            "calcul.rs",
            "../calcul.rs",
            "inconnu.rs",
            r"C:\src\calcul.rs",
            "src/calcul.rs et lib/calcul.rs",
            "\"src/calcul.rs",
            "ce fichier",
        ] {
            assert!(
                files(&format!("Corrige uniquement {path}"), &src, &proposal).is_err(),
                "{path}"
            );
        }
        Ok(())
    }
}
