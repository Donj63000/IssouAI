//! Je résous les références qui ont une seule interprétation locale avant
//! d'interroger le modèle. Une correction réutilise toujours le même brouillon.
use super::*;
use chrono::{Datelike, Duration, NaiveDateTime};
use regex::Regex;

fn number(word: &str) -> Option<i64> {
    match word {
        "cinq" => Some(5),
        "dix" => Some(10),
        "quinze" | "un quart d heure" => Some(15),
        "vingt" => Some(20),
        "trente" | "une demi heure" => Some(30),
        "une heure" => Some(60),
        n => n.parse().ok(),
    }
}
pub(super) fn notice(
    root: &Path,
    req: &Value,
    input: &str,
    st: &mut Value,
    diagnostic: bool,
) -> Result<Option<String>> {
    let re = Regex::new(
        r"^(?:rappelle (?:le )?moi|reporte(?: le rappel)?|décale le rappel)(?: (?:n |numéro )?(\d{1,2}))? (?:de |dans )(.+?)(?: (min|minutes?|heures?))?$",
    )?;
    let mut id = s(req, "alertId");
    let operation = if let Some(cap) = re.captures(input) {
        if let Some(index) = cap.get(1) {
            let i = index
                .as_str()
                .parse::<usize>()?
                .checked_sub(1)
                .context("Numéro de rappel invalide.")?;
            id = items(st, "alerts")
                .get(i)
                .and_then(Value::as_str)
                .context("Consulte d’abord les rappels pour choisir un numéro.")?;
        }
        if id.is_empty() {
            return Ok(None);
        }
        let minutes = number(&cap[2])
            .context("Indique le délai en minutes.")?
            .checked_mul(if cap.get(3).is_some_and(|m| m.as_str().starts_with('h')) {
                60
            } else {
                1
            })
            .context("Délai trop long.")?;
        json!({"op":"snooze","id":id,"minutes":minutes})
    } else if !id.is_empty()
        && matches!(
            input,
            "compris"
                | "arrête l alarme"
                | "arrête le rappel"
                | "marque le comme lu"
                | "acquitte le rappel"
        )
    {
        json!({"op":"ack","id":id})
    } else if !id.is_empty()
        && matches!(
            input,
            "où" | "où est ce"
                | "c est où"
                | "où est le rendez vous"
                | "quand"
                | "quel rendez vous"
                | "c est à quelle heure"
        )
    {
        let current = reminders::linked_item(root, id)?;
        st["refs"] = json!([tools::reference(&current["item"])]);
        st["revision"] = current["revision"].clone();
        return Ok(Some(tools::line(&current["item"])));
    } else {
        return Ok(None);
    };
    reminders::run(root, &operation, diagnostic)?;
    Ok(Some(if operation["op"] == "ack" {
        "Rappel marqué comme lu.".into()
    } else {
        format!(
            "Rappel reporté de {} min. L’événement garde son horaire.",
            operation["minutes"]
        )
    }))
}

fn one(a: Value) -> Option<Value> {
    Some(json!({"actions":[a]}))
}
fn clarify(message: &str) -> Option<Value> {
    one(json!({"action":"clarify","question":message}))
}

// Les formulations sans ambiguïté restent utilisables au démarrage ou si le
// modèle n'est pas installé. Je refuse toute phrase partiellement reconnue.
pub(super) fn simple(text: &str, today: NaiveDate) -> Result<Option<Value>> {
    let lower = text.trim().to_lowercase();
    let msg = normalized(text);
    if matches!(
        msg.as_str(),
        "mes tâches" | "qu est ce que je dois faire" | "que reste t il à faire" | "mes projets"
    ) {
        return Ok(one(json!({"action":"tasks"})));
    }
    if matches!(
        msg.as_str(),
        "historique" | "mes dernières modifications" | "montre moi l historique"
    ) {
        return Ok(one(json!({"action":"history"})));
    }
    let Some(day) = tools::explicit_day(&lower, today) else {
        return Ok(None);
    };
    let d = day.to_string();
    if Regex::new(r"^(?:j ai quoi|qu est ce que j ai|mon (?:programme|planning|agenda)|qu ai je|qu est ce que j ai de prévu|qu est ce qui est prévu|qu est ce qui m attend|quand suis je libre|mes disponibilités|suis je libre) (?:aujourd hui|demain|après demain|lundi|mardi|mercredi|jeudi|vendredi|samedi|dimanche)(?: après le (?:boulot|travail))?$")?.is_match(&msg){
        let action=if msg.contains("libre")||msg.contains("disponibilités"){"free"}else{"list"};
        return Ok(one(json!({"action":action,"from":d,"to":d,"afterWork":msg.contains("après le")})))
    }
    if let Some(cap)=Regex::new(r"(?i)^(?:ajoute|crée|note|programme) (?:un |le |la |mon |ma )?([^,;!?.\n]{1,90}?) (?:aujourd['’]hui|demain|après-demain|lundi|mardi|mercredi|jeudi|vendredi|samedi|dimanche) de ([0-2]?\d)\s*(?:h|:)\s*([0-5]\d)?\s*à\s*([0-2]?\d)\s*(?:h|:)\s*([0-5]\d)?\.?$")?.captures(text.trim()){
        let title=cap[1].trim();
        let subject=normalized(title);
        if subject.split_whitespace().any(|w|matches!(w,"et"|"pas"|"jamais"|"sans"|"si"|"sauf"|"peut"|"plutôt"|"avec"|"supprime"|"déplace"|"rappelle"|"annule")){return Ok(None)}
        let kind=match subject.as_str(){
            "sport"|"séance de sport"|"footing"|"gym"|"musculation"=>"flex",
            "travail"|"boulot"|"poste"=>"work",
            "repos"|"pause"|"sieste"=>"rest",
            _=>"fixed"
        };
        let at=|hour:usize,min:usize|format!("{d}T{:0>2}:{}",&cap[hour],cap.get(min).map_or("00",|v|v.as_str()));
        return Ok(one(json!({"action":"create","kind":kind,"title":title,"start":at(2,3),"end":at(4,5)})))
    }
    if let Some(cap)=Regex::new(r"(?i)^(?:supprime|retire|annule) (?:le |la |mon |ma )?(.{1,100}?) (?:aujourd['’]hui|demain|après-demain|lundi|mardi|mercredi|jeudi|vendredi|samedi|dimanche)\.?$")?.captures(text.trim()){
        return Ok(one(json!({"action":"delete","query":cap[1].trim(),"from":d,"to":d})))
    }
    Ok(None)
}

pub(super) fn interpret(text: &str, ctx: &Value, today: NaiveDate) -> Result<Option<Value>> {
    let msg = normalized(text);
    let monday = today - Duration::days(today.weekday().num_days_from_monday() as i64);
    // Un créneau silencieux n’éteint jamais toutes les sonneries de la journée.
    let lower = text.to_lowercase();
    if (msg.contains("pas avoir de rappels")||msg.contains("pas de rappel")||msg.contains("silence")||msg.contains("ne me dérange pas")||msg.contains("heures de tranquillité"))
        && let Some(cap)=Regex::new(r"(?:entre|de)\s+(\d{1,2})\s*(?:h|:)\s*(\d{2})?\s*(?:et|à)\s*(\d{1,2})\s*(?:h|:)\s*(\d{2})?\s*[.!]?$")?.captures(&lower) {
        if tools::explicit_day(&lower,today).is_some() || msg.contains("ce soir"){
            return Ok(clarify("Le réglage de tranquillité concerne tous les jours. Veux-tu un horaire permanent ?"))
        }
        let clock=|i:usize|format!("{:0>2}:{}",&cap[i],cap.get(i+1).map_or("00",|v|v.as_str()));
        return Ok(one(json!({"action":"settings","quiet":true,"quietStart":clock(1),"quietEnd":clock(3)})))
    }
    if let Some(cap)=Regex::new(r"combien (?:de temps|d heures) (?:je passe |ai je (?:passé |prévu )?|j ai (?:passé |prévu )?)?(?:pour |à |sur |au |en |de |du )?(?:le projet |le |la )?(.+?) (ce mois(?: ci)?|cette semaine|la semaine dernière|le mois dernier)$")?.captures(&msg){
        let (from,to)=match &cap[2]{
            "cette semaine"=>(monday,monday+Duration::days(6)),
            "la semaine dernière"=>(monday-Duration::days(7),monday-Duration::days(1)),
            period=>{
                let first=today.with_day(1).context("Date incorrecte.")?;
                let from=if period=="le mois dernier"{first.checked_sub_months(chrono::Months::new(1)).context("Mois hors limites.")?}else{first};
                (from,from.checked_add_months(chrono::Months::new(1)).context("Mois hors limites.")?-Duration::days(1))
            }
        };
        return Ok(one(json!({"action":"total","from":from.to_string(),"to":to.to_string(),"query":cap[1].trim()})))
    }
    match msg.as_str() {
        "mes rappels"
        | "montre mes rappels"
        | "mes notifications"
        | "quels rappels ai je reçus"
        | "lis mes rappels" => return Ok(one(json!({"action":"inbox"}))),
        "mes préférences"
        | "mes horaires habituels"
        | "montre mes réglages"
        | "quelles sont mes préférences" => return Ok(one(json!({"action":"preferences"}))),
        "organise ma semaine prochaine"
        | "organise la semaine prochaine"
        | "réorganise ma semaine"
        | "organise ma semaine"
        | "quand suis je libre cette semaine" => {
            let start = monday + Duration::days(if msg.ends_with("prochaine") { 7 } else { 0 });
            return Ok(one(
                json!({"action":if msg.starts_with("quand"){"free"}else{"plan"},"from":start.to_string(),"to":(start+Duration::days(6)).to_string(),"reorganize":msg.starts_with("réorganise")}),
            ));
        }
        "supprime mes rendez vous du mois"
        | "supprime tous mes rendez vous du mois"
        | "supprime mes rendez vous de ce mois" => {
            let from = today.with_day(1).unwrap();
            let to = from
                .checked_add_months(chrono::Months::new(1))
                .context("Mois hors limites.")?
                - Duration::days(1);
            return Ok(one(
                json!({"action":"removePeriod","from":from.to_string(),"to":to.to_string()}),
            ));
        }
        _ => {}
    }
    let refs = items(ctx, "refs");
    if let Some(cap)=Regex::new(r"^décale (le|la|ma séance de [\p{L} ]+) de (\d{1,4}|cinq|dix|quinze|vingt|trente) (?:min|minutes?)$")?.captures(&msg){
        if matches!(&cap[1],"le"|"la"){
            if refs.len()!=1{return Ok(clarify("Lequel de tes engagements veux-tu décaler ?"))}
            return Ok(one(json!({"action":"edit","index":1,"shift":number(&cap[2])})))
        }
        return Ok(one(json!({"action":"edit","query":cap[1].trim_start_matches("ma séance de "),"shift":number(&cap[2])})))
    }
    // Une demande « avant de partir » concerne le début du trajet.
    if (msg.contains("avant de partir") || msg.contains("avant le départ"))
        && !(ctx["pending"].is_object() && msg.starts_with("plutôt "))
    {
        let time = Regex::new(r"(?i)\bà\s*(\d{1,2})\s*(?:h|:)\s*(\d{2})?\b")?;
        let length = Regex::new(
            r"(?:il me faut|j ai besoin de|prévois|compte) (\d{1,3}|trente|vingt|quinze|dix|une demi heure|une heure)(?: minutes?| min)? (?:pour y aller|de trajet)",
        )?;
        let delay = Regex::new(
            r"(un quart d heure|une demi heure|\d{1,3}|dix|quinze|cinq|vingt|trente)(?: minutes?| min)? avant",
        )?;
        let Some(duration) = length.captures(&msg).and_then(|c| number(&c[1])) else {
            return Ok(clarify("Combien de temps te faut-il pour le trajet ?"));
        };
        let Some(lead) = delay.captures(&msg).and_then(|c| number(&c[1])) else {
            return Ok(clarify(
                "Combien de minutes avant le départ veux-tu le rappel ?",
            ));
        };
        let candidates = refs
            .iter()
            .enumerate()
            .filter(|(_, r)| r["kind"] == "fixed")
            .collect::<Vec<_>>();
        let &[(index, item)] = candidates.as_slice() else {
            return Ok(clarify("Pour quel rendez-vous dois-je prévoir le trajet ?"));
        };
        let mut start = NaiveDateTime::parse_from_str(s(item, "start"), "%Y-%m-%dT%H:%M")?;
        if let Some(m) = time.captures(text) {
            start = start
                .date()
                .and_hms_opt(
                    m[1].parse()?,
                    m.get(2).map_or("0", |n| n.as_str()).parse()?,
                    0,
                )
                .context("Heure de départ incorrecte.")?;
        } else if msg.contains("décal") {
            return Ok(clarify("À quelle heure est le rendez-vous maintenant ?"));
        }
        let at = start.format("%Y-%m-%dT%H:%M").to_string();
        let travel = json!({"action":"create","kind":"fixed","title":format!("Trajet · {}",s(item,"title")),
            "start":(start-Duration::minutes(duration)).format("%Y-%m-%dT%H:%M").to_string(),"end":at,
            "reminders":[{"type":if msg.contains("alarme"){"alarm"}else if msg.contains("notification"){"windows"}else{"bubble"},"minutes":lead}]});
        let mut actions = vec![];
        if at != s(item, "start") {
            actions.push(json!({"action":"edit","index":index+1,"start":at}))
        }
        actions.push(travel);
        return Ok(Some(json!({"actions":actions})));
    }
    if ctx["pending"].is_object() && msg.contains("rappel") && msg.contains("avant")
        && let Some(cap)=Regex::new(r" (un quart d heure|une demi heure|\d{1,3}|dix|quinze|cinq|vingt|trente)(?: minutes?| min)? avant$")?.captures(&msg){
        let candidates=items(&ctx["pending"]["request"],"changes").iter().enumerate().filter(|(_,c)|!items(&c["event"],"reminders").is_empty()).collect::<Vec<_>>();
        if let &[(idx,c)]=candidates.as_slice() && items(&c["event"],"reminders").len()==1{
            return Ok(one(json!({"action":"adjustDelay","index":idx,"minutes":number(&cap[1])})))
        }
        return Ok(clarify("Quel rappel veux-tu modifier ?"))
    }
    Ok(None)
}
