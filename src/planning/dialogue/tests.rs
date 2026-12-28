use super::*;
use crate::{
    planning::command,
    runtime::{Answer, Prompt},
};

struct Fake(String);

fn message(root: &Path, session: &Value, text: &str) -> Result<Value> {
    let req = json!({"op":"ask","thread":session["thread"],"token":session["token"],"proposal":session["pending"]["id"],"text":text});
    immediate(root, &req, true)?.context("La demande aurait lancé le moteur")
}

#[test]
fn rendez_vous_sans_duree_puis_reprise_et_validation_unique() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let session = command(root, &json!({"op":"open"}), true)?;
    let text = "demain à 11h j'ai tennis";
    sessions(
        root,
        &json!({"op":"draft","thread":session["thread"],"text":text}),
    )?;
    let question = message(root, &session, text)?;
    let reply = s(&question["turns"][0], "answer");
    assert!(
        reply.contains("tennis")
            && reply.contains("11 h 00")
            && reply.contains("combien de temps"),
        "{reply}"
    );
    assert_eq!(question["draft"], "");
    let tomorrow = Local::now().date_naive() + chrono::Duration::days(1);
    let read = || {
        calendar::run(
            root,
            &json!({"op":"list","from":tomorrow.to_string(),"to":tomorrow.to_string()}),
        )
    };
    let other = sessions(root, &json!({"op":"newThread"}))?;
    assert!(
        immediate(
            root,
            &json!({"op":"ask","thread":other["thread"],"text":"30 minutes"}),
            true
        )?
        .is_none()
    );
    let resumed = sessions(root, &json!({"op":"session","thread":session["thread"]}))?;
    let proposal = message(root, &resumed, "30 minutes")?;
    let event = &proposal["pending"]["preview"]["changes"][0]["after"];
    assert_eq!(event["start"], format!("{tomorrow}T11:00"));
    assert_eq!(event["end"], format!("{tomorrow}T11:30"));
    assert!(items(&read()?, "events").is_empty());
    message(root, &proposal, "Oui")?;
    assert!(message(root, &proposal, "Oui").is_err());
    let data = read()?;
    assert_eq!(items(&data, "events").len(), 1);
    assert_eq!(data["events"][0]["title"], "tennis");
    Ok(())
}

#[test]
fn duree_invalide_heure_de_fin_et_abandon_sans_annulation_globale() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let session = command(root, &json!({"op":"open"}), true)?;
    let saved = message(root, &session, "Ajoute Sport demain de 17 h à 18 h")?;
    let mut session = message(
        root,
        &saved,
        "J’ai rendez-vous chez le médecin demain à 13 h 15.",
    )?;
    for txt in ["0 minute", "oui", "jusqu’à 12h"] {
        session = message(root, &session, txt)?;
        assert!(session["pending"].is_null());
        assert!(s(items(&session, "turns").last().unwrap(), "answer").contains("13 h 15"));
    }
    let proposal = message(root, &session, "jusqu’à 14h30")?;
    let event = &proposal["pending"]["preview"]["changes"][0]["after"];
    assert_eq!(event["title"], "médecin");
    assert!(s(event, "end").ends_with("14:30"));
    let refused = message(root, &proposal, "non")?;
    let waiting = message(root, &refused, "Demain à 9h, j'ai un rendez-vous au garage")?;
    let cancelled = message(root, &waiting, "annule")?;
    assert!(cancelled["pending"].is_null());
    assert_eq!(calendar::run(root, &json!({"op":"list"}))?["revision"], 1);
    assert!(
        immediate(
            root,
            &json!({"thread":session["thread"],"token":cancelled["token"],"text":"30 minutes"}),
            true
        )?
        .is_none()
    );
    Ok(())
}

#[tokio::test]
async fn la_duree_complete_aussi_un_rendez_vous_transmis_par_le_modele() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let session = command(root, &json!({"op":"open"}), true)?;
    let response = say(
        root,
        &session,
        "Prévois le contrôle technique avec une alarme",
        json!([{
        "action":"create","title":"Contrôle technique","start":"2031-02-13T16:00",
        "reminders":[{"type":"alarm","minutes":20}]}]),
    )
    .await?;
    let proposal = message(root, &response, "une demi-heure")?;
    let event = &proposal["pending"]["preview"]["changes"][0]["after"];
    assert_eq!(event["end"], "2031-02-13T16:30");
    assert_eq!(event["reminders"][0]["minutes"], 20);
    Ok(())
}

#[test]
fn phrases_courantes_sans_moteur_et_contexte_a_jour() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let mut session = command(root, &json!({"op":"open"}), true)?;
    let today = Local::now().date_naive();
    let phrase = |session: &Value, txt: &str| {
        immediate(
            root,
            &json!({"op":"ask","thread":session["thread"],"token":session["token"],"text":txt,"proposal":session["pending"]["id"]}),
            true,
        )
    };
    assert!(phrase(&session, "Est-ce que tu peux ajouter un rendez-vous ?")?.is_none());
    session = phrase(&session, "Ajoute le dentiste demain de 14 h à 15 h")?.unwrap();
    assert!(session["pending"].is_null(), "{session}");
    let next = command(root, &json!({"op":"newThread"}), true)?;
    let facts = interpret::facts(root, &json!({}), "Et demain ?", today)?;
    assert!(facts.contains("dentiste"), "{facts}");
    session = phrase(&next, "J’ai quoi demain ?")?.unwrap();
    assert!(s(&session["turns"][0], "answer").contains("dentiste"));
    session = phrase(&session, "Supprime le dentiste demain")?.unwrap();
    assert!(session["pending"].is_object());
    session = phrase(&session, "Non")?.unwrap();
    session = phrase(&session, "Annule la dernière modification")?.unwrap();
    assert!(session["pending"].is_object());
    phrase(&session, "Je confirme")?.unwrap();
    assert!(!interpret::facts(root, &json!({}), "Et demain ?", today)?.contains("dentiste"));
    Ok(())
}
impl Brain for Fake {
    fn context(&self) -> u32 {
        4096
    }
    async fn generate(
        &self,
        p: &Prompt,
        _: &CancellationToken,
        _: impl FnMut(&str) + Send,
    ) -> Result<Answer> {
        assert!(p.schema.is_some());
        Ok(Answer {
            text: self.0.clone(),
            ..Default::default()
        })
    }
}
async fn say(root: &Path, session: &Value, phrase: &str, actions: Value) -> Result<Value> {
    let req = json!({"op":"ask","thread":session["thread"],"token":session["token"],"text":phrase});
    let fake = Fake(json!({"actions":actions}).to_string());
    ask(root, &req, &fake, &CancellationToken::new()).await
}
#[tokio::test]
async fn validation_explicite_limitee_a_un_apercu_et_a_un_fil() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let session = command(root, &json!({"op":"open"}), true)?;
    let mut add = json!({"action":"create","title":"Médecin","start":"2031-02-13T16:00","end":"2031-02-13T17:00",
        "reminders":[{"type":"bubble","minutes":40}]});
    let first = say(root, &session, "Propose le médecin", json!([add])).await?;
    ensure!(first["pending"].is_object(), "{first}");
    add["reminders"][0]["minutes"] = json!(45);
    let next = say(
        root,
        &first,
        "Plutôt quinze minutes avant de partir",
        json!([add]),
    )
    .await?;
    let mut approve =
        json!({"op":"confirm","thread":session["thread"],"proposal":first["pending"]["id"]});
    assert!(command(root, &approve, true).is_err());
    let list = json!({"op":"list","from":"2031-02-13","to":"2031-02-13"});
    assert_eq!(command(root, &list, true)?["events"], json!([]));
    approve["proposal"] = next["pending"]["id"].clone();
    let accepted = command(root, &approve, true)?;
    assert!(accepted["pending"].is_null());
    assert!(command(root, &approve, true).is_err());
    let new = command(root, &json!({"op":"newThread"}), true)?;
    let other = say(
        root,
        &new,
        "Mes rendez-vous jeudi",
        json!([{"action":"list","from":"2031-02-13","to":"2031-02-13"}]),
    )
    .await?;
    assert!(
        s(&other["turns"][0], "answer").contains("15 h 15"),
        "{other}"
    );
    command(
        root,
        &json!({"op":"deleteThread","thread":session["thread"]}),
        true,
    )?;
    assert_eq!(items(&command(root, &list, true)?, "events").len(), 1);
    Ok(())
}

#[tokio::test]
async fn commandes_non_fiables_et_confirmation_vocale() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let session = command(root, &json!({"op":"open"}), true)?;
    assert!(
        say(root, &session, "Essai", json!([{"action":"confirm"}]))
            .await
            .is_err()
    );
    let created = say(
        root,
        &session,
        "Prépare une tâche",
        json!([{"action":"task","title":"DONJ","minutes":120}]),
    )
    .await?;
    let mut req = json!({"op":"ask","thread":session["thread"],"token":created["token"],"text":"Oui, applique ces changements."});
    assert!(immediate(root, &req, true).is_err());
    req["proposal"] = created["pending"]["id"].clone();
    req["text"] = json!("Oui, mais plutôt trois heures");
    assert!(immediate(root, &req, true)?.is_none());
    req["text"] = json!("Oui, applique ces changements.");
    sessions(
        root,
        &json!({"op":"draft","thread":session["thread"],"text":"  Oui, applique ces changements.  "}),
    )?;
    let response = immediate(root, &req, true)?.unwrap();
    assert_eq!(response["turns"][1]["input"], req["text"]);
    assert_eq!(command(root, &json!({"op":"open"}), true)?["draft"], "");
    assert!(immediate(root, &req, true).is_err());
    assert_eq!(
        items(&command(root, &json!({"op":"list"}), true)?, "tasks").len(),
        1
    );
    Ok(())
}

#[tokio::test]
async fn une_condition_ou_un_titre_partiel_exige_un_apercu() -> Result<()> {
    let tomorrow = Local::now().date_naive() + chrono::Duration::days(1);
    for text in [
        "Ajoute Sport demain de 14 h à 15 h sauf en cas de pluie",
        "Ajoute Sport collectif demain de 14 h à 15 h",
        "Ajoute Sport demain de 14 h à 15 h avec une alarme",
    ] {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let session = command(root, &json!({"op":"open"}), true)?;
        let generated = json!([{"action":"create","title":"Sport","kind":"flex",
            "start":format!("{tomorrow}T14:00"),"end":format!("{tomorrow}T15:00")}]);
        let response = say(root, &session, text, generated).await?;
        assert!(response["pending"].is_object(), "{text} · {response}");
        assert_eq!(calendar::run(root, &json!({"op":"list"}))?["revision"], 0);
    }
    Ok(())
}

#[test]
fn un_oui_au_rappel_ne_confirme_pas_une_suppression() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let session = command(root, &json!({"op":"open"}), true)?;
    let mut req =
        json!({"op":"ask","thread":session["thread"],"text":"Ajoute Sport demain de 14 h à 15 h"});
    let created = immediate(root, &req, true)?.unwrap();
    req["token"] = created["token"].clone();
    req["text"] = json!("Supprime Sport demain");
    let deletion = immediate(root, &req, true)?.unwrap();
    req["token"] = deletion["token"].clone();
    req["proposal"] = deletion["pending"]["id"].clone();
    req["alertId"] = json!("rappel-distinct");
    req["text"] = json!("Oui");
    assert!(immediate(root, &req, true)?.is_none());
    assert_eq!(calendar::run(root, &json!({"op":"list"}))?["revision"], 1);
    Ok(())
}

#[test]
fn disponibilites_apres_le_travail_et_annulation_ciblee() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let session = command(root, &json!({"op":"open"}), true)?;
    let tomorrow = Local::now().date_naive() + chrono::Duration::days(1);
    command(
        root,
        &json!({"op":"apply","requestId":platform::id(),"revision":0,"changes":[
            {"action":"settings","settings":{"days":[1,2,3,4,5,6,7],"dayStart":"08:00","dayEnd":"20:00"}},
            {"action":"save","event":{"kind":"work","title":"Poste","start":format!("{tomorrow}T11:00"),"end":format!("{tomorrow}T16:00")}}
        ]}),
        true,
    )?;
    let response=immediate(root,&json!({"op":"ask","thread":session["thread"],"text":"Quand suis-je libre demain après le travail ?"}),true)?.unwrap();
    let answer = s(&response["turns"][0], "answer");
    assert!(
        answer.contains("16 h 00") && !answer.contains("08 h 00"),
        "{answer}"
    );
    let req = json!({"op":"ask","thread":session["thread"],"token":response["token"],"text":"Annule la dernière réorganisation"});
    assert!(
        immediate(root, &req, true)
            .unwrap_err()
            .to_string()
            .contains("réorganisation")
    );
    let planning_id = platform::id();
    command(
        root,
        &json!({"op":"apply","requestId":planning_id,"revision":1,"changes":[
            {"action":"task","task":{"title":"Dossier","minutes":60}},
            {"action":"plan","from":tomorrow.to_string(),"to":tomorrow.to_string()}
        ]}),
        true,
    )?;
    command(
        root,
        &json!({"op":"apply","requestId":platform::id(),"revision":2,
        "changes":[{"action":"settings","settings":{"volume":23}}]}),
        true,
    )?;
    let undo = immediate(root, &req, true)?.unwrap();
    assert_eq!(undo["pending"]["request"]["id"], planning_id);
    sessions(
        root,
        &json!({"op":"confirm","thread":session["thread"],"proposal":undo["pending"]["id"]}),
    )?;
    let data = calendar::run(
        root,
        &json!({"op":"list","from":tomorrow.to_string(),"to":tomorrow.to_string()}),
    )?;
    assert_eq!(data["settings"]["volume"], 23);
    assert_eq!(items(&data, "events").len(), 1);
    assert!(items(&data, "tasks").is_empty());
    Ok(())
}

#[tokio::test]
async fn commande_simple_et_decalage_sans_perdre_la_cible() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let session = command(root, &json!({"op":"open"}), true)?;
    let day = (Local::now().date_naive() + chrono::Duration::days(1)).to_string();
    let event = json!({"action":"create","title":"Sport","kind":"flex","start":format!("{day}T14:00"),"end":format!("{day}T15:00")});
    let created = say(
        root,
        &session,
        "Ajoute sport demain de 14 h à 15 h",
        json!([event]),
    )
    .await?;
    assert!(created["pending"].is_null(), "{created}");
    let other = say(
        root,
        &created,
        "Décale-le de 30 minutes",
        json!([{"action":"edit","index":1,"shift":30}]),
    )
    .await?;
    let data = command(root, &json!({"op":"list","from":day,"to":day}), true)?;
    assert_eq!(
        data["events"][0]["start"],
        json!(format!("{day}T14:30")),
        "{other}"
    );
    let removed = say(
        root,
        &other,
        "Supprime le sport",
        json!([{"action":"delete","query":"Sport","from":day.to_string()}]),
    )
    .await?;
    assert!(removed["pending"].is_object());
    assert_eq!(
        command(root, &json!({"op":"list"}), true)?["events"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    Ok(())
}

#[tokio::test]
#[ignore = "Nécessite le moteur Qwen local et les poids 9B"]
async fn qualification_planning_9b() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let token = CancellationToken::new();
    let mut engine = crate::runtime::Engine::default();
    let path = crate::model::discover()?.for_model(crate::model::Model::Small);
    let cpu = std::env::var_os("ISSOU_TEST_PLANNING_CPU").is_some();
    let brain = engine
        .ready(
            &path,
            4096,
            cpu,
            &token,
            std::sync::Arc::new(|status| println!("{status:?}")),
        )
        .await?;
    let mut session = command(root, &json!({"op":"open"}), true)?;
    // Je force ici le passage par Qwen même pour une phrase que le raccourci
    // local traite habituellement sans démarrer le modèle.
    let incomplete = ask(
        root,
        &json!({"text":"demain à 11h j'ai tennis","thread":session["thread"]}),
        brain,
        &token,
    )
    .await?;
    let question = s(&incomplete["turns"][0], "answer");
    println!("Réponse à une demande incomplète · {question}");
    ensure!(
        question.contains('?')
            && incomplete["pending"].is_null()
            && calendar::run(root, &json!({"op":"list"}))?["revision"] == 0,
        "Demande de précision incorrecte. {incomplete}"
    );
    session = command(root, &json!({"op":"newThread"}), true)?;
    for text in [
        "Ajoute Sport demain de 14 h à 15 h",
        "J’ai quoi demain ?",
        "Décale-le de 30 minutes",
        "Supprime Sport demain",
    ] {
        session = ask(
            root,
            &json!({"text":text,"thread":session["thread"]}),
            brain,
            &token,
        )
        .await?;
        println!(
            "{text} : {}",
            session["turns"].as_array().unwrap().last().unwrap()["answer"]
        );
        if text.starts_with("Supprime") {
            ensure!(session["pending"].is_object(), "Suppression non proposée");
        } else {
            ensure!(session["pending"].is_null(), "Action simple non appliquée");
        }
    }
    let data = command(root, &json!({"op":"list"}), true)?;
    ensure!(
        items(&data, "events").len() == 1 && s(&data["events"][0], "start").ends_with("14:30"),
        "{data}"
    );
    // Dans un nouveau fil, le modèle doit retrouver la séance déplacée par sa
    // date et son titre. Aucun identifiant ne lui est transmis.
    let session = command(root, &json!({"op":"newThread"}), true)?;
    let reminder=ask(root,&json!({"thread":session["thread"],"text":"Rajoute une alarme vingt minutes avant le sport demain."}),brain,&token).await?;
    let pending = &reminder["pending"];
    let updated = &pending["preview"]["changes"][0]["after"];
    ensure!(
        updated["id"] == data["events"][0]["id"]
            && updated["reminders"][0]["type"] == "alarm"
            && updated["reminders"][0]["minutes"] == 20,
        "Aperçu de l’alarme incorrect. {reminder}"
    );
    command(
        root,
        &json!({"op":"confirm","thread":session["thread"],"proposal":pending["id"]}),
        true,
    )?;
    let updated = command(root, &json!({"op":"list"}), true)?;
    ensure!(
        updated["events"][0]["reminders"][0]["minutes"] == 20
            && items(&updated, "events").len() == 1,
        "Rappel non appliqué"
    );
    let session = command(root, &json!({"op":"newThread"}), true)?;
    let project=ask(root,&json!({"thread":session["thread"],"text":"J’ai besoin de deux heures pour DONJ, place ça la semaine prochaine."}),brain,&token).await?;
    let changes = items(&project["pending"]["preview"], "changes");
    ensure!(
        changes.iter().any(|c| c["after"]["minutes"] == 120
            && s(&c["after"], "title").to_uppercase().contains("DONJ")),
        "Proposition de travail incorrecte. {project}"
    );
    ensure!(
        changes.iter().any(|c| c["after"]["kind"] == "task"),
        "La proposition ne réserve pas de temps. {project}"
    );
    ensure!(
        items(&command(root, &json!({"op":"list"}), true)?, "tasks").is_empty(),
        "Répartition sans accord."
    );
    Ok(())
}

#[tokio::test]
async fn horaires_silencieux_total_filtre_et_delai_exclusif() -> Result<()> {
    let d = tempfile::tempdir()?;
    let root = d.path();
    let today = NaiveDate::from_ymd_opt(2026, 12, 27).unwrap();
    let q = followup::interpret(
        "Je préférerais ne pas avoir de rappels entre 20 h et 8 h",
        &json!({}),
        today,
    )?
    .unwrap();
    assert_eq!(
        q["actions"][0],
        json!({"action":"settings","quiet":true,"quietStart":"20:00","quietEnd":"08:00"})
    );
    let total = followup::interpret(
        "Est-ce que tu peux me dire combien de temps je passe au sport ce mois-ci ?",
        &json!({}),
        today,
    )?
    .unwrap();
    assert_eq!(
        total["actions"][0],
        json!({"action":"total","from":"2026-12-01","to":"2026-12-31","query":"sport"})
    );
    let raw=Fake(json!({"actions":[{"action":"task","title":"Atelier","minutes":180},{"action":"plan","from":"2026-12-28","to":"2027-01-01"}]}).to_string());
    let decoded = interpret::decode(
        &raw,
        "Trois heures sur le projet Atelier avant vendredi",
        &json!({}),
        "",
        today,
        &CancellationToken::new(),
    )
    .await?;
    assert_eq!(decoded["actions"][0]["project"], "Atelier");
    assert_eq!(decoded["actions"][0]["due"], "2026-12-31");
    assert_eq!(decoded["actions"][1]["to"], "2026-12-31");
    let open = command(root, &json!({"op":"open"}), true)?;
    let proposal = say(root, &open, "Pas de rappels de 20 h à 8 h", json!([])).await?;
    let settings = &proposal["pending"]["preview"]["changes"][0]["after"]["settings"];
    assert_eq!(settings["quietStart"], "20:00");
    assert_eq!(settings["sound"], true);
    assert_eq!(
        command(root, &json!({"op":"list"}), true)?["settings"]["quietStart"],
        "22:00"
    );
    Ok(())
}

#[tokio::test]
async fn medecin_trajet_correction_puis_confirmation_apres_reouverture() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let session = command(root, &json!({"op":"open"}), true)?;
    let mut changes = vec![];
    for (title, kind, start, end) in [
        ("Travail", "work", "05:00", "13:00"),
        ("Repos", "rest", "13:00", "14:00"),
        ("Médecin", "fixed", "15:00", "16:00"),
    ] {
        changes.push(json!({"action":"save","event":{"title":title,"kind":kind,"start":format!("2031-02-13T{start}"),"end":format!("2031-02-13T{end}")}}))
    }
    command(
        root,
        &json!({"op":"apply","changes":changes,"revision":0,"requestId":"initial"}),
        true,
    )?;
    let read = json!([{"action":"list","from":"2031-02-13"}]);
    let question = say(root, &session, "J’ai quoi jeudi après le boulot ?", read).await?;
    let travel=say(root,&question,"Il m’a décalé à 16 h. Il me faut 30 minutes pour y aller. Préviens-moi dix minutes avant de partir.",json!([])).await?;
    assert!(
        s(&travel["pending"], "summary").contains("15 h 20"),
        "{travel}"
    );
    let updated = say(
        root,
        &travel,
        "Mets plutôt le rappel un quart d’heure avant.",
        json!([]),
    )
    .await?;
    assert!(
        s(&updated["pending"], "summary").contains("15 h 15"),
        "{updated}"
    );
    let old = json!({"op":"confirm","thread":session["thread"],"proposal":travel["pending"]["id"]});
    assert!(command(root, &old, true).is_err());
    let opened = command(root, &json!({"op":"open"}), true)?;
    let yes = json!({"op":"ask","text":"Oui, applique ces changements.","thread":opened["thread"],"proposal":opened["pending"]["id"],"token":opened["token"]});
    let confirmed = immediate(root, &yes, true)?.unwrap();
    assert!(confirmed["pending"].is_null());
    assert!(immediate(root, &yes, true).is_err());
    let current = command(
        root,
        &json!({"op":"list","from":"2031-02-13","to":"2031-02-13"}),
        true,
    )?;
    let events = items(&current, "events");
    assert_eq!(events.len(), 4);
    assert_eq!(events[1]["end"], "2031-02-13T14:00");
    assert_eq!(events[2]["start"], "2031-02-13T15:30");
    assert_eq!(events[2]["reminders"][0]["minutes"], 15);
    assert_eq!(events[3]["start"], "2031-02-13T16:00");
    assert_eq!(events[3]["end"], "2031-02-13T17:00");
    Ok(())
}
#[tokio::test]
async fn lectures_et_conflits_ne_valident_pas_les_ordres_du_modele() -> Result<()> {
    let d = tempfile::tempdir()?;
    let root = d.path();
    let session = command(root, &json!({"op":"open"}), true)?;
    let day = Local::now().date_naive() + chrono::Duration::days(1);
    let create = json!([{"action":"create","title":"Sport","kind":"flex","start":format!("{day}T14:00"),"end":format!("{day}T15:00")}]);
    let initial = say(
        root,
        &session,
        "Ajoute Sport demain de 14 h à 15 h",
        create.clone(),
    )
    .await?;
    let fail = say(root, &initial, "Ajoute Sport demain de 14 h à 15 h", create).await?;
    assert!(s(&fail["turns"][1], "answer").contains("Conflit"));
    let pending = say(
        root,
        &fail,
        "Et le sport ?",
        json!([{"action":"delete","query":"Sport","from":day.to_string()}]),
    )
    .await?;
    assert!(pending["pending"].is_object());
    let read = say(root, &pending, "Mes préférences", json!([])).await?;
    assert!(read["pending"].is_null());
    let list = command(root, &json!({"op":"list"}), true)?;
    assert_eq!(items(&list, "events").len(), 1);
    Ok(())
}
