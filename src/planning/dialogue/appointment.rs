//! Un rendez-vous peut être donné en deux temps. Je garde les informations
//! du premier message dans ce fil jusqu'à la réponse, sans réserver de créneau.
use super::*;
use chrono::NaiveDateTime;
use regex::Regex;
use std::sync::LazyLock;

static DATE_HEURE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"(?i)\b(aujourd['’]hui|après[- ]demain|demain|lundi|mardi|mercredi|jeudi|vendredi|samedi|dimanche)\b,?\s+(?:[aà]\s*)?([01]?\d|2[0-3])(?:\s*(?:h(?:eures?)?|:)\s*([0-5]\d)?|(?:\s+heures?))\b"
).unwrap()
});
static INTRO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"(?i)^(?:j['’ ]ai\s+|(?:ajoute|note|programme|prévois|crée|planifie)(?:-moi)?\s+|(?:mon |un )?(?:rendez[- ]vous|rdv)\b)"
).unwrap()
});
static PREFIXE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"(?i)^(?:(?:un |mon )?(?:rendez[- ]vous|rdv)\b\s*)?(?:(?:chez|avec)\s+)?(?:(?:le|la|un|une)\s+|l['’])?"
).unwrap()
});
static MINUTES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(\d{1,4}|cinq|dix|quinze|vingt|trente|quarante cinq)(?:\s*(?:minutes?|min|mn))?$")
        .unwrap()
});
static HEURES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"^(\d{1,2}|une|deux|trois)\s*(?:h|heures?)\s*(?:([0-5]?\d)(?:\s*(?:min|minutes?))?|(?:et )?demie)?$"
).unwrap()
});
static FIN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"^(?:jusqu a|jusqu à|fin à|ça finit à|ça se termine à)\s+([01]?\d|2[0-3])\s*(?:h(?:eures?)?\s*)?([0-5]\d)?$"
).unwrap()
});

fn duration(text: &str) -> Option<i64> {
    let text = text
        .strip_prefix("pendant ")
        .or_else(|| text.strip_prefix("pour "))
        .unwrap_or(text);
    match text {
        "un quart d heure" => return Some(15),
        "une demi heure" | "une demie heure" => return Some(30),
        "trois quarts d heure" | "trois quarts d heures" => return Some(45),
        _ => {}
    }
    if let Some(cap) = MINUTES.captures(text) {
        return match &cap[1] {
            "cinq" => Some(5),
            "dix" => Some(10),
            "quinze" => Some(15),
            "vingt" => Some(20),
            "trente" => Some(30),
            "quarante cinq" => Some(45),
            n => n.parse().ok(),
        };
    }
    let h = HEURES.captures(text)?;
    let hours: i64 = match &h[1] {
        "une" => 1,
        "deux" => 2,
        "trois" => 3,
        n => n.parse().ok()?,
    };
    let minutes = if text.ends_with("demie") {
        30
    } else {
        h.get(2).map_or(0, |m| m.as_str().parse().unwrap_or(0))
    };
    Some(hours * 60 + minutes)
}

fn one(action: Value) -> Option<Value> {
    Some(json!({"actions":[action]}))
}

pub(super) fn interpret(text: &str, ctx: &Value, today: NaiveDate) -> Result<Option<Value>> {
    if text.contains(['?', ';', '\n']) {
        return Ok(None);
    }
    let msg = normalized(text);
    if ctx["awaitingDuration"].is_object() {
        let mut action = ctx["awaitingDuration"].clone();
        if matches!(
            msg.as_str(),
            "non" | "annule" | "annuler" | "annule ça" | "laisse tomber" | "oublie" | "non merci"
        ) {
            return Ok(one(json!({"action":"cancelDraft"})));
        }
        let minutes = if let Some(cap) = FIN.captures(&msg) {
            let start = NaiveDateTime::parse_from_str(s(&action, "start"), "%Y-%m-%dT%H:%M")?;
            let end = start
                .date()
                .and_hms_opt(
                    cap[1].parse()?,
                    cap.get(2).map_or("0", |m| m.as_str()).parse()?,
                    0,
                )
                .context("Heure de fin invalide.")?;
            Some((end - start).num_minutes())
        } else {
            duration(&msg)
        };
        if let Some(n) = minutes {
            if n <= 0 || n > 1440 {
                return Ok(one(action));
            }
            action["minutes"] = json!(n);
            return Ok(one(action));
        }
        if matches!(
            msg.as_str(),
            "oui" | "ok" | "d accord" | "je confirme" | "confirme"
        ) {
            return Ok(one(action));
        }
    }
    let clean = text.trim_end_matches(['.', '!']).trim();
    let Some(c) = DATE_HEURE.captures(clean) else {
        return Ok(None);
    };
    let Some(day) = tools::explicit_day(&clean.to_lowercase(), today) else {
        return Ok(None);
    };
    let span = c.get(0).unwrap();
    let trim = |ch: char| ch.is_whitespace() || ch == ',';
    let before = clean[..span.start()].trim_matches(trim);
    let after = clean[span.end()..].trim_matches(trim);
    let subject = format!("{before} {after}");
    let Some(intro) = INTRO.find(subject.trim()) else {
        return Ok(None);
    };
    let remainder = subject.trim()[intro.end()..].trim();
    let title = PREFIXE.replace(remainder, "");
    let title = title.trim();
    // Je laisse les demandes composées, les conditions, les durées, les
    // changements d'horaire et les rappels au modèle. Aucune perte de consigne.
    if title.is_empty()
        || title.chars().count() > 90
        || !title
            .chars()
            .all(|c| c.is_alphabetic() || matches!(c, ' ' | '\'' | '’' | '-'))
        || normalized(title).split_whitespace().any(|w| {
            matches!(
                w,
                "et" | "pas"
                    | "jamais"
                    | "sans"
                    | "si"
                    | "sauf"
                    | "durant"
                    | "pendant"
                    | "pour"
                    | "à"
                    | "jusqu"
                    | "avant"
                    | "après"
                    | "avec"
                    | "de"
                    | "heure"
                    | "heures"
                    | "minutes"
                    | "rappelle"
                    | "annule"
                    | "déplace"
                    | "supprime"
                    | "préviens"
                    | "rappel"
                    | "alarme"
                    | "plutôt"
                    | "chaque"
                    | "tous"
                    | "demain"
            )
        })
    {
        return Ok(None);
    }
    let start = format!(
        "{day}T{:0>2}:{}",
        &c[2],
        c.get(3).map_or("00", |m| m.as_str())
    );
    Ok(one(
        json!({"action":"create","kind":"fixed","title":title,"start":start}),
    ))
}

pub(super) fn ask_duration(decoded: &Value, ctx: &mut Value) -> Option<String> {
    let [action] = items(decoded, "actions") else {
        return None;
    };
    if action["action"] == "cancelDraft" {
        return Some(
            "D’accord, je laisse ce rendez-vous de côté. Ton agenda reste inchangé.".into(),
        );
    }
    if action["action"] != "create"
        || !action["end"].is_null()
        || !action["minutes"].is_null()
        || s(action, "title").trim().is_empty()
    {
        return None;
    }
    let start = NaiveDateTime::parse_from_str(s(action, "start"), "%Y-%m-%dT%H:%M").ok()?;
    ctx["awaitingDuration"] = action.clone();
    ctx["day"] = json!(start.date().to_string());
    ctx["to"] = ctx["day"].clone();
    ctx["refs"] = json!([]);
    ctx["pending"] = Value::Null;
    Some(format!(
        "Pour « {} » le {} à {}, combien de temps dois-je prévoir ? Tu peux répondre « 30 minutes » ou « 1 h ».",
        s(action, "title"),
        start.format("%d/%m/%Y"),
        start.format("%H h %M")
    ))
}
