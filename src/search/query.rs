//! Je prépare des termes publics à partir de la demande, indépendamment des
//! documents et des messages dont le modèle a pu disposer pour sa réponse.
use super::versions::version_word;
use super::{versions, web_allowed};
use anyhow::{Result, ensure};
use regex::Regex;
use std::{collections::HashSet, sync::LazyLock};

pub(crate) fn attachment_only(input: &str, attached: bool) -> bool {
    static ATTACHED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?ix)\b(?:
            (?:fichiers?|documents?|pièces?|textes?|rapports?|tableaux?|pdf|txt)\s+(?:ci[- ]?)?joint(?:e?s?) |
            (?:ce|cet|cette|ces|mon|ma|mes|le|la|les)\s+(?:fichiers?|documents?|pièces?|textes?|rapports?|tableaux?|pdf|txt) |
            (?:résumer?|synthétise[r]?|résumé|synthèse|reformule[r]?|traduis|traduire)
        )\b").unwrap()
    });
    attached && ATTACHED.is_match(input) && !external_request(input)
}

pub(crate) fn external_request(input: &str) -> bool {
    static EXTERNAL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?ix)\b(?:
            (?:sur|du|via|utilise|consulte|recherche)\s+(?:le\s+)?(?:web|internet|google|net) |
            (?:sources?|références?|données|documentations?|vérifications?|recoupements?)\s+(?:externes?|officiell?e?s?|publiques?|indépendant(?:e?s?)) |
            en\s+ligne | (?:vérifie|compare|recoupe|confronte|cherche|recherche).{0,80}\b(?:internet|web|officiell?e?s?|publiques?|externes?)
        )\b").unwrap()
    });
    EXTERNAL.is_match(input) && web_allowed(true, input)
}

pub fn needs_assessment(input: &str, dev: bool) -> bool {
    static EXPLICIT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?ix)\b(?:
            (?:sur|du|recherche|via|utilise|consulte)\s+(?:le\s+)?(?:web|internet|google|net)|
            en\s+ligne|(?:consulte|vérifie|cherche|recherche)\s+(?:la\s+)?(?:documentation|docs?|publications?)|(?:sources?|vérifications?|recoupements?)\s+(?:à\s+l['’]appui|officielles?|fiables?|publiques?|externes?)|
            (?:avec|cite|donne|vérifie|fournis)\s+(?:(?:les|des|tes|la|une?)\s+)?sources?|
            (?:re)?cherche(?:r|z)?\s+(?:les?|la|des?|comment|sur|une?|si)\b|
            (?:vérifie|compare|confronte|recoupe)\s+(?:aussi\s+)?(?:les\s+faits|l['’]exactitude|si|avec\s+les\s+sources)|
            (?:et|puis|ensuite)\s+(?:vérifie|recoupe|recherche|documente)\s+(?:les\s+derniers|la\s+dernière|les\s+nouveautés|les\s+changements|les\s+correctifs)|
            (?:rapport|guide|dossier|synthèse|résumé|exposé|étude|comparatif|analyse|fiche)\s+(?:sur|concernant)\s+
        )\b").unwrap()
    });
    static LOCAL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?ix)\b(?:
           (?:notre|nos|cet|cette|ce)\s+(?:échanges?|conversations?|fil|discussion)|
           (?:ma|mon|ton|ta|la|le|nos|mes|tes)\s+(?:derni[èe]re?|premi[èe]re?|précédente?s?)\s+(?:messages?|réponses?|questions?|demandes?)|
           (?:tu|je)\s+(?:as|ai|viens\s+de)\s+(?:dit|écrit|demandé|répondu|dire|demander)|
           (?:combien\s+(?:m['’]en\s+|en\s+)?reste|il\s+(?:me\s+)?reste\s+combien)|
           (?:ce|cet|cette|ces|mon|ma|mes|notre|nos)\s+(?:texte|fichier|document|dossier|code|projet|pièce\s+jointe|message|rapport|extrait|tableau|paragraphe)s?|
           (?:ci[- ]dessous|ci[- ]joint|en\s+pièce\s+jointe)
        )\b|^\s*(?:(?:peux-tu|pourrais-tu|merci\s+de)\s+)?(?:
           (?:bonjour|bonsoir|salut|coucou|hello|merci|ça\s+va|présente[\s-]toi|qui\s+es[\s-]tu)(?:\s+issou(?:\.ai)?)?[\s!?.…]*$ |
           (?:traduis|traduire|traduis-moi|translate|reformule[r]?|réécris|réécrire|corrige\s+(?:les\s+fautes|ce\s+texte)|convertis\s+ce\s+texte)\b |
           (?:résumer?|synthétise)\s*(?:[:«]|le\s+texte|la\s+phrase|les\s+fichiers|le\s+document|ça\b|ceci\b|cela\b|
              (?:en\s+(?:\d+|\p{L}+)\s+(?:lignes?|mots?|phrases?|points?))?[\s.!?]*$) |
           (?:combien\s+(?:font|fait|vaut)|calcule[rz]?|donne\s+le\s+résultat\s+de|quel\s+est\s+le\s+résultat\s+de)?[\s:]*
           [-−\d\s,.()]+[-−×÷*/+=%x^][-−\d\s,.()×÷*/+=%x^?]*[.!]?(?:\s*réponds?\b.*)?$
        )").unwrap()
    });
    static ACTION: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?ix)^\s*(?:(?:peux-tu|pourrais-tu|merci\s+de)\s+)?
            (?:cr[ée][ée]r?|écris|écrire|développe[r]?|programme[r]?|fais|génère|générer|construis|
               modifie[r]?|répare[r]?|corrige[r]?|ajoute[r]?|implémente[r]?|supprime[r]?|installe[r]?|
               ouvre|lance[r]?|compile[r]?|teste[r]?|exécute[r]?|dessine[r]?|anime[r]?|fabrique[r]?|
               raconte[r]?|invente[r]?|imagine[r]?|refactorise[r]?|exporte[r]?|renomme[r]?)\b").unwrap()
    });
    static FACT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?ix)\b(?:actualit[ée]s?|météo|nouveautés?|(?:derni[èe]re|nouvelle)\s+version|
            versions?\s+(?:stable|actuelle)s?|quels?|quelles?|comment|pourquoi|quand|combien|où|qui|
            informations?|infos?|différences?|définition|fonctionnement|expliquer?|comparer?|documentation|docs?|publications?|documente|décris|détaille|liste|présente|what|how|why|when|who)\b").unwrap()
    });
    let input = input.trim();
    if input.is_empty() || !web_allowed(true, input) {
        return false;
    }
    if EXPLICIT.is_match(input) || external_request(input) {
        return true;
    }
    if LOCAL.is_match(input) {
        return false;
    }
    if ACTION.is_match(input) {
        return FACT.is_match(input) && (input.contains('?') || input.contains(" puis "));
    }
    // Dans Dev, une commande isolée ou la suite d'une opération n'est pas
    // une question. Les formulations informatives restent communes aux modes.
    !dev || input.contains('?') || FACT.is_match(input) || !public_versions(input).is_empty()
}

// Le vocabulaire commun permet des variantes françaises et anglaises. Un
// nom hors liste ne peut provenir que de la demande publique qui est traitée.
static PUBLIC: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    include_str!("../../resources/public.txt").split_whitespace().chain(
        "path of exile poe poe2 patch patches patchnotes notes correctif correctifs changements
        modifications équilibrage compétences gemmes builds build ligue league gems skills changes
        release releases update updates official documentation docs overview guide wiki comparison
        examples features version news differences changelog history source sources support reference
        manual analysis anglais faits références nom noms name names english city town settlement
        development introduced
        nouveautés caractéristiques officielles officiels actualité date chiffres méthodologie détails
        réglementation statistiques comparaison indépendantes indépendant tests avis effets impact
        height tower antenna software install tutorial dependencies tkinter sqlite3"
        .split_whitespace()
    ).collect()
});
static PRIVATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?ix)([\\/@_{}=]|[a-z]:|https?:|(?:\d[\s\-]*){6,}|
        \b(?:cl[ée]s?|tokens?|jetons?|secrets?|passwords?|mot\s+de\s+passe|api[\s-]*key|sk-[a-z0-9-]+|
             priv[ée]e?s?|internes?|projets?|clients?|adresses?|e-?mails?|courriels?|identifiants?|
             personnel(?:le)?s?|num[ée]ros?|matricules?|confidentiel(?:le)?s?|entreprise|
             mon|ma|mes|nos|notre|prénom|chez\s+moi|chez\s+nous|fichiers?|code\s+source|
             dossiers?|bureau|scène|sélection|conversation|pièces?\s+jointes?)\b)").unwrap()
});
// « Le nom anglais de la ville » est une question publique. Je reconnais
// séparément les présentations personnelles et les champs d'identité.
static IDENTITY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?ix)\b(?:
        (?:mon|ton|son|notre|votre|leur)\s+nom\b |
        nom\s+(?:de\s+famille|complet|du\s+client)\b |
        nom\s*[:=] | je\s+m['’]appelle\b | my\s+name\s+is\b
    )[^\r\n,;!?]*",
    )
    .unwrap()
});

fn sanitized(text: &str) -> String {
    // Je retire les valeurs avant toute extraction, y compris les nombres
    // qui ressemblent à une version dans un chemin ou un mot de passe.
    static REDACT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?ix)
            \b(?:mot\s+de\s+passe|password|jeton|token|secret|api[\s_-]*key|clé(?:\s+api)?|
                 identifiant|matricule|prénom|client|adresse|e-?mail|courriel|numéro|confidentiel)
                \b\s*(?:(?:est|vaut|du\s+client)\s*)?[:=]?\s*[^\r\n,;!?]*
            | [a-z]:[\\/][^\r\n,;!?]*
            | \x60[^\x60]*\x60
            | \S*[\\/@_{}=]\S*
            | \b(?:en\s+)?(?:(?:moins|plus)\s+de\s+)?[0-9]+\s+(?:lignes?|mots?|phrases?|caractères?)\b
            | (?:[0-9][\s.-]*){8,}
        ").unwrap()
    });
    REDACT
        .replace_all(&IDENTITY.replace_all(text, " "), " ")
        .into_owned()
}

fn private_context(raw: &str) -> bool {
    // « pour mon personnage » ne rend pas privé un titre de jeu public.
    // Les secrets et les chemins, eux, imposent un vocabulaire contrôlé.
    static COMMON: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:mon\s+(?:personnage|build|jeu)|ma\s+partie)\b").unwrap()
    });
    raw.contains('\u{60}')
        || IDENTITY.is_match(raw)
        || PRIVATE.is_match(&COMMON.replace_all(raw, " "))
}

pub fn public_versions(input: &str) -> Vec<String> {
    versions(&sanitized(input))
}
fn known(word: &str) -> bool {
    PUBLIC.contains(word)
        || (word.len() == 4
            && word
                .parse::<u32>()
                .is_ok_and(|n| (1900..=2100).contains(&n)))
}

fn valid_word(word: &str) -> bool {
    if word.len() > 32 || word.contains("--") {
        return false;
    }
    if version_word(word) {
        return true;
    }
    !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_alphabetic() || c.is_ascii_digit() || "+-'’".contains(c))
        && (!word.chars().any(|c| c.is_ascii_digit())
            || known(&word.to_lowercase())
            || word.len() <= 5 && word.bytes().all(|b| b.is_ascii_digit()))
}

pub fn validate_query(q: &str) -> Result<String> {
    let s = q.split_whitespace().collect::<Vec<_>>().join(" ");
    ensure!(
        (2..=150).contains(&s.len()) && s.split_whitespace().count() <= 16,
        "Indiquez quelques mots publics, entre 2 et 150 caractères."
    );
    ensure!(
        !PRIVATE.is_match(&s)
            && !IDENTITY.is_match(&s)
            && s.split_whitespace().all(valid_word)
            && s.chars().any(char::is_alphabetic),
        "La recherche contient un identifiant ou des données sensibles. Utilisez des termes génériques."
    );
    Ok(s)
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split_whitespace().filter_map(|s| {
        let w = s.trim_matches(|c: char| ".,;:!?«»“”\"()[]".contains(c));
        let w = match w.split_once(['\'', '’']) {
            Some(("l" | "L" | "d" | "D" | "qu" | "Qu", end)) => end,
            _ => w,
        };
        (valid_word(w) && !PRIVATE.is_match(w)).then_some(w)
    })
}

fn filler(word: &str) -> bool {
    static SKIP: LazyLock<HashSet<&str>> = LazyLock::new(|| {
        "a à ai au aux ce cet ces cette chez comme comment dans de des du en et est le la les leur
        n ne par pour que quel quelle quels quelles sur un une ou où se ça qui quoi avec je suis
        donne donne-moi montre trouve dis dis-moi explique explique-moi peux-tu peux pourrais-tu tu
        moi compare comparer recherche recherches rechercher cherche chercher vérifie précise consulte
        résume résumer cite sources source également aussi web internet ligne ton ta ses tes dont
        il elle qu peut fait nous vous vos veut sont avoir savoir faut bien
        merci bonjour salut stp plaît besoin veux voudrais j'aimerais donnez-moi question informations
        infos réponds répond réponse mots phrase phrases uniquement moins plus font combien alors
        entre peu sujet concernant propos utilise renseigne-moi selon si est-ce
        chose même toujours enfin donnez fais différents donne-nous pose
        demande dernier dernières voici caractères quelques lignes points suivant ci-dessus"
        .split_whitespace().collect()
    });
    SKIP.contains(word)
}

/// Une suggestion du modèle ne fait jamais autorité pour ajouter un nom, une
/// adresse ou un numéro. Je rétablis la version demandée si le modèle l'oublie.
pub fn safe_query(input: &str, suggestion: &str) -> Option<String> {
    if suggestion.trim().is_empty() || !web_allowed(true, input) {
        return None;
    }
    let clean = sanitized(input);
    let restricted = private_context(input);
    let requested = versions(&clean);
    let supplied: HashSet<_> = words(&clean)
        .filter(|s| !version_word(s))
        .map(str::to_lowercase)
        .filter(|w| !restricted || known(w))
        .collect();
    let proposed = sanitized(suggestion);
    let mut selected = Vec::new();
    let mut seen = HashSet::new();
    let mut anchor = false;
    let mut version_present = false;
    for word in words(&proposed) {
        let key = word.to_lowercase();
        let ver = version_word(word);
        if ver {
            if !requested.iter().any(|v| matches_word(word, v)) {
                continue;
            }
        } else if filler(&key)
            || (!supplied.contains(&key)
                && (!known(&key)
                    || restricted
                        && !matches!(
                            key.as_str(),
                            "documentation"
                                | "guide"
                                | "patch"
                                | "notes"
                                | "officiel"
                                | "officielle"
                                | "official"
                                | "release"
                                | "changes"
                                | "nouveautés"
                                | "comparaison"
                                | "résultats"
                        )))
        {
            continue;
        }
        if !seen.insert(key.clone()) || selected.len() >= 16 {
            continue;
        }
        if selected.iter().map(|s: &&str| s.len() + 1).sum::<usize>() + word.len() > 150 {
            continue;
        }
        anchor |= supplied.contains(&key) && word.chars().any(char::is_alphabetic);
        version_present |= ver;
        selected.push(word);
    }
    if !anchor {
        return None;
    }
    if !version_present {
        for version in requested.iter().take(3) {
            while selected.len() >= 16 || selected.join(" ").len() + version.len() + 1 > 150 {
                selected.pop()?;
            }
            selected.push(version);
        }
    }
    validate_query(&selected.join(" ")).ok()
}

fn matches_word(word: &str, version: &str) -> bool {
    word.trim_start_matches(['v', 'V'])
        .eq_ignore_ascii_case(version)
}

pub fn public_topic(input: &str) -> String {
    let clean = sanitized(input);
    let restricted = private_context(input);
    let topic = words(&clean)
        .filter(|w| !restricted || known(&w.to_lowercase()) || version_word(w))
        .filter(|s| {
            !filler(&s.to_lowercase()) && (!s.bytes().all(|b| b.is_ascii_digit()) || s.len() <= 4)
        })
        .take(14)
        .collect::<Vec<_>>()
        .join(" ");
    safe_query(input, &topic).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn informations_factuelles_meme_sans_demande_de_sources() {
        for text in [
            "Quelle est la capitale du Japon ?",
            "Résume les nouveautés de Path of Exile 3.25.0",
            "Résume et vérifie les derniers correctifs",
            "Et sur la 3.26.0 ?",
            "Explique les nouveautés de Python 3.13",
            "Fais-moi un rapport sur le système solaire.",
            "Compare les moteurs et cite les sources",
            "Traduis cette phrase et vérifie les faits sur Internet.",
        ] {
            for dev in [false, true] {
                assert!(needs_assessment(text, dev), "{text}");
            }
        }
        for text in [
            "Résume en cinq lignes",
            "Résume ça",
            "Peux-tu reformuler ce paragraphe ?",
            "Traduis cette phrase.",
            "Traduis cette documentation en anglais.",
            "Combien font 17 × 6 ? Réponds uniquement par le nombre.",
            "Que contient ce fichier ?",
            "Explique ce code",
            "Crée un script Tkinter",
            "Corrige le programme",
            "Teste et compile le projet",
        ] {
            for dev in [false, true] {
                assert!(!needs_assessment(text, dev), "{text}");
            }
        }
    }

    #[test]
    fn la_requete_preserve_le_sujet_public_et_la_version_demandee() {
        for text in [
            "Quel build sur Path of Exile 3.25.0 pour mon personnage ?",
            "Quelles sont les nouveautés de Path of Exile 3.25.0 ?",
        ] {
            let topic = public_topic(text);
            assert!(
                topic.contains("Path of Exile") && topic.contains("3.25.0"),
                "{topic}"
            );
            let q = safe_query(text, "Path of Exile 3.26.0 patch notes").unwrap();
            assert_eq!(q, "Path of Exile patch notes 3.25.0");
        }
        assert_eq!(
            public_topic("Quelle est la capitale du Japon ?"),
            "capitale Japon"
        );
        assert_eq!(
            public_topic("Explique le fonctionnement de Kubernetes"),
            "fonctionnement Kubernetes"
        );
        assert_eq!(
            public_topic("Quelle est la hauteur de la tour Eiffel à Paris ?"),
            "hauteur tour Eiffel Paris"
        );
        assert_eq!(
            public_topic("Résume les changements de Python 3.13"),
            "changements Python 3.13"
        );
        assert_eq!(public_topic("Et sur la 3.26.0 ?"), "");
        assert_eq!(public_versions("Et sur la 3.26.0 ?"), ["3.26.0"]);
        assert!(
            public_topic("Quel build sur Grim Dawn pour mon personnage ?").contains("Grim Dawn")
        );
        assert_eq!(
            safe_query("Blender 4.3", "Blender 4.3 documentation").as_deref(),
            Some("Blender 4.3 documentation")
        );
    }

    #[test]
    fn le_nom_d_une_chose_publique_ne_supprime_pas_le_sujet() {
        let input = "Quel est le nom anglais de la ligue introduite dans Path of Exile 3.25.0 ?";
        let topic = public_topic(input);
        assert_eq!(topic, "nom anglais ligue introduite Path of Exile 3.25.0");
        assert_eq!(
            safe_query(input, "Path of Exile 3.25.0 league English name").as_deref(),
            Some("Path of Exile 3.25.0 league English name")
        );
        let follow = "Et quel est le nom anglais de la ville à développer dans cette ligue ?";
        assert_eq!(public_topic(follow), "nom anglais ville développer ligue");
        assert_eq!(
            safe_query(
                &format!("{topic} {follow}"),
                "Path of Exile league town name"
            )
            .as_deref(),
            Some("Path of Exile league town name 3.25.0")
        );
        let planet = "Quel est le nom de la planète en orbite autour de Proxima Centauri ?";
        assert!(public_topic(planet).contains("orbite autour Proxima Centauri"));
        assert_eq!(
            safe_query(planet, "nom planète Proxima Centauri").as_deref(),
            Some("nom planète Proxima Centauri")
        );
    }

    #[test]
    fn masque_les_identites_meme_si_elles_ressemblent_a_des_termes_publics() {
        for field in [
            "Mon nom est Paris 7.42.13",
            "nom : Paris 7.42.13",
            "Nom=Paris 7.42.13",
            "Nom de famille : Paris 7.42.13",
            "Je m’appelle Paris 7.42.13",
            "Prénom : Paris 7.42.13",
            "mot de passe : Paris 7.42.13",
        ] {
            assert!(public_topic(field).is_empty(), "{field}");
            assert!(public_versions(field).is_empty(), "{field}");
            assert!(validate_query(field).is_err(), "{field}");
            let input = format!("Explique Python 3.13, {field}");
            assert_eq!(public_versions(&input), ["3.13"], "{input}");
            assert_eq!(
                safe_query(&input, "Python Paris 7.42.13").as_deref(),
                Some("Python 3.13"),
                "{input}"
            );
        }
    }

    #[test]
    fn pas_de_version_issue_d_un_secret_d_un_chemin_ou_d_un_autre_contexte() {
        for suffix in [
            "mot de passe : 7.42.13",
            "clé API = v7.42.13",
            "jeton 7.42.13",
            r"C:\Clients\Devin\7.42.13\notes.md",
            "/home/client/7.42.13",
            "https://example.org/7.42.13",
            "contact@exemple.fr",
            "client François",
            "01 02 03 04 05",
        ] {
            let input = format!("Explique Blender 4.3, {suffix}");
            assert_eq!(public_versions(&input), ["4.3"], "{suffix}");
            let actual = safe_query(&input, "Blender 7.42.13 François ProjetPersonnel").unwrap();
            assert_eq!(actual, "Blender 4.3", "{suffix}");
        }
        assert!(safe_query("Mon dossier privé", "NomInterne AdresseInterne").is_none());
        assert!(safe_query("Décris Python", "NomVenantDeLaPieceJointe").is_none());
        assert!(safe_query("Sans Internet, explique Blender", "Blender").is_none());
        assert!(public_topic("mot de passe : 7.42.13").is_empty());
        assert!(public_topic("C:\\Dossier\\NomConfidentiel\\3.26.0").is_empty());
        assert_eq!(
            safe_query("Explique Kubernetes", "Kubernetes NomDeMonFichier").unwrap(),
            "Kubernetes"
        );
    }
}
