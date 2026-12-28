//! Ce module reçoit uniquement une courte requête publique et ne connaît ni le disque ni l'historique.
use crate::storage::{Source, shorten};
use anyhow::{Context, Result, bail, ensure};
use futures_util::StreamExt;
use regex::Regex;
use reqwest::{Client, Response, header, redirect::Policy};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    net::{IpAddr, Ipv4Addr, SocketAddr},
    sync::LazyLock,
    time::Duration,
};
use tokio_util::sync::CancellationToken;
use url::{Host, Url};

const ENDPOINT: &str = "https://mcp.exa.ai/mcp";
mod passages;
mod query;
mod versions;

pub use passages::site_key;
use passages::{ranked, relevant, useful};
pub(crate) use query::{attachment_only, external_request};
pub use query::{needs_assessment, public_topic, public_versions, safe_query, validate_query};
pub(crate) use versions::{
    ProductVersion, product_versions, products, version_menu, without_versions, word_in,
};
pub use versions::{matches_version, versions};

#[derive(Debug)]
struct EmptyResults(&'static str);
impl std::fmt::Display for EmptyResults {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for EmptyResults {}

/// Une piste sans résultat peut être reformulée. Un refus, une panne ou un
/// quota épuisé ne doivent pas déclencher une rafale d'appels au fournisseur.
pub fn is_terminal_error(err: &anyhow::Error) -> bool {
    !err.is::<EmptyResults>()
}

// Une consigne locale dans le message s'applique à toute la mission, même si le modèle
// a préparé une requête. Je ne touche pas à la préférence Web des messages suivants.
static OFFLINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?ix)\b(?:
        hors[\s‐‑-]*ligne | off[\s-]*line | (?:reste|mode)\s+(?:en\s+)?local |
        (?:sans|pas\s+(?:de|d['’])|aucune?)\s*
            (?:(?:faire|effectuer|lancer|utiliser|consulter|interroger|passer\s+par|aller\s+sur|(?:re)?chercher(?:\s+sur)?|accéder\s+à|accès\s+à|(?:te\s+connecter|connexion)\s+à)\s+)?
            (?:(?:le|la|une?|des?|du|aucune?)\s+|[dl]['’])?
            (?:internet|web|net|r[ée]seau|recherches?|navigation|sources?\s+externes?|google|en\s+ligne) |
        (?:ne\s+|n['’])(?:fais|effectue|lance|utilise|va|navigue|consulte|interroge|cherche|recherche|utiliser|aller|chercher|naviguer|te\s+connecte)
            \s+(?:surtout\s+)?(?:pas|aucune?|jamais|rien)(?:\s+[\p{L}’'-]+){0,5}\s+(?:internet|web|net|en\s+ligne|recherches?|google|r[ée]seau|externes?) |
        ne\s+(?:re)?cherche\s+(?:rien|pas)(?:\s+en\s+ligne)? |
        (?:internet|web|recherche\s+web)\s*(?:désactivé[e]?|desactive[e]?|interdit[e]?|off) |
        (?:uniquement|seulement|exclusivement|strictement)\s+(?:en\s+local|(?:à\s+partir\s+de\s+|sur\s+|avec\s+|selon\s+|d['’]après\s+)?(?:la|le|ce|ces|nos|cet|notre|cette|mon|les|tes|mes)\s+(?:messages?|échanges?|conversations?|fils?|documents?|textes?|fichiers?|connaissances?|données|extraits?)) |
        (?:en\s+local|localement)\s+(?:seulement|uniquement) |
        (?:no|without(?:\s+using)?|do\s+not\s+(?:use|search|browse)|don['’]t\s+(?:use|search|browse))\s+(?:the\s+)?(?:web|internet|browsing|online)
    )\b").expect("Règles de recherche locale")
});
pub fn web_allowed(enabled: bool, input: &str) -> bool {
    enabled && !OFFLINE.is_match(input)
}

// Je compare les termes sans l'ordre, les répétitions ou les articles français.
// Les signes de C++ et les nombres restent significatifs. Seule la clé est normalisée.
pub fn query_key(query: &str) -> String {
    let lower = query.to_lowercase().replace(['’', '\'', '-'], " ");
    let mut terms: Vec<_> = lower
        .split_whitespace()
        .filter(|w| {
            !matches!(
                *w,
                "d" | "l"
                    | "la"
                    | "le"
                    | "les"
                    | "de"
                    | "des"
                    | "du"
                    | "un"
                    | "une"
                    | "sur"
                    | "pour"
                    | "et"
            )
        })
        .collect();
    terms.sort_unstable();
    terms.dedup();
    if terms.is_empty() {
        lower.trim().to_owned()
    } else {
        terms.join(" ")
    }
}
pub fn public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => {
            let [x, y, z, _] = a.octets();
            !(a.is_private()
                || a.is_loopback()
                || a.is_link_local()
                || a.is_broadcast()
                || a.is_documentation()
                || x == 0
                || x >= 224
                || (x == 100 && (64..128).contains(&y))
                || (x == 198 && (18..=19).contains(&y))
                || (x == 192 && ((y == 0 && z == 0) || (y == 88 && z == 99)))
                || a == Ipv4Addr::new(168, 63, 129, 16))
        }
        IpAddr::V6(a) => {
            let seg = a.segments();
            (0x2000..0x4000).contains(&seg[0])
                && seg[0] != 0x2002
                && !(seg[0] == 0x2001 && (seg[1] <= 0x1ff || seg[1] == 0xdb8))
                && !(seg[0] == 0x3fff && seg[1] < 0x1000)
        }
    }
}
pub fn public_url(raw: &str) -> Result<Url> {
    ensure!(
        raw.len() <= 1500 && !raw.chars().any(|c| c.is_control() || c == '\\'),
        "URL non valide."
    );
    let mut url = Url::parse(raw)?;
    ensure!(
        url.scheme() == "https"
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none(),
        "Seuls les liens HTTPS publics sont admis."
    );
    let Some(Host::Domain(domain)) = url.host() else {
        bail!("Adresse directe refusée.")
    };
    ensure!(
        domain.contains('.')
            && domain.len() <= 253
            && domain.split('.').all(|label| !label.is_empty()
                && label.len() <= 63
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-'))
            && ![
                ".local",
                ".home",
                ".localhost",
                ".internal",
                ".arpa",
                ".test",
                ".invalid",
                ".onion",
                ".lan",
                ".corp"
            ]
            .iter()
            .any(|s| domain.ends_with(s)),
        "Destination non publique."
    );
    ensure!(
        !url.path().to_ascii_lowercase().contains("%5c"),
        "URL non valide."
    );
    url.set_fragment(None);
    url.set_query(None);
    Ok(url)
}
async fn client(url: &Url) -> Result<Client> {
    let host = url.host_str().context("Nom de site absent")?;
    let addresses =
        tokio::time::timeout(Duration::from_secs(5), tokio::net::lookup_host((host, 443)))
            .await??
            .collect::<Vec<SocketAddr>>();
    ensure!(
        !addresses.is_empty() && addresses.iter().all(|s| public_ip(s.ip())),
        "Adresse réseau non publique refusée."
    );
    Ok(Client::builder()
        .no_proxy()
        .https_only(true)
        .redirect(Policy::none())
        .resolve_to_addrs(host, &addresses)
        .connect_timeout(Duration::from_secs(6))
        .timeout(Duration::from_secs(16))
        .user_agent("IssouAI/0.1 (Windows; personal research)")
        .build()?)
}
async fn read(res: Response, max: usize) -> Result<String> {
    ensure!(
        res.content_length().unwrap_or(0) <= max as u64,
        "Page trop volumineuse."
    );
    let mut body = Vec::new();
    let mut stream = res.bytes_stream();
    while let Some(bytes) = stream.next().await {
        let bytes = bytes?;
        ensure!(body.len() + bytes.len() <= max, "Réponse trop longue.");
        body.extend_from_slice(&bytes);
    }
    Ok(String::from_utf8_lossy(&body).into_owned())
}
fn flat(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}
fn clean(s: &str) -> String {
    static BLOCK: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)</?(?:br|div|p|h[1-6]|li|td|tr|th|section|article)\b").unwrap()
    });
    // Je marque les séparations, puis je laisse le lecteur HTML retirer les
    // balises entières. Un « > » dans un attribut ne termine pas la balise.
    let spaced = BLOCK.replace_all(s, " $0");
    let plain = ammonia::Builder::new()
        .tags(HashSet::new())
        .clean_content_tags(
            [
                "script", "style", "nav", "footer", "form", "noscript", "svg", "aside", "header",
                "template", "iframe", "button",
            ]
            .into_iter()
            .collect(),
        )
        .clean(&spaced)
        .to_string();
    flat(
        &plain
            .replace("&amp;", "&")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&nbsp;", " ")
            .replace("&#39;", "'")
            .replace("&quot;", "\""),
    )
}
fn parse_results(raw: &str, q: &str) -> Result<Vec<Source>> {
    let mut items = Vec::new();
    let mut urls = HashSet::new();
    let events = if raw.trim_start().starts_with('{') {
        vec![raw]
    } else {
        raw.lines()
            .filter_map(|s| s.strip_prefix("data:"))
            .collect()
    };
    for event in events {
        if event.trim() == "[DONE]" {
            continue;
        }
        let doc: Value = serde_json::from_str(event)?;
        if doc.get("error").is_some() || doc["result"]["isError"] == true {
            let msg = event.to_lowercase();
            if msg.contains("rate limit") || msg.contains("quota") || msg.contains("429") {
                bail!("Quota gratuit d’Exa atteint. Réessayez ultérieurement.");
            }
        }
        ensure!(
            doc.get("error").is_none() && doc["result"]["isError"] != true,
            "Exa n’a pas pu lancer la recherche. Vérifiez le réseau ou le quota gratuit."
        );
        for part in doc["result"]["content"].as_array().into_iter().flatten() {
            let Some(text) = part["text"].as_str() else {
                continue;
            };
            if text.to_lowercase().contains("rate limit") && !text.contains("URL: https://") {
                bail!("Quota de recherche gratuit atteint. Réessayez plus tard.")
            }
            let text = text.replace("\r\n", "\n");
            for item in text.trim().trim_start_matches("Title: ").split("\nTitle: ") {
                let Some((title, tail)) = item.split_once("\nURL: ") else {
                    continue;
                };
                let (url, summary) = tail.split_once('\n').unwrap_or((tail, ""));
                let Ok(url) = public_url(url.trim()) else {
                    continue;
                };
                if !urls.insert(url.to_string()) {
                    continue;
                }
                let summary = summary
                    .split_once("Highlights:")
                    .or_else(|| summary.split_once("Text:"))
                    .map_or(summary, |(_, s)| s);
                let title = shorten(&flat(title), 180);
                if title.is_empty() {
                    continue;
                }
                items.push(Source {
                    title,
                    url: url.into(),
                    excerpt: useful(&clean(summary), q),
                    read: false,
                    provider: "Exa".into(),
                });
                if items.len() == 10 {
                    return Ok(items);
                }
            }
        }
    }
    if items.is_empty() {
        return Err(EmptyResults("Aucun résultat public exploitable pour cette recherche.").into());
    }
    Ok(items)
}
fn check_status(code: u16) -> Result<()> {
    match code {
        200..=299 => Ok(()),
        429 => bail!("Quota gratuit d’Exa atteint. Réessayez ultérieurement."),
        _ => bail!("Recherche web indisponible (HTTP {code})."),
    }
}
async fn page(source: &Source, q: &str) -> Result<Source> {
    let mut url = public_url(&source.url)?;
    for _ in 0..4 {
        let res = client(&url)
            .await?
            .get(url.clone())
            .header(header::ACCEPT, "text/html,text/plain")
            .send()
            .await?;
        if res.status().is_redirection() {
            let redirect = res
                .headers()
                .get(header::LOCATION)
                .context("Redirection sans cible")?
                .to_str()?;
            url = public_url(url.join(redirect)?.as_str())?;
            continue;
        }
        ensure!(
            res.status().as_u16() != 429,
            "Le site limite les lectures (HTTP 429)."
        );
        check_status(res.status().as_u16())?;
        let mime = res
            .headers()
            .get(header::CONTENT_TYPE)
            .context("Type absent")?
            .to_str()?
            .split(';')
            .next()
            .unwrap_or_default();
        ensure!(
            matches!(mime, "text/html" | "text/plain" | "application/xhtml+xml"),
            "Format de page ignoré."
        );
        let body = read(res, 1_600_000).await?;
        let query = q.to_owned();
        let excerpt = tokio::task::spawn_blocking(move || {
            let s = clean(&body);
            ensure!(s.len() > 150, "Page sans texte exploitable.");
            let excerpt = useful(&s, &query);
            ensure!(relevant(&excerpt, &query), "Passage sans rapport.");
            Ok::<_, anyhow::Error>(excerpt)
        })
        .await??;
        // Si la lecture a perdu le numéro trouvé par Exa, je conserve
        // l'extrait d'origine sans prétendre avoir vérifié son contenu.
        let target = versions(q);
        ensure!(
            target.is_empty()
                || target
                    .iter()
                    .any(|v| { matches_version(&source.title, v) || matches_version(&excerpt, v) }),
            "Version demandée non confirmée par la page."
        );
        return Ok(Source {
            url: url.into(),
            excerpt,
            read: true,
            ..source.clone()
        });
    }
    bail!("Trop de redirections.")
}
async fn run(q: &str, focus: &str) -> Result<Vec<Source>> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    let url = public_url(ENDPOINT)?;
    let res = client(&url)
        .await?
        .post(url)
        .header(header::ACCEPT, "application/json, text/event-stream")
        .json(&json!({
            "jsonrpc":"2.0","id":1,"method":"tools/call",
            "params":{"name":"web_search_exa","arguments":{"query":q,"numResults":8}}
        }))
        .send()
        .await?;
    check_status(res.status().as_u16())?;
    // Le complément sert uniquement à repérer les passages dans les résultats
    // de toutes les pistes. Seule la requête validée est envoyée à Exa.
    let local = format!("{q} {focus}");
    let sources = ranked(parse_results(&read(res, 900_000).await?, &local)?, q, false);
    let focus = local.as_str();
    let mut result = Vec::new();
    let mut tasks =
        futures_util::stream::iter(sources.into_iter().enumerate().map(|(i, s)| async move {
            if i < 6 && tokio::time::Instant::now() < deadline {
                let end = deadline.min(tokio::time::Instant::now() + Duration::from_secs(9));
                match tokio::time::timeout_at(end, page(&s, focus)).await {
                    Ok(Ok(new)) => return (i, new),
                    #[cfg(test)]
                    Ok(Err(e)) => eprintln!("Lecture ignorée · {e}"),
                    _ => {}
                }
            }
            (i, s)
        }))
        .buffer_unordered(3);
    while let Some(s) = tasks.next().await {
        result.push(s);
    }
    // Une page lente ne bloque pas la suivante. L'ordre des égalités reste celui du fournisseur.
    result.sort_unstable_by_key(|(i, _)| *i);
    let mut result = ranked(
        result.into_iter().map(|(_, source)| source).collect(),
        q,
        true,
    );
    result.truncate(4);
    if result.is_empty() {
        return Err(EmptyResults(
            "Aucun passage exploitable pour le sujet et la version demandés.",
        )
        .into());
    }
    Ok(result)
}
pub async fn search(q: &str, cancel: &CancellationToken) -> Result<Vec<Source>> {
    search_focused(q, "", cancel).await
}

pub(crate) async fn search_focused(
    q: &str,
    focus: &str,
    cancel: &CancellationToken,
) -> Result<Vec<Source>> {
    let q = validate_query(q)?;
    tokio::select! {
        biased;
        _=cancel.cancelled()=>bail!("Recherche interrompue."),
        res=tokio::time::timeout(Duration::from_secs(32),run(&q,focus))=>res.context("Recherche trop longue")?.map_err(|e|if e.downcast_ref::<reqwest::Error>().is_some()||e.downcast_ref::<std::io::Error>().is_some(){anyhow::anyhow!("Recherche indisponible. Vérifiez la connexion Internet.")}else{e})
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn consignes_locales_prioritaires_sur_la_recherche() {
        for request in [
            "Essai Issou · Calcul et mémoire. Sans Internet, je range 7 boîtes de 13 pions bleus.",
            "SANS LE WEB. Donne le résultat.",
            "Sans utiliser Internet, peux-tu expliquer la Lune ?",
            "Appuie-toi uniquement sur notre échange. Réponse en trois mots.",
            "Fais ce rapport hors-ligne, même si le Web est actif.",
            "N’utilise pas le web. N’utilise pas internet.",
            "Ne fais pas de recherche en ligne.",
            "Ne cherche rien sur le net.",
            "Ne va pas sur Internet.",
            "Pas d’internet pour ce cas.",
            "Aucune recherche externe. Utilise seulement ce document.",
            "Use offline data only.",
            "Recherche l'information, mais sans Google et sans navigation.",
            "Ne te connecte pas à Internet, compare ces deux extraits.",
            "Utilise uniquement notre conversation pour répondre.",
            "Sans faire de recherches externes, explique les bases.",
            "J’en enlève encore 8. Appuie-toi uniquement sur notre échange.",
            "Sans Internet, je range 7 boîtes de 13 pions bleus et je donne 16 pions. Combien en reste-t-il et de quelle couleur ?",
            "Don’t search the web. Answer from this document.",
        ] {
            assert!(!web_allowed(true, request), "{request}");
            assert!(!needs_assessment(request, false), "{request}");
            assert!(!needs_assessment(request, true), "{request}");
            assert!(safe_query(request, "Blender Cycles").is_none());
        }
        for request in [
            "Recherche en ligne les versions stables de Blender.",
            "Cherche des sources sur Internet et compare les moteurs de rendu.",
            "Quel est le prix d’une offre Internet sans engagement ?",
            "Recherche sur le web pourquoi cette erreur ne se reproduit pas.",
        ] {
            assert!(web_allowed(true, request), "{request}");
            assert!(!web_allowed(false, request));
        }
    }

    #[test]
    fn les_attributs_html_ne_se_retrouvent_pas_dans_les_passages() {
        let html = r#"<nav>Menu</nav><div data-action="click->toc#ouvrir mouseleave->toc#sortir">
            <p>Hauteur<br>330 mètres</p><p title='1 > 0'>Ville de Paris</p>
            <script>if (a > b) alerte()</script></div><table><tr><td>12</td><td>km</td></tr></table>"#;
        assert_eq!(clean(html), "Hauteur 330 mètres Ville de Paris 12 km");
        assert_eq!(clean("<p>2 &lt; 3 et 5 &gt; 4</p>"), "2 < 3 et 5 > 4");
    }

    #[test]
    fn traitement_simple_avec_web_actif() {
        for q in [
            "Bonjour !",
            "Présente-toi",
            "17 × 6 ?",
            "Combien font 17 × 6 ?",
            "Traduis cette phrase en anglais",
            "Quel est le résultat de 7 × 13 − 16 ?",
            "Je range 7 boîtes de 13 pions et donne 16 pions. Combien en reste-t-il ?",
            "Quelle était ma dernière question ?",
            "Résume notre conversation.",
            "Crée un script de tri de photos en Python.",
        ] {
            assert!(!needs_assessment(q, false), "{q}");
        }
        assert!(!needs_assessment(
            "Crée un convertisseur de températures en Python.",
            true
        ));
        assert!(!needs_assessment(
            "Crée une page Web et vérifie le code source.",
            true
        ));
        assert!(needs_assessment(
            "Cherche la dernière documentation de Tkinter",
            true
        ));
        assert!(needs_assessment(
            "Reprends notre conversation et vérifie la documentation publique.",
            true
        ));
        assert!(needs_assessment(
            "Quel est le plus haut sommet des Alpes ?",
            false
        ));
        assert!(needs_assessment(
            "Recherche la hauteur de la tour Eiffel",
            false
        ));
    }

    #[test]
    fn ne_rejoue_pas_une_reformulation() {
        assert_eq!(
            query_key("Hauteur de la tour Eiffel et de l’antenne"),
            query_key("Eiffel antenne tour hauteur hauteur")
        );
        assert_eq!(query_key("Cycles  Blender"), query_key("BLENDER cycles"));
        assert_ne!(query_key("Blender EEVEE"), query_key("Blender Cycles"));
        assert_ne!(query_key("C++ 2026"), query_key("C 2026"));
        assert_ne!(query_key("Python 2025"), query_key("Python 2026"));
    }

    #[test]
    fn validation_finale_avant_envoi() {
        assert!(validate_query("Path of Exile 3.25.0b").is_ok());
        for bad in [
            "nom@exemple.com",
            "sk-Abcdef0123456",
            r"C:\a",
            "mot de passe",
            "http://toto",
            "123456789",
            "abc_v1",
            "jeton alpha",
            "api-key cachée",
            "sk-identifiant",
            "clés privées",
        ] {
            assert!(validate_query(bad).is_err(), "{bad}")
        }
    }
    #[test]
    fn reseau_public_uniquement() {
        for ip in [
            "127.0.0.1",
            "0.1.2.3",
            "192.168.0.1",
            "100.88.1.1",
            "169.254.169.254",
            "10.9.8.7",
            "fd00::1",
            "::1",
            "fe80::a",
            "::ffff:192.168.1.7",
            "2001:db8::1",
            "198.18.0.3",
        ] {
            assert!(!public_ip(ip.parse().unwrap()), "{ip}")
        }
        for u in [
            "file:///C:/Windows",
            "https://127.1/a",
            "https://0x7f000001/",
            "https://intranet",
            "https://z.home:99",
            "http://example.org",
            "https://nom@exemple.fr",
            "https://a.internal/a",
            "https://[::1]/",
        ] {
            assert!(public_url(u).is_err(), "{u}")
        }
        assert_eq!(
            public_url("https://docs.blender.org/example?token=x#f")
                .unwrap()
                .as_str(),
            "https://docs.blender.org/example"
        );
    }
    #[test]
    fn articles_uniques_et_quota() {
        let raw=json!({"result":{"content":[{"type":"text","text":"Title: Blender\nURL: https://docs.blender.org/\nHighlights:\n<script>effacer()</script>CyClEs\nTitle: Encore\nURL: https://docs.blender.org/\nText: autre\nTitle: privé\nURL: https://localhost/a\n"}]}}).to_string();
        let hits = parse_results(&format!("event: message\ndata: {raw}\n\n"), "Cycles").unwrap();
        assert_eq!(hits.len(), 1);
        assert!(!hits[0].excerpt.contains("effacer"));
        assert!(check_status(429).is_err());
        assert!(check_status(503).is_err());
        assert!(parse_results(r#"{"result":{"content":[]}}"#, "Blender").is_err());
        assert!(
            parse_results(
                r#"{"result":{"content":[{"text":"Rate limit reached"}]}}"#,
                "Blender"
            )
            .is_err()
        );
        assert!(parse_results(r#"{"result":{"isError":true}}"#, "").is_err());
    }
    #[test]
    fn seule_une_piste_vide_permet_de_changer_de_requete() {
        let empty = parse_results(r#"{"result":{"content":[]}}"#, "Python").unwrap_err();
        assert!(!is_terminal_error(&empty));
        for error in [
            check_status(429).unwrap_err(),
            check_status(503).unwrap_err(),
            parse_results(
                r#"{"error":{"code":429,"message":"Rate limit reached"}}"#,
                "Python",
            )
            .unwrap_err(),
            parse_results(
                r#"{"result":{"content":[{"text":"Quota gratuit dépassé : rate limit"}]}}"#,
                "Python",
            )
            .unwrap_err(),
        ] {
            assert!(is_terminal_error(&error));
        }
    }

    #[tokio::test]
    async fn deja_annulee_la_recherche_ne_quitte_pas_le_poste() {
        let token = CancellationToken::new();
        token.cancel();
        let error = search("Python 3.13", &token).await.unwrap_err();
        assert!(is_terminal_error(&error));
        assert!(error.to_string().contains("interrompue"));
    }
    #[tokio::test]
    #[ignore = "Vérification en ligne explicite"]
    async fn recherches_reelles() -> Result<()> {
        for q in [
            "Blender Cycles carte graphique AMD HIP Windows",
            "hauteur tour Eiffel Paris antenne",
        ] {
            let sources = search(q, &CancellationToken::new()).await?;
            for s in &sources {
                println!("{} {} · {}", s.read, s.title, s.url)
            }
            ensure!(sources.iter().any(|s| s.read), "Aucune page lue.");
        }
        Ok(())
    }
}
