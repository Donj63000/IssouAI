//! Les trois formats proviennent du même texte. Aucun script du modèle n'est chargé par l'interface.
use crate::{
    platform, policy,
    storage::{Artifact, Turn, shorten, valid_id},
};
use anyhow::{Context, Result, bail, ensure};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd, html};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

mod evidence;
#[cfg(test)]
pub(crate) use evidence::diagnose;
pub(crate) use evidence::{
    Citation, WebStream, applicable, citations, cite_measure, complete_name, local_conflicts,
    observed_evidence, personal, verified_answer, verified_evidence,
};

pub type PdfResult = oneshot::Sender<Result<()>>;
pub type PdfPrinter = Arc<dyn Fn(String, PathBuf, PdfResult) + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Pdf,
    Html,
    Md,
}
impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Html => "html",
            Self::Md => "md",
        }
    }
}
pub fn requested(input: &str, selected: &[Format]) -> Vec<Format> {
    let s = input.to_lowercase();
    let words = s.split(|c: char| !c.is_alphanumeric()).collect::<Vec<_>>();
    // Les deux fichiers directs restent disponibles si l'impression PDF échoue.
    [Format::Md, Format::Html, Format::Pdf]
        .into_iter()
        .filter(|f| {
            selected.contains(f)
                || words.contains(&f.extension())
                || (*f == Format::Md && words.contains(&"markdown"))
        })
        .collect()
}
pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
pub fn render(md: &str) -> String {
    // Je convertis le HTML brut en texte et retire images et liens actifs. Les références validées ont leurs propres boutons.
    let parser = Parser::new_ext(md, Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH)
        .filter_map(|event| match event {
            Event::Html(t) | Event::InlineHtml(t) => Some(Event::Text(t)),
            Event::Start(Tag::Image { .. } | Tag::Link { .. })
            | Event::End(TagEnd::Image | TagEnd::Link) => None,
            other => Some(other),
        });
    let mut out = String::new();
    html::push_html(&mut out, parser);
    ammonia::Builder::new()
        .rm_tags([
            "img", "a", "video", "audio", "source", "iframe", "object", "script", "form", "input",
            "button", "style",
        ])
        .url_relative(ammonia::UrlRelative::Deny)
        .clean(&out)
        .to_string()
}
// Je réutilise le découpage Markdown pour préserver aussi les blocs indentés,
// les délimiteurs de longueur variable et les indices de tableau en ligne.
fn outside_code(text: &str, mut transform: impl FnMut(&str) -> String) -> String {
    let mut out = String::new();
    let mut start = 0;
    for (event, range) in Parser::new_ext(text, Options::ENABLE_TABLES).into_offset_iter() {
        if matches!(event, Event::Start(Tag::CodeBlock(_)) | Event::Code(_)) && range.start >= start
        {
            out.push_str(&transform(&text[start..range.start]));
            out.push_str(&text[range.clone()]);
            start = range.end;
        }
    }
    out.push_str(&transform(&text[start..]));
    out
}
pub fn clean_citations(raw: &str, n: usize) -> String {
    static CITE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[(\d{1,8})\]").unwrap());
    static HREF: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"(?i)https?://[^\s<>()"\]]+"#).unwrap());
    outside_code(raw, |s| {
        let s = HREF.replace_all(s, "(lien non vérifié retiré)");
        CITE.replace_all(&s, |m: &regex::Captures| {
            if (1..=n).contains(&m[1].parse::<usize>().unwrap_or_default()) {
                m[0].to_owned()
            } else {
                "[référence inconnue]".into()
            }
        })
        .to_string()
    })
}
pub(crate) fn without_local_citations(raw: &str) -> String {
    static LOCAL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[M[0-9]+\]").unwrap());
    outside_code(raw, |s| {
        LOCAL
            .replace_all(s, "[référence locale indisponible]")
            .into_owned()
    })
}
// La relecture peut conserver un bon chiffre mais le rattacher à une mauvaise
// page. Je compare les repères concrets des phrases aux extraits effectivement lus.
pub(crate) fn check_links(text: &str, sources: &[crate::storage::Source]) -> (String, usize, bool) {
    use std::collections::BTreeSet;
    static GROUP: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\[\d{1,2}\](?:[ \t]*,?[ \t]*\[\d{1,2}\])*").unwrap());
    // Un numéro complet reste un seul repère, y compris le suffixe d'un correctif.
    static TERMS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\b(?:[vV]?[0-9]+(?:[.,][0-9]+)+(?:-?[a-zA-Z]+[0-9]*(?:\.[0-9]+)*)?|[0-9]+|[\p{L}][\p{L}\d]*)\b").unwrap()
    });
    let normalize = |s: &str| {
        let s = if s.contains('.') {
            s.trim_start_matches(['v', 'V'])
        } else {
            s
        };
        s.to_lowercase().replace(',', ".")
    };
    let tokens = |value: &str| {
        TERMS
            .find_iter(value)
            .map(|m| normalize(m.as_str()))
            .collect::<BTreeSet<_>>()
    };
    let evidence: Vec<_> = sources
        .iter()
        .map(|s| {
            let mut words = tokens(&s.excerpt);
            // Le titre peut préciser la version d'un passage sans la répéter.
            // Il ne peut pas justifier à lui seul un prix ou une mesure.
            if crate::search::versions(&s.excerpt).is_empty() {
                words.extend(crate::search::versions(&s.title));
            }
            words
        })
        .collect();
    let mut fixed = 0;
    let mut uncertain = false;
    let mut inline = false;
    let answer = outside_code(text, |block| {
        let mut output = String::new();
        for line in block.split_inclusive('\n') {
            // La bibliographie complète est déjà ajoutée à chaque format.
            if inline
                && GROUP
                    .find(line.trim())
                    .is_some_and(|m| m.as_str() == line.trim().trim_end_matches('.'))
            {
                continue;
            }
            let mut cursor = 0;
            for group in GROUP.find_iter(line) {
                let before = &line[cursor..group.start()];
                let tail = &line[group.end()..];
                output.push_str(before);
                cursor = group.end();
                // Une citation peut suivre la ponctuation. Dans « 42 m. [1] »,
                // la dernière phrase est celle qui précède l'espace final.
                let context = before.trim_end();
                let phrase = context.rsplit_once(". ").map_or(context, |(_, end)| end);
                if tail.starts_with('(')
                    || !phrase.contains(char::is_alphabetic)
                    || before.ends_with(char::is_alphanumeric)
                {
                    output.push_str(group.as_str());
                    continue;
                }
                inline = true;
                let indices: Vec<_> = group
                    .as_str()
                    .split(|c: char| !c.is_ascii_digit())
                    .filter_map(|s| s.parse::<usize>().ok()?.checked_sub(1))
                    .filter(|&idx| idx < evidence.len())
                    .collect();
                let markers: BTreeSet<_> = TERMS
                    .find_iter(phrase)
                    .map(|m| m.as_str())
                    .filter(|s| {
                        s.len() >= 2
                            && (s.starts_with(|c: char| c.is_ascii_digit())
                                || s.contains('.')
                                || (s.len() >= 3
                                    && s.chars()
                                        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())))
                    })
                    .map(normalize)
                    .collect();
                if markers.is_empty()
                    || markers
                        .iter()
                        .all(|m| indices.iter().any(|&i| evidence[i].contains(m)))
                {
                    output.push_str(group.as_str());
                    continue;
                }
                let terms = tokens(phrase);
                let best = evidence
                    .iter()
                    .enumerate()
                    .filter(|(_, words)| markers.is_subset(words))
                    .map(|(i, words)| {
                        (
                            i,
                            terms
                                .intersection(words)
                                .filter(|w| {
                                    w.len() >= 4
                                        && !markers.contains(*w)
                                        && !matches!(
                                            w.as_str(),
                                            "dans"
                                                | "pour"
                                                | "avec"
                                                | "cette"
                                                | "elle"
                                                | "sont"
                                                | "comme"
                                                | "plus"
                                                | "entre"
                                                | "leur"
                                        )
                                })
                                .count(),
                        )
                    })
                    .filter(|(_, score)| *score >= 2)
                    .max_by_key(|&(i, score)| (score, sources[i].read));
                if let Some((i, _)) = best {
                    output.push_str(&format!("[{}]", i + 1));
                    fixed += 1;
                } else {
                    // L'absence d'indice lexical n'est pas une preuve de contradiction.
                    uncertain = true;
                    output.push_str(group.as_str());
                }
            }
            output.push_str(&line[cursor..]);
        }
        output
    });
    (answer.trim_end().to_owned(), fixed, uncertain)
}

// Une correction de phrase peut recopier les références qui la suivent déjà.
// Je ne fusionne que les groupes identiques adjacents sur une même ligne.
fn unique_references(text: &str) -> String {
    static GROUP: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\[M?\d{1,8}\](?:[ \t]*,[ \t]*\[M?\d{1,8}\])*\.").unwrap());
    let mut output = String::new();
    let mut last = "";
    let mut offset = 0;
    for current in GROUP.find_iter(text) {
        let gap = &text[offset..current.start()];
        if current.as_str() != last || !gap.trim_matches([' ', '\t']).is_empty() {
            output.push_str(gap);
            output.push_str(current.as_str());
        }
        offset = current.end();
        last = current.as_str();
    }
    output.push_str(&text[offset..]);
    output
}

// Je retire seulement les phrases de livraison isolées. Les cartes des fichiers
// sont créées après leur contrôle et portent le véritable résultat de l'export.
pub fn report_body(text: &str) -> String {
    static NOTICE: LazyLock<Regex> = LazyLock::new(|| {
        // J'exige une phrase de livraison complète. Une précision factuelle telle
        // que « Le rapport a été généré à partir du recensement » reste intacte.
        let formats =
            r"(?:\s*(?:en|aux?|formats?|suivants?|pdf|html|markdown|md|et|ou|[,/():+\-]))*";
        let object = format!(
            r"(?:(?:les?|la|vos?|tes?|ces|ton|votre|des|ce|cette|une?|nos)\s+)?(?:(?:trois|deux|[23])\s+)?(?:fichiers?|documents?|rapports?|exports?|versions?|formats?|pdf)\b{formats}"
        );
        let action = r"(?:généré|créé|joint|préparé|enregistré|disponible|téléchargeable|exporté|fourni|prêt)e?s?";
        Regex::new(&format!(r"(?ix)^(?:(?:note|info(?:rmation)?|remarque)\s*[:\-—]?\s*)?
            (?:{object}\s+(?:(?:a|ont)\s+été|sont|seront|est|sera)\s+
                (?:(?:déjà|automatiquement|maintenant|désormais|bien)\s+)?{action}
                (?:\s+et\s+(?:(?:sont|est)\s+)?{action})?{formats}
              |(?:j['’]ai|nous\s+avons)\s+{action}\s+{object}
              |(?:vous\s+pouvez|tu\s+peux)\s+télécharger\s+{object})
            (?:\s+(?:automatiquement|avec\s+succès|ci-dessous|en\s+pièces?\s+jointes?|(?:pour\s+le|au)\s+téléchargement|à\s+télécharger))?
            \s*[.!]?$")).unwrap()
    });
    outside_code(text, |block| {
        unique_references(block)
            .split_inclusive('\n')
            .filter(|line| {
                let plain = line
                    .trim()
                    .trim_start_matches(['-', '•'])
                    .replace(['*', '_'], "");
                !NOTICE.is_match(plain.trim())
            })
            .collect()
    })
    .trim_matches(['\n', '\r'])
    .to_owned()
}

fn heading(answer: &str) -> Option<(&str, &str)> {
    let (first, rest) = answer.trim_start_matches(['\r', '\n']).split_once('\n')?;
    let h = first.strip_prefix("# ")?.trim().trim_matches('*').trim();
    (!rest.trim().is_empty()
        && (2..=110).contains(&h.chars().count())
        && !h.contains(['[', ']', '<', '>', '`']))
    .then_some((h, rest.trim_start_matches(['\r', '\n'])))
}

fn subject_title(t: &Turn) -> String {
    // Si le modèle omet le titre, je garde le sujet de la première phrase
    // et m'arrête avant un mot entier plutôt que de couper une consigne.
    let first = t.input.trim().lines().next().unwrap_or_default();
    let mut subject = first.split_terminator(['?', '!']).next().unwrap_or(first);
    subject = subject.split(". ").next().unwrap_or(subject);
    static INTRO: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?ix)^(?:
            recherche(?:\s+(?:web|sur\s+(?:le\s+)?web|sur\s+internet))?(?:\s+sur)? |
            (?:(?:fais|rédige|prépare|crée|écris|fournis|donne)(?:-moi)?\s+une?\s+)?
            (?:(?:court|petit|bref)e?\s+)?(?:rapport|synthèse|étude|comparatif|comparaison|résumé)
            (?:\s+(?:court|bref|détaillé|complet)e?)?\s+sur
        )\s+",
        )
        .unwrap()
    });
    static END: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?ix)(?:\s*[,;]\s*(?:en|avec|source|cite|réponds|puis|donne|formats?)\b|\s+en\s+(?:pdf|html|markdown|md)\b)").unwrap()
    });
    let subject = INTRO.replace(subject.trim(), "");
    let cleaned = END.split(&subject).next().unwrap_or_default();
    let mut label = String::new();
    for word in cleaned.split_whitespace() {
        if label.chars().count() + word.chars().count() + usize::from(!label.is_empty()) > 96 {
            break;
        }
        if !label.is_empty() {
            label.push(' ');
        }
        label.push_str(word);
    }
    let label = label.trim_matches(|c: char| c.is_whitespace() || ",.:;–—-".contains(c));
    let mut chars = label.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => "Rapport Issou.AI".to_string(),
    }
}

fn article(t: &Turn) -> (String, String) {
    let clean = if t.mode == crate::storage::Mode::Work {
        report_body(&t.answer)
    } else {
        t.answer.clone()
    };
    if let Some((title, mut rest)) = heading(&clean) {
        while let Some((again, following)) = heading(rest) {
            if again != title {
                break;
            }
            rest = following;
        }
        return (title.to_string(), rest.to_string());
    }
    (subject_title(t), clean)
}
const PRIVATE_NOTICE: &str =
    "Cette réponse s’appuie sur des fiches locales et peut contenir des informations privées.";

// Je n'exporte ni un chemin vers le PC ni le contenu original. Après une
// suppression, le numéro reste celui du rapport, sans pointer vers un homonyme.
fn local_notes(t: &Turn) -> Vec<String> {
    if t.memory.is_empty() || !t.answer.contains("[M") {
        return Vec::new();
    }
    let ids = citations(&t.answer);
    t.memory
        .iter()
        .enumerate()
        .filter_map(|(i, item)| {
            let n = i + 1;
            if !ids.contains(&Citation::Local(n)) {
                return None;
            }
            let label = if item.title.is_empty() {
                "Version indisponible".to_string()
            } else if item.start == 0 || item.end < item.start {
                "Fiche locale".to_string()
            } else if item.start == item.end {
                format!("Fiche locale · ligne {}", item.start)
            } else {
                format!("Fiche locale · lignes {} à {}", item.start, item.end)
            };
            Some(format!("[M{n}] {label}"))
        })
        .collect()
}

fn safe_markdown(s: &str) -> String {
    // Le fichier reste lisible hors ligne. Je neutralise les images externes, balises et liens proposés par le modèle.
    outside_code(s, |line| {
        line.replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace("![", "\\![")
            .replace("](", "]\\(")
    })
}
pub fn markdown(t: &Turn) -> String {
    let (title, body) = article(t);
    let mut out = format!(
        "# {}\n\n*Issou.AI · {}*\n\n",
        safe_markdown(&title),
        t.model.title()
    );
    if !t.info.is_empty() {
        out.push_str(&format!("**Note** — {}\n\n", safe_markdown(&t.info)))
    }
    let notes = local_notes(t);
    if !notes.is_empty() {
        out.push_str(&format!("**{PRIVATE_NOTICE}**\n\n"));
    }
    out.push_str(&safe_markdown(&body));
    if !notes.is_empty() {
        out.push_str("\n\n## Mémoire locale\n\n");
        out.push_str(&notes.join("\n\n"));
    }
    if !t.sources.is_empty() {
        out.push_str("\n\n## Sources consultées\n\n");
        for (i, s) in t.sources.iter().enumerate() {
            out.push_str(&format!(
                "[{}] {} · {}  \n{}\n\n",
                i + 1,
                safe_markdown(&s.title.replace(['\r', '\n'], " ")),
                if s.read { "page lue" } else { "extrait" },
                crate::search::public_url(&s.url)
                    .map(|url| url.to_string())
                    .unwrap_or_else(|_| "Lien indisponible".into())
            ))
        }
    }
    out
}
pub fn html_page(t: &Turn) -> String {
    let (title, body) = article(t);
    let mut sources = String::new();
    let notes = local_notes(t);
    if !notes.is_empty() {
        sources.push_str("<h2>Mémoire locale</h2>");
        for label in &notes {
            sources.push_str(&format!("<p>{}</p>", escape(label)));
        }
    }
    if !t.sources.is_empty() {
        sources.push_str("<h2>Sources consultées</h2><ol>");
        for s in &t.sources {
            // Je garde l'emplacement d'une ancienne référence même si son URL
            // ne peut plus être ouverte. Les numéros suivants restent stables.
            let link = match crate::search::public_url(&s.url) {
                Ok(url) => {
                    let url = escape(url.as_str());
                    format!(r#"<a rel="noopener noreferrer" href="{url}">{url}</a>"#)
                }
                Err(_) => "Lien indisponible".to_owned(),
            };
            sources.push_str(&format!(
                r#"<li><b>{}</b> · {}<br>{link}</li>"#,
                escape(&s.title),
                if s.read { "page lue" } else { "extrait" }
            ));
        }
        sources.push_str("</ol>");
    }
    let mut note = if t.info.is_empty() {
        String::new()
    } else {
        format!("<aside><b>Note</b> — {}</aside>", escape(&t.info))
    };
    if !notes.is_empty() {
        note.push_str(&format!("<aside>{PRIVATE_NOTICE}</aside>"));
    }
    format!(
        r#"<!doctype html><html lang="fr"><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'"><meta name="viewport" content="width=device-width, initial-scale=1"><title>{title}</title><style>{css}</style></head>
<body><main><header><strong>Issou<span>.AI</span></strong><small>{model} &nbsp; / &nbsp; {date}</small></header><h1>{title}</h1>{note}<article>{body}</article>{sources}</main></body></html>"#,
        title = escape(&title),
        css = include_str!("../ui/shared/print.css"),
        model = t.model.title(),
        date = chrono::DateTime::from_timestamp(t.stamp, 0)
            .unwrap_or_default()
            .with_timezone(&chrono::Local)
            .format("%d/%m/%Y"),
        body = render(&body)
    )
}
pub fn check_pdf(path: &Path) -> Result<()> {
    let data = policy::bounded(path, 64 * 1024 * 1024)?;
    ensure!(
        data.len() > 512 && data.starts_with(b"%PDF-"),
        "Le PDF est incomplet."
    );
    // WebView2 termine par la position de la table des objets. Un simple
    // marqueur de fin ne suffit pas à reconnaître une impression interrompue.
    let tail = data
        .trim_ascii_end()
        .strip_suffix(b"%%EOF")
        .context("Fin du PDF absente.")?;
    let mut parts = tail
        .rsplit(|c| c.is_ascii_whitespace())
        .filter(|s| !s.is_empty());
    let offset = parts
        .next()
        .and_then(|s| std::str::from_utf8(s).ok())
        .and_then(|s| s.parse::<usize>().ok())
        .context("Index du PDF absent.")?;
    ensure!(
        parts.next() == Some(b"startxref".as_slice()) && offset < tail.len(),
        "Index du PDF incomplet."
    );
    let index = &tail[offset..];
    ensure!(
        index.starts_with(b"xref")
            || index[..index.len().min(512)]
                .windows(5)
                .any(|w| w == b"/XRef"),
        "Index du PDF invalide."
    );
    Ok(())
}

pub fn verify(root: &Path, file: &Artifact) -> Result<()> {
    let path = policy::known_file(root, file)?;
    ensure!(
        path.extension()
            .is_some_and(|ext| ext == file.kind.as_str()),
        "Format du rapport incohérent."
    );
    match file.kind.as_str() {
        "pdf" => check_pdf(&path),
        "md" | "html" => {
            let bytes = policy::bounded(&path, 64 * 1024 * 1024)?;
            let text = std::str::from_utf8(&bytes).context("Encodage du document illisible.")?;
            if file.kind == "md" {
                ensure!(
                    text.starts_with("# ") && text.contains("\n\n"),
                    "Markdown incomplet."
                );
            } else {
                ensure!(
                    text.starts_with("<!doctype html>")
                        && text.contains("<article>")
                        && text.trim_end().ends_with("</body></html>"),
                    "HTML incomplet."
                );
            }
            Ok(())
        }
        _ => bail!("Format de rapport inconnu."),
    }
}

pub async fn export(
    root: &Path,
    t: &Turn,
    format: Format,
    printer: &PdfPrinter,
    cancel: &CancellationToken,
) -> Result<Artifact> {
    export_with_receipt(root, t, format, printer, cancel, |_| Ok(())).await
}

// Je ne retire que mon temporaire, y compris si la tâche est abandonnée
// entre l'impression et la publication. Le fichier final reste à l'utilisateur.
struct Temporary(PathBuf);
impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub async fn export_with_receipt(
    root: &Path,
    t: &Turn,
    format: Format,
    printer: &PdfPrinter,
    cancel: &CancellationToken,
    mut receipt: impl FnMut(&Artifact) -> Result<()> + Send,
) -> Result<Artifact> {
    ensure!(
        valid_id(&t.thread) && valid_id(&t.id) && !t.answer.trim().is_empty(),
        "Pas de réponse à exporter."
    );
    ensure!(!cancel.is_cancelled(), "Export arrêté.");
    let folder = format!("Documents/{}/{}", t.thread, t.id);
    let dir = policy::checked_dir(root, &folder)?;
    ensure!(
        platform::free_space(&dir)? > 4 * 1024 * 1024,
        "Espace insuffisant pour l’export."
    );
    let ext = format.extension();
    let (title, body) = article(t);
    ensure!(
        !body.trim().is_empty(),
        "Le rapport ne contient aucun texte à exporter."
    );
    let stem = title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .take(6)
        .collect::<Vec<_>>()
        .join("-");
    let stem = shorten(&stem, 54);
    let mut i = 1;
    let (name, path) = loop {
        let name = format!("Issou-{stem}-{}-v{i}.{ext}", &t.id[..6]);
        let path = policy::safe_join(&dir, &name)?;
        if !path.exists() {
            break (name, path);
        }
        i += 1;
        ensure!(i <= 9999, "Trop de révisions.");
    };
    let tmp_rel = format!("{folder}/.{}.tmp.{ext}", platform::id());
    let tmp = policy::safe_join(root, &tmp_rel)?;
    ensure!(!tmp.try_exists()?, "Le fichier temporaire existe déjà.");
    let tmp = Temporary(tmp);
    match format {
        Format::Md | Format::Html => {
            let expected = if format == Format::Md {
                markdown(t)
            } else {
                html_page(t)
            };
            policy::write_new(&tmp.0, expected.as_bytes())?;
            ensure!(
                policy::bounded(&tmp.0, 64 * 1024 * 1024)? == expected.as_bytes(),
                "Le texte exporté ne correspond pas au rapport."
            );
        }
        Format::Pdf => {
            let (tx, rx) = oneshot::channel();
            printer(html_page(t), tmp.0.clone(), tx);
            tokio::select! {
                _ = cancel.cancelled() => bail!("Impression annulée."),
                result = tokio::time::timeout(Duration::from_secs(60), rx) => result
                    .context("Délai d’impression dépassé")?
                    .context("Impression interrompue")??,
            }
            check_pdf(&tmp.0)?;
        }
    }
    ensure!(!cancel.is_cancelled(), "Export arrêté.");
    let mut file = policy::record(root, &tmp_rel, ext)?;
    file.path = format!("{folder}/{name}");
    file.name = name;
    receipt(&file)?;
    ensure!(!cancel.is_cancelled(), "Export arrêté.");
    policy::publish(&tmp.0, &path)?;
    verify(root, &file)?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::{Mode, Source};

    fn example() -> Turn {
        let mut t = Turn::new(
            String::new(),
            "Rédige un rapport court sur la hauteur de la tour Eiffel avec son antenne, source à l’appui, en PDF, HTML et Markdown.".into(),
            Mode::Work, Default::default(),
        );
        t.answer = "# **La tour Eiffel et son antenne**\n\n# La tour Eiffel et son antenne\n\nMesure vérifiée [1].\n\n| Élément | Valeur |\n| --- | --- |\n| Hauteur | 330 m |\n\n~~~python\nprint(données[8])\n~~~\n\n**Note** — Les fichiers PDF, HTML et Markdown ont été générés.".into();
        t.sources.push(Source {
            title: "Référence témoin".into(),
            url: "https://exemple.fr/tour".into(),
            excerpt: "Extrait témoin".into(),
            read: true,
            provider: "test".into(),
        });
        t
    }

    #[test]
    fn rapproche_les_references_des_indices_sans_toucher_au_code() {
        let sources = [
            "L'antenne radio de six mètres prépare la diffusion numérique DAB+.",
            "Hauteur de la tour en 2022, 330 mètres.",
            "Signal DAB isolé dans une autre ville.",
        ]
        .map(|excerpt| Source {
            title: "Page".into(),
            url: "https://exemple.fr".into(),
            provider: "test".into(),
            read: true,
            excerpt: excerpt.into(),
        });
        let (body, note, unknown) = check_links(
            "La tour culmine à 330 mètres [2]. L'antenne radio permet la diffusion DAB+ [2].\n\n[1][2][3]\n",
            &sources,
        );
        assert_eq!(
            body,
            "La tour culmine à 330 mètres [2]. L'antenne radio permet la diffusion DAB+ [1]."
        );
        assert_eq!((note, unknown), (1, false));
        let (body, note, unknown) = check_links(
            "Valeur de 712 mètres [2]. `a[19] = 330`\n\n```\n[1][2]\n```",
            &sources,
        );
        assert_eq!((note, unknown), (0, true));
        assert!(body.contains("a[19] = 330") && body.contains("[1][2]"));
        let (body, note, unknown) = check_links("Mesures de 330 mètres en 2022 [1][2].", &sources);
        assert_eq!((note, unknown), (0, false));
        assert!(body.ends_with("[1][2]."));
        assert!(check_links("Valeur de 712 mètres. [2]", &sources).2);
    }

    #[test]
    fn relecture_evite_les_references_redoublees() {
        let fragment = "Mesure [1], [2]. [1], [2]. Deuxième fait [1], [2]. [4].\n[4].";
        assert_eq!(
            report_body(fragment),
            "Mesure [1], [2]. Deuxième fait [1], [2]. [4].\n[4]."
        );
        let code = "`[1]. [1].`\n\n```text\n[1]. [1].\n```";
        assert_eq!(report_body(code), code);
    }
    #[test]
    fn un_titre_et_un_meme_article_pour_les_trois_formats() {
        let mut t = example();
        assert_eq!(
            requested(&t.input, &[Format::Pdf]),
            [Format::Md, Format::Html, Format::Pdf]
        );
        let md = markdown(&t);
        let html = html_page(&t);
        assert_eq!(md.matches("# La tour Eiffel et son antenne").count(), 1);
        assert_eq!(html.matches("<h1>").count(), 1);
        assert!(html.contains("<h1>La tour Eiffel et son antenne</h1>"));
        assert!(html.contains("<table>") && html.contains("<pre>"));
        for doc in [&md, &html] {
            for expected in [
                "Mesure vérifiée [1]",
                "Élément",
                "330 m",
                "données[8]",
                "Référence témoin",
                "https://exemple.fr/tour",
            ] {
                assert!(doc.contains(expected), "{expected} absent de {doc}");
            }
            assert!(!doc.contains("ont été générés"), "{doc}");
        }
        t.answer = "La hauteur mesurée est de 330 m [1].".into();
        assert!(markdown(&t).starts_with("# La hauteur de la tour Eiffel avec son antenne\n"));
        t.input =
            "Recherche sur le web la hauteur de la tour Eiffel à Paris. Cite la source.".into();
        assert!(markdown(&t).starts_with("# La hauteur de la tour Eiffel à Paris\n"));
    }

    #[test]
    fn les_exports_conservent_les_indices_apres_reouverture_et_refus_de_lien() {
        let mut t = example();
        t.sources[0].url = "javascript:alert(1)".to_owned();
        t.sources.push(Source {
            title: "Note du correctif".into(),
            url: "https://exemple.fr/modifications".into(),
            excerpt: "Les dégâts augmentent de 15 %.".into(),
            read: false,
            provider: "Exa".into(),
        });
        t.answer = "Les dégâts augmentent de 15 % [2].".into();
        t.info = "Prix non confirmé.".into();
        let restored: Turn = serde_json::from_slice(&serde_json::to_vec(&t).unwrap()).unwrap();
        for doc in [markdown(&restored), html_page(&restored)] {
            assert!(doc.contains("15 % [2]") && doc.contains("Prix non confirmé."));
            assert!(
                doc.find("Lien indisponible").unwrap() < doc.find("Note du correctif").unwrap()
            );
            assert!(doc.contains("https://exemple.fr/modifications"));
            assert!(!doc.contains("javascript:"));
        }
    }

    #[test]
    fn garde_les_faits_et_le_code_sans_annonces_de_livraison() {
        for line in [
            "Le rapport a été généré à partir du recensement.",
            "Le barrage a généré 100 MWh d’électricité.",
            "Les fichiers sont générés par Python à chaque mise à jour.",
            "Le document est disponible aux archives depuis 1969.",
            "    Les fichiers ont été générés.",
            "> Le rapport a été généré.",
            "~~~\nLes documents sont prêts.\n~~~",
        ] {
            assert_eq!(report_body(line), line);
        }
        for line in [
            "J’ai créé les fichiers PDF et HTML.",
            "**Note :** Les documents sont prêts à télécharger !",
            "Les trois fichiers sont disponibles au téléchargement.",
            "Le rapport a été préparé en PDF, HTML et Markdown.",
            "Vous pouvez télécharger le rapport en PDF.",
        ] {
            assert_eq!(report_body(line), "", "{line}");
        }
        let code = "`données[40]` et [4]\n\n~~~python\nprint(table[3])\n~~~\n\n    tableau[80]";
        assert_eq!(
            clean_citations(code, 1),
            code.replace("[4]", "[référence inconnue]")
        );
    }

    // Ce document vide sert à contrôler l'en-tête et la table des objets.
    // L'impression du contenu réel reste le rôle de WebView2.
    fn pdf_fixture() -> String {
        let mut text = format!("%PDF-1.4\n%{}\n", "-".repeat(420));
        let mut index = vec![];
        for object in [
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Count 1 /Kids [3 0 R] >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << >> >>",
        ] {
            index.push(text.len());
            text.push_str(&format!("{} 0 obj\n{object}\nendobj\n", index.len()));
        }
        let offset = text.len();
        text.push_str("xref\n0 4\n0000000000 65535 f \n");
        for pos in index {
            text.push_str(&format!("{pos:010} 00000 n \n"));
        }
        text.push_str(&format!(
            "trailer\n<< /Size 4 /Root 1 0 R >>\nstartxref\n{offset}\n%%EOF\n"
        ));
        text
    }

    #[tokio::test]
    async fn recu_avant_publication_et_controle_de_reprise() -> Result<()> {
        let d = tempfile::tempdir()?;
        let t = example();
        let cancel = CancellationToken::new();
        let expected = html_page(&t);
        let printer: PdfPrinter = Arc::new(move |html, path, tx| {
            assert_eq!(html, expected);
            let _ = tx.send(policy::write_new(&path, pdf_fixture().as_bytes()));
        });
        for fmt in requested(&t.input, &[]) {
            let mut receipt = None;
            let f = export_with_receipt(d.path(), &t, fmt, &printer, &cancel, |file| {
                assert!(!d.path().join(&file.path).exists());
                assert!(receipt.replace(file.clone()).is_none());
                Ok(())
            })
            .await?;
            let receipt = receipt.unwrap();
            assert_eq!(receipt.path, f.path);
            verify(d.path(), &receipt)?;
            let file_path = d.path().join(f.path);
            let mut data = std::fs::read(&file_path)?;
            data[0] = b'!';
            std::fs::write(&file_path, &data)?;
            assert!(verify(d.path(), &receipt).is_err());
            assert_eq!(std::fs::read(file_path)?, data);
        }
        Ok(())
    }

    #[tokio::test]
    async fn refus_du_recu_annulation_et_conflit_de_destination() -> Result<()> {
        let d = tempfile::tempdir()?;
        let t = example();
        let cancel = CancellationToken::new();
        let printer: PdfPrinter = Arc::new(|_, _, _| panic!("Impression non demandée"));
        let dir = d.path().join("Documents").join(&t.thread).join(&t.id);
        assert!(
            export_with_receipt(d.path(), &t, Format::Md, &printer, &cancel, |_| bail!(
                "Journal saturé"
            ))
            .await
            .is_err()
        );
        assert_eq!(std::fs::read_dir(&dir)?.count(), 0);
        assert!(
            export_with_receipt(d.path(), &t, Format::Md, &printer, &cancel, |_| {
                cancel.cancel();
                Ok(())
            })
            .await
            .is_err()
        );
        assert_eq!(std::fs::read_dir(&dir)?.count(), 0);
        let mut user_path = PathBuf::new();
        assert!(
            export_with_receipt(
                d.path(),
                &t,
                Format::Html,
                &printer,
                &CancellationToken::new(),
                |f| {
                    user_path = d.path().join(&f.path);
                    policy::write_new(&user_path, b"Version personnelle")
                }
            )
            .await
            .is_err()
        );
        assert_eq!(std::fs::read_dir(&dir)?.count(), 1);
        assert_eq!(std::fs::read(user_path)?, b"Version personnelle");
        Ok(())
    }

    #[test]
    fn contenu_passif() {
        let text = render(
            "<script>bad()</script>\n\n![espion](https://exemple.fr/x) [ouvrir](javascript:alert())\n\n|A|B|\n|---|---|\n|a|é|",
        );
        for fragment in ["<script", "<img", "href=", "src=", "javascript:"] {
            assert!(!text.contains(fragment), "{text}")
        }
        assert!(text.contains("<table>") && text.contains("é"));
        assert_eq!(
            clean_citations("Test [1] [8] https://faux.org", 1),
            "Test [1] [référence inconnue] (lien non vérifié retiré)"
        );
        assert_eq!(
            requested("En PDF, HTML et Markdown", &[Format::Md]).len(),
            3
        );
    }
    #[tokio::test]
    async fn revisions_et_pdf_incomplet() -> Result<()> {
        let d = tempfile::tempdir()?;
        let mut t = Turn::new(
            "".into(),
            "L’été / essai".into(),
            Default::default(),
            Default::default(),
        );
        t.answer = "Étude chiffrée 102".into();
        let cancel = CancellationToken::new();
        let print: PdfPrinter = Arc::new(|_, path, tx| {
            std::fs::write(path, b"%PDF").unwrap();
            let _ = tx.send(Ok(()));
        });
        let mut names = Vec::new();
        for f in [Format::Md, Format::Html, Format::Md] {
            let file = export(d.path(), &t, f, &print, &cancel).await?;
            assert!(std::fs::read_to_string(policy::known_file(d.path(), &file)?)?.contains("102"));
            names.push(file.name)
        }
        assert_ne!(names[0], names[2]);
        assert!(
            export(d.path(), &t, Format::Pdf, &print, &cancel)
                .await
                .is_err()
        );
        cancel.cancel();
        assert!(
            export(d.path(), &t, Format::Html, &print, &cancel)
                .await
                .is_err()
        );
        Ok(())
    }
}
