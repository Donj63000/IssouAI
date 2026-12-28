//! Je ne fournis à l'IA aucun accès à la base. Je transforme un ensemble
//! d'intentions en commandes contrôlées, puis j'affiche les faits relus.
use super::*;
use chrono::{Duration, NaiveDateTime};

fn moment(value: &str) -> Result<NaiveDateTime> {
    NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M")
        .context("Précise le jour et l’heure du rendez-vous.")
}
fn iso(d: NaiveDateTime) -> String {
    d.format("%Y-%m-%dT%H:%M").to_string()
}
fn when(text: &str) -> String {
    moment(text)
        .map(|d| d.format("%d/%m/%Y à %H h %M").to_string())
        .unwrap_or_default()
}
pub(super) fn line(v: &Value) -> String {
    if let Some(p) = v.get("settings") {
        return preferences(p);
    }
    if v["entity"].is_string() {
        return line(&v["value"]);
    }
    if v["base"].is_object() {
        return line(&v["base"]);
    }
    if v["start"].is_string() {
        let location = s(v, "location");
        let span = format!(
            "{} jusqu’à {}",
            when(s(v, "start")),
            if s(v, "start").get(..10) == s(v, "end").get(..10) {
                s(v, "end").get(11..).unwrap_or("").replace(':', " h ")
            } else {
                when(s(v, "end"))
            }
        );
        let mut out = if v["title"].is_string() {
            format!("{} · {span}", s(v, "title"))
        } else {
            span
        };
        if !location.is_empty() {
            out.push_str(" · ");
            out.push_str(location)
        }
        for rule in items(v, "reminders") {
            let name = match s(rule, "type") {
                "windows" => "notification",
                "bubble" => "message",
                _ => "alarme",
            };
            let at = moment(s(v, "start"))
                .and_then(|start| reminders::deadline(start, rule))
                .map(|d| when(&iso(d)))
                .unwrap_or_else(|_| "horaire à vérifier".into());
            out.push_str(&format!(" · {name} {at}"));
        }
        out
    } else if v["title"].is_string() {
        let progress = if v["reservedMinutes"].is_number() {
            format!(
                " · {} min réservées · {} min réalisées · {} min à placer",
                v["reservedMinutes"], v["completedMinutes"], v["remainingMinutes"]
            )
        } else {
            String::new()
        };
        format!(
            "{} · {} min{}{}{}",
            s(v, "title"),
            v["minutes"],
            if s(v, "due").is_empty() {
                String::new()
            } else {
                format!(" · avant le {}", s(v, "due"))
            },
            progress,
            if v["done"] == true {
                " · terminée"
            } else {
                ""
            }
        )
    } else {
        "Préférences du planning".into()
    }
}
fn preferences(p: &Value) -> String {
    let days = items(p, "days")
        .iter()
        .filter_map(|v| {
            ["", "lun.", "mar.", "mer.", "jeu.", "ven.", "sam.", "dim."]
                .get(v.as_u64()? as usize)
                .copied()
        })
        .collect::<Vec<_>>()
        .join(" ");
    let on = |k: &str| if p[k] == true { "oui" } else { "non" };
    let clock = |k: &str| {
        if s(p, k).is_empty() {
            "désactivé"
        } else {
            s(p, k)
        }
    };
    format!(
        "{} – {} · {days}\nMatin {} · soir {} · tranquillité {} ({} – {})\nSon {} · volume {} % · lecture {} · débit {}\nWindows {} · détails masqués {} · relais {} · {} rappel(s) par défaut",
        s(p, "dayStart"),
        s(p, "dayEnd"),
        clock("morning"),
        clock("evening"),
        on("quiet"),
        s(p, "quietStart"),
        s(p, "quietEnd"),
        on("sound"),
        p["volume"],
        on("readAloud"),
        p["speechRate"],
        on("windows"),
        on("private"),
        on("fallback"),
        items(p, "defaultReminders").len()
    )
}

pub(super) fn reference(v: &Value) -> Value {
    json!({"id":v["id"],"occurrence":v["occurrence"],"start":v["start"],"end":v["end"],"kind":v["kind"],"title":v["title"],"task":v["start"].is_null()})
}

pub(super) fn receipt(r: &Value, ctx: &mut Value) -> String {
    let changes = items(r, "changes");
    let mut result = match changes {
        [] => "L’agenda est déjà à jour.".to_owned(),
        [one] if one["after"].is_null() => format!(
            "J’ai retiré « {} » de ton planning.",
            s(&one["before"], "title")
        ),
        [one] if one["before"].is_null() => "C’est ajouté à ton planning.".to_owned(),
        [_] => "C’est modifié dans ton planning.".to_owned(),
        _ => format!("J’ai enregistré les {} changements.", changes.len()),
    };
    let mut refs = vec![];
    for change in items(r, "changes").iter().take(8) {
        if let Some(after) = change.get("after").filter(|v| v.is_object()) {
            let mut item = after;
            if item["entity"].is_string() {
                item = &item["value"];
            }
            if item["base"].is_object() {
                item = &item["base"];
            }
            if item["title"].is_string() && item["id"].is_string() {
                refs.push(reference(item));
                result.push_str(&format!("\n{}", line(item)));
            }
        }
    }
    ctx["refs"] = json!(refs);
    ctx["revision"] = r["revision"].clone();
    ctx["pending"] = Value::Null;
    for rest in items(r, "remaining").iter().take(20) {
        result.push_str(&format!(
            "\nÀ placer · {} min · {}",
            rest["minutes"],
            s(rest, "reason")
        ));
    }
    result
}

fn read(root: &Path, a: &Value, today: NaiveDate) -> Result<Value> {
    let action = s(a, "action");
    // Pour « après le travail », je lis aussi les postes de la journée dans la même révision.
    let mut req = json!({"op":if action=="free" && a["afterWork"]!=true {"free"}else{"list"}});
    for k in ["query", "from", "to"] {
        if !s(a, k).is_empty() {
            req[k] = a[k].clone()
        }
    }
    if action == "free" && a["minutes"].is_number() {
        req["minutes"] = a["minutes"].clone();
    }
    if req["from"].is_null() && req["to"].is_null() && s(a, "query").is_empty() {
        req["from"] = json!(today.to_string());
    }
    if req["from"].is_string() && req["to"].is_null() {
        req["to"] = req["from"].clone();
    }
    calendar::run(root, &req)
}

fn list_response(root: &Path, a: &Value, ctx: &mut Value, today: NaiveDate) -> Result<String> {
    if a["action"] == "inbox" {
        let inbox = reminders::run(root, &json!({"op":"inbox"}), true)?;
        let list = items(&inbox, "alerts");
        ctx["alerts"] = json!(list.iter().take(24).map(|v| &v["id"]).collect::<Vec<_>>());
        let mut lines = vec![format!("{} rappel(s) dans le centre.", list.len())];
        for (i, v) in list.iter().take(24).enumerate() {
            lines.push(format!(
                "{}. {} · {} · {}",
                i + 1,
                when(s(v, "at")),
                s(v, "title"),
                s(v, "message")
            ));
        }
        return Ok(lines.join("\n"));
    }
    if a["action"] == "history" {
        let history = calendar::run(root, &json!({"op":"history"}))?;
        let mut rows = vec!["Dernières modifications".to_string()];
        for item in items(&history, "history").iter().take(10) {
            rows.push(s(item, "summary").to_owned())
        }
        return Ok(rows.join("\n"));
    }
    let data = read(root, a, today)?;
    if a["action"] == "preferences" {
        return Ok(preferences(&data["settings"]));
    }
    let period = if data["from"] == data["to"] {
        s(&data, "from").to_owned()
    } else {
        format!("{} → {}", s(&data, "from"), s(&data, "to"))
    };
    let (key, label) = match s(a, "action") {
        "total" => {
            let mins = data["totalMinutes"]
                .as_i64()
                .context("Total non disponible.")?;
            return Ok(format!(
                "Du {} au {}, tu as réservé {} h {:02}{}. Le temps réellement effectué dépend de ton suivi.",
                s(&data, "from"),
                s(&data, "to"),
                mins / 60,
                mins % 60,
                if s(a, "query").is_empty() {
                    String::new()
                } else {
                    format!(" pour « {} »", s(a, "query"))
                }
            ));
        }
        "tasks" => ("tasks", "Tes tâches"),
        "free" => ("free", "Tes disponibilités"),
        _ => ("events", "Ton agenda"),
    };
    let mut list = items(&data, key);
    let mut rows = vec![format!("{label} · {period}")];
    if matches!(key, "events" | "free") && a["afterWork"] == true {
        if let Some(shift) = items(&data, "events")
            .iter()
            .rev()
            .find(|e| e["kind"] == "work")
        {
            let end = s(shift, "end");
            rows.push(format!("Tu termines le travail le {}.", when(end)));
            list = &list[list.partition_point(|e| s(e, "start") < end)..];
            if key == "events"
                && let Some(free) = items(&data, "free").iter().find(|v| s(v, "start") >= end)
            {
                rows.push(format!(
                    "Première disponibilité après le travail · {}",
                    line(free)
                ));
            }
        } else {
            rows.push(
                "Je n’ai pas d’horaire de travail pour cette date. Voici toute la journée.".into(),
            )
        }
    }
    if list.is_empty() {
        rows.push(
            if key == "free" {
                "Aucun créneau disponible selon tes horaires."
            } else {
                "Aucun élément trouvé pour cette demande."
            }
            .to_owned(),
        )
    }
    for (i, item) in list.iter().take(24).enumerate() {
        let mut row = format!("{}. {}", i + 1, line(item));
        if !s(item, "notes").is_empty() {
            row.push_str(&format!(" · {}", shorten(s(item, "notes"), 220)));
        }
        rows.push(row);
    }
    if list.len() > 24 {
        rows.push(format!(
            "{} autres résultats. Précise la période pour les détailler.",
            list.len() - 24
        ))
    }
    if data["openEnded"] == true {
        rows.push("Les séries se poursuivent au-delà de cette période.".into());
    }
    for w in items(&data, "warnings") {
        if let Some(w) = w.as_str() {
            rows.push(w.to_owned());
        }
    }
    ctx["refs"] = json!(list.iter().take(24).map(reference).collect::<Vec<_>>());
    ctx["revision"] = data["revision"].clone();
    if key == "events" && !s(a, "query").is_empty() && s(a, "from").is_empty() {
        let day = list.first().and_then(|item| s(item, "start").get(..10));
        ctx["day"] = json!(day);
        ctx["to"] = json!(day);
    } else if key != "tasks" {
        ctx["day"] = data["from"].clone();
        ctx["to"] = data["to"].clone();
    }
    Ok(rows.join("\n"))
}

fn resolve(
    root: &Path,
    a: &Value,
    ctx: &Value,
    today: NaiveDate,
    task: bool,
    rev: &Value,
) -> Result<Value> {
    let n = a["index"].as_u64().unwrap_or(0) as usize;
    let refs = items(ctx, "refs");
    let mut filter = a.clone();
    let pointer = if n != 0 || (s(a, "query").is_empty() && s(a, "from").is_empty()) {
        let idx = if n > 0 {
            n - 1
        } else {
            ensure!(refs.len() == 1, "Quel élément veux-tu modifier ?");
            0
        };
        let hint = refs
            .get(idx)
            .context("Je n’ai pas identifié cet élément. Précise son titre et sa date.")?;
        ensure!(
            ctx["revision"] == *rev && hint["task"] == task && hint["id"].is_string(),
            "La sélection a changé. Redonne-moi le titre et la date."
        );
        if let Some(d) = s(hint, "start").get(..10) {
            filter["from"] = json!(d);
            filter["to"] = json!(d)
        }
        filter["query"] = Value::Null;
        Some(hint)
    } else {
        None
    };
    let data = read(root, &filter, today)?;
    ensure!(
        data["revision"] == *rev,
        "L’agenda a changé. Redemande-moi la modification."
    );
    let mut matches = items(&data, if task { "tasks" } else { "events" })
        .iter()
        .filter(|v| {
            pointer.is_none_or(|p| {
                p["id"] == v["id"]
                    && (s(p, "occurrence").is_empty() || p["occurrence"] == v["occurrence"])
            })
        });
    let first = matches
        .next()
        .context("Je ne retrouve pas cet élément. Précise le titre ou la date.")?;
    if let Some(next) = matches.next() {
        bail!(
            "Plusieurs éléments correspondent. Lequel ? {} ou {} ?",
            line(first),
            line(next)
        )
    }
    Ok(first.clone())
}

fn copy_keys(src: &Value, dst: &mut Value, fields: &[&str]) {
    for &k in fields {
        if let Some(val) = src.get(k) {
            dst[k] = val.clone()
        }
    }
}

fn edit(a: &Value, existing: Option<Value>) -> Result<Value> {
    let new = existing.is_none();
    let mut v = existing.unwrap_or_else(|| json!({"kind":"fixed","repeat":"none"}));
    let before = if new {
        None
    } else {
        Some((moment(s(&v, "start"))?, moment(s(&v, "end"))?))
    };
    copy_keys(
        a,
        &mut v,
        &[
            "title", "location", "notes", "kind", "repeat", "until", "locked", "start", "end",
        ],
    );
    if a["reminders"].is_array() {
        let mut rules = if a["appendReminders"] == true {
            items(&v, "reminders").to_vec()
        } else {
            vec![]
        };
        rules.extend_from_slice(items(a, "reminders"));
        v["reminders"] = json!(rules);
    }
    if let Some(delta) = a["shift"].as_i64() {
        ensure!(
            delta.unsigned_abs() <= 525600 && a["start"].is_null() && a["end"].is_null(),
            "Décalage ambigu."
        );
        let (start, end) = before.context("Précise le rendez-vous à décaler.")?;
        v["start"] = json!(iso(start + Duration::minutes(delta)));
        v["end"] = json!(iso(end + Duration::minutes(delta)));
    } else if a["end"].is_null() {
        let length = if let Some(n) = a["minutes"].as_i64() {
            ensure!((1..=525600).contains(&n), "Durée invalide.");
            Duration::minutes(n)
        } else {
            let (start, end) = before.context("Combien de temps faut-il prévoir ?")?;
            end - start
        };
        v["end"] = json!(iso(moment(s(&v, "start"))? + length));
    }
    ensure!(
        !s(&v, "title").trim().is_empty(),
        "Quel titre donner à cet événement ?"
    );
    Ok(json!({"action":"save","event":v,"scope":a["scope"].as_str().unwrap_or("one")}))
}

// Même un appel bien formé ne suffit pas à autoriser une écriture. Je vérifie
// l'ordre explicite, le titre et les horaires du message, indépendamment du modèle.
fn simple_order(
    text: &str,
    a: &Value,
    old: Option<&Value>,
    event: &Value,
    ctx: &Value,
    today: NaiveDate,
) -> bool {
    if text.contains(['?', ';', '\n']) || event["locked"] == true || event["repeat"] != "none" {
        return false;
    }
    if let Some(old) = old {
        // Un index généré par le modèle seul n’identifie jamais la cible.
        // Je vérifie à nouveau la phrase complète et sa référence dans ce fil.
        let Ok(Some(order)) = followup::interpret(text, ctx, today) else {
            return false;
        };
        return old["locked"] != true
            && old["repeat"] == "none"
            && old["kind"] == "flex"
            && a["shift"].as_i64().is_some_and(|delta| delta > 0)
            && &order["actions"][0] == a
            && (a["index"] == 1 || s(a, "query").eq_ignore_ascii_case(s(old, "title")));
    }
    let Ok(Some(order)) = followup::simple(text, today) else {
        return false;
    };
    let expected = &order["actions"][0];
    expected["action"] == "create"
        && s(expected, "title").to_lowercase() == s(event, "title").to_lowercase()
        && ["kind", "start", "end"]
            .iter()
            .all(|k| expected[*k] == event[*k])
        && a.as_object().is_some_and(|o| {
            o.keys()
                .all(|k| matches!(k.as_str(), "action" | "title" | "kind" | "start" | "end"))
        })
        && moment(s(event, "start")).is_ok_and(|start| start > Local::now().naive_local())
}

pub(super) fn explicit_day(text: &str, today: NaiveDate) -> Option<NaiveDate> {
    use chrono::Datelike;
    let mut days = vec![];
    for (idx, word) in [
        "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche",
    ]
    .into_iter()
    .enumerate()
    {
        if text.split(|c: char| !c.is_alphabetic()).any(|w| w == word) {
            days.push(
                today
                    + Duration::days(
                        (idx as i64 - today.weekday().num_days_from_monday() as i64).rem_euclid(7),
                    ),
            )
        }
    }
    if text
        .split(|c: char| !c.is_alphabetic())
        .any(|w| w == "demain")
    {
        days.push(
            today
                + Duration::days(
                    if text.contains("après-demain") || text.contains("après demain") {
                        2
                    } else {
                        1
                    },
                ),
        )
    }
    if text.contains("aujourd") {
        days.push(today)
    }
    if days.len() == 1 { days.pop() } else { None }
}

pub(super) fn execute(
    root: &Path,
    text: &str,
    decoded: &Value,
    ctx: &mut Value,
    today: NaiveDate,
) -> Result<String> {
    let acts = items(decoded, "actions");
    ensure!(!acts.is_empty(), "Précise ce que tu souhaites faire.");
    if let Some(a) = acts.iter().find(|a| a["action"] == "clarify") {
        ctx["pending"] = Value::Null;
        let question = s(a, "question").trim();
        return Ok(
            if question.ends_with('?')
                && !question[..question.len() - 1].contains(['?', '.', '!', '\n'])
            {
                s(a, "question").to_owned()
            } else {
                "Quel jour et quels horaires souhaites-tu ?".to_owned()
            },
        );
    }
    let revision = calendar::run(
        root,
        &json!({"op":"list","from":today.to_string(),"to":today.to_string()}),
    )?["revision"]
        .clone();
    let mut reads = vec![];
    let mut changes = vec![];
    let mut direct = false;
    for a in acts {
        let action = s(a, "action");
        match action {
            "adjustDelay" => {
                let prev = &ctx["pending"]["request"];
                ensure!(
                    prev["revision"] == revision,
                    "L’agenda a changé. Redemande le déplacement avant de modifier ce rappel."
                );
                changes = items(prev, "changes").to_vec();
                let idx = a["index"].as_u64().context("Rappel introuvable.")? as usize;
                let reminder = &mut changes.get_mut(idx).context("Rappel introuvable.")?["event"]["reminders"]
                    [0];
                reminder["minutes"] = a["minutes"].clone();
                reminder["time"] = json!("");
            }
            "removePeriod" => {
                let data = read(root, a, today)?;
                ensure!(data["revision"] == revision, "L’agenda a changé.");
                for e in items(&data, "events").iter().filter(|v| {
                    v["kind"] == "fixed"
                        && s(v, "start").get(..10).is_some_and(|d| d >= s(a, "from"))
                }) {
                    changes.push(json!({"action":"delete","id":e["id"],"scope":"one","occurrence":e["occurrence"]}));
                }
                ensure!(!changes.is_empty(), "Aucun rendez-vous dans cette période.");
                reads.push(format!(
                    "{} rendez-vous du {} au {} inclus.",
                    changes.len(),
                    s(a, "from"),
                    s(a, "to")
                ));
                ctx["day"] = a["from"].clone();
                ctx["to"] = a["to"].clone();
            }
            "list" | "free" | "tasks" | "total" | "history" | "preferences" | "inbox" => {
                reads.push(list_response(root, a, ctx, today)?)
            }
            "create" | "edit" | "delete" => {
                let old = if action == "create" {
                    None
                } else {
                    Some(resolve(root, a, ctx, today, false, &revision)?)
                };
                if action == "delete" {
                    let event = old.unwrap();
                    changes.push(json!({"action":"delete","id":event["id"],"occurrence":event["occurrence"],"scope":a["scope"].as_str().unwrap_or("one")}));
                } else {
                    let change = edit(a, old.clone())?;
                    direct = acts.len() == 1
                        && ctx["pending"].is_null()
                        && simple_order(text, a, old.as_ref(), &change["event"], ctx, today);
                    changes.push(change);
                }
            }
            "task" | "editTask" | "deleteTask" => {
                let mut task = if action == "task" {
                    json!({})
                } else {
                    resolve(root, a, ctx, today, true, &revision)?
                };
                if action == "deleteTask" {
                    changes.push(json!({"action":"deleteTask","id":task["id"]}));
                    continue;
                }
                copy_keys(
                    a,
                    &mut task,
                    &[
                        "title",
                        "project",
                        "minutes",
                        "priority",
                        "notes",
                        "done",
                        "due",
                        "minBlock",
                        "completedMinutes",
                        "reminders",
                    ],
                );
                changes.push(json!({"action":"task","task":task}));
            }
            "settings" => {
                let mut settings = json!({});
                copy_keys(
                    a,
                    &mut settings,
                    &[
                        "dayStart",
                        "dayEnd",
                        "days",
                        "morning",
                        "evening",
                        "private",
                        "quiet",
                        "windows",
                        "sound",
                        "volume",
                        "fallback",
                        "quietStart",
                        "quietEnd",
                        "speechRate",
                        "readAloud",
                    ],
                );
                if a["reminders"].is_array() {
                    settings["defaultReminders"] = a["reminders"].clone();
                }
                changes.push(json!({"action":"settings","settings":settings}));
            }
            "plan" => {
                ctx["day"] = a["from"].clone();
                ctx["to"] = a["to"].clone();
                changes.push(json!({"action":"plan","from":a["from"],"to":a["to"],"reorganize":a["reorganize"]==true}))
            }
            _ => bail!("Action non reconnue."),
        }
    }
    if changes.is_empty() {
        ctx["pending"] = Value::Null;
        return Ok(reads.join("\n\n"));
    }
    let id = platform::id();
    let mut cmd = json!({"op":"preview","requestId":id,"changes":changes,"revision":revision});
    let preview = match calendar::run(root, &cmd) {
        Ok(v) => v,
        Err(e) if e.to_string().starts_with("Conflit") => {
            let event = &cmd["changes"][0]["event"];
            let start = moment(s(event, "start")).map_err(|_| anyhow::anyhow!("{e}"))?;
            let end = moment(s(event, "end"))?;
            let free = read(
                root,
                &json!({"action":"free","minutes":(end-start).num_minutes(),"from":start.date().to_string()}),
                today,
            )?;
            let options = items(&free, "free")
                .iter()
                .filter(|v| s(v, "end") > iso(Local::now().naive_local()).as_str())
                .take(3)
                .map(line)
                .collect::<Vec<_>>();
            ctx["pending"] = Value::Null;
            return Ok(format!(
                "{e} Rien n’a été enregistré. {}",
                if options.is_empty() {
                    "Aucune autre plage assez longue ce jour-là.".into()
                } else {
                    format!(
                        "Créneaux disponibles selon tes horaires\n{}",
                        options.join("\n")
                    )
                }
            ));
        }
        Err(e) => return Err(e),
    };
    if let Some(first) = items(&preview, "changes")
        .first()
        .and_then(|c| s(&c["after"], "start").get(..10))
        && !acts.iter().any(|a| a["action"] == "plan")
    {
        ctx["day"] = json!(first);
        ctx["to"] = json!(first);
    }
    if items(&preview, "changes").is_empty() {
        ctx["pending"] = Value::Null;
        return Ok(describe(&preview));
    }
    if direct {
        cmd["op"] = json!("apply");
        return Ok(receipt(&calendar::run(root, &cmd)?, ctx));
    }
    let summary = describe(&preview);
    ctx["pending"] = json!({"id":id,"request":cmd,"summary":summary,"preview":preview});
    reads.push(format!("Voici ma proposition. Rien n’est encore enregistré.\n{summary}\nTu peux la corriger, confirmer ou refuser."));
    Ok(reads.join("\n\n"))
}

pub(super) fn describe(r: &Value) -> String {
    let mut lines = vec![];
    match items(r, "changes").len() {
        0 => lines.push("Je n’ai trouvé aucun changement à faire.".into()),
        1 => {}
        n if n > 12 => lines.push(format!(
            "{n} changements proposés. Ouvre le détail pour consulter la liste complète."
        )),
        n => lines.push(format!("{n} changements proposés.")),
    }
    for change in items(r, "changes").iter().take(12) {
        let before = &change["before"];
        let after = &change["after"];
        let text = if before.is_null() {
            format!("Ajouter · {}", line(after))
        } else if after.is_null() {
            format!("Retirer · {}", line(before))
        } else {
            format!("{} → {}", line(before), line(after))
        };
        lines.push(text);
    }
    for rest in items(r, "remaining").iter().take(10) {
        lines.push(format!(
            "À replacer · {} min · {}",
            rest["minutes"],
            s(rest, "reason")
        ));
    }
    lines.join("\n")
}
