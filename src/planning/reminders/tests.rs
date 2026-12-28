use super::*;
use tempfile::tempdir;

fn snapshot() -> Value {
    json!({"op":"tick","events":[{"id":"rdv","title":"Médecin","occurrence":"2027-01-07",
        "start":"2027-01-07T15:00","end":"2027-01-07T16:00","reminders":[
            {"type":"windows","minutes":0,"time":"18:00"},
            {"type":"bubble","minutes":30},
            {"type":"alarm","minutes":0}
        ]}],"tasks":[],"settings":{"morning":"","evening":"","private":true,"windows":true}})
}
fn at(hm: &str) -> Moment {
    parse(&format!("2027-01-07T{hm}")).unwrap()
}
fn cards(data: &Value) -> &[Value] {
    data["alerts"].as_array().unwrap()
}

#[test]
fn la_reponse_au_rappel_relit_l_exception_exacte_et_refuse_un_lien_perime() -> Result<()> {
    let tmp = tempdir()?;
    let root = tmp.path();
    let apply = |rev: u32, change: Value| {
        crate::planning::calendar::run(
            root,
            &json!({
                "op":"apply","revision":rev,"requestId":format!("lien{rev}"),"changes":[change]
            }),
        )
    };
    let day = |date: &str| {
        crate::planning::calendar::run(
            root,
            &json!({
                "op":"list","from":date,"to":date
            }),
        )
    };
    apply(
        0,
        json!({"action":"save","event":{
            "title":"Rendez-vous","kind":"fixed","start":"2026-12-30T15:00","end":"2026-12-30T16:00",
            "repeat":"weekly","until":"2027-01-13","reminders":[{"type":"bubble","minutes":30}]
        }}),
    )?;
    let mut event = day("2027-01-06")?["events"][0].clone();
    event["start"] = json!("2027-01-07T15:00");
    event["end"] = json!("2027-01-07T16:00");
    apply(1, json!({"action":"save","scope":"one","event":event}))?;
    let mut db = open(root)?;
    let receipt = collect(&mut db, &day("2027-01-07")?, at("14:30"), false)?
        .visible
        .remove(0);
    let id = text(&receipt, "id");
    assert!(linked_item(root, "inconnu").is_err());
    assert!(linked_item(root, "112233445566778899aabbcc").is_err());
    update(
        &mut db,
        &json!({"op":"snooze","id":id,"minutes":10}),
        at("14:30"),
        false,
    )?;
    assert!(linked_item(root, id).is_err());
    collect(&mut db, &day("2027-01-07")?, at("14:40"), false)?;
    event["location"] = json!("Nouvelle salle");
    apply(2, json!({"action":"save","scope":"one","event":event}))?;
    let selection = linked_item(root, id)?;
    assert_eq!(selection["alert"]["at"], "2027-01-07T14:40");
    assert_eq!(selection["revision"], 3);
    assert_eq!(selection["item"]["location"], "Nouvelle salle");
    assert_eq!(selection["item"]["occurrence"], "2027-01-06");
    assert_eq!(selection["item"]["start"], "2027-01-07T15:00");
    apply(
        3,
        json!({"action":"delete","id":event["id"],"scope":"one","occurrence":"2027-01-06"}),
    )?;
    assert!(linked_item(root, id).is_err());
    Ok(())
}

#[test]
fn le_lien_d_une_tache_ne_survit_pas_a_sa_cloture() -> Result<()> {
    let tmp = tempdir()?;
    let root = tmp.path();
    let apply = |rev: u32, task: Value| {
        crate::planning::calendar::run(
            root,
            &json!({
                "op":"apply","revision":rev,"requestId":format!("tache{rev}"),
                "changes":[{"action":"task","task":task}]
            }),
        )
    };
    apply(
        0,
        json!({"title":"Envoi","due":"2027-01-07","minutes":60,
        "reminders":[{"type":"alarm","minutes":15}]}),
    )?;
    let data = crate::planning::calendar::run(
        root,
        &json!({
            "op":"list","from":"2027-01-07","to":"2027-01-07"
        }),
    )?;
    let receipt = collect(&mut open(root)?, &data, at("19:45"), false)?
        .visible
        .remove(0);
    let id = text(&receipt, "id");
    let mut task = linked_item(root, id)?["item"].clone();
    assert_eq!(task["id"], receipt["taskId"]);
    assert_eq!(task["title"], "Envoi");
    task["done"] = json!(true);
    apply(1, task)?;
    assert!(linked_item(root, id).is_err());
    Ok(())
}

#[test]
fn les_trois_canaux_sont_independants_sans_repetition_apres_reouverture() -> Result<()> {
    let tmp = tempdir()?;
    let mut db = open(tmp.path())?;
    let req = snapshot();
    let eve = at("18:00") - Duration::days(1);
    let batch = collect(&mut db, &req, eve, false)?;
    assert_eq!(batch.visible.len(), 1);
    assert_eq!(batch.visible[0]["type"], "windows");
    assert_eq!(batch.next, Some(at("14:30")));
    assert!(cards(&tick(&mut db, &req, at("14:29"), false, false)?).is_empty());
    let two = tick(&mut db, &req, at("14:30"), false, false)?;
    assert_eq!(cards(&two)[0]["type"], "bubble");
    drop(db);
    let mut db = open(tmp.path())?;
    assert!(cards(&tick(&mut db, &req, at("14:30"), false, false)?).is_empty());
    let three = tick(&mut db, &req, at("15:00"), false, false)?;
    assert_eq!(cards(&three)[0]["type"], "alarm");
    assert_eq!(
        cards(&run(tmp.path(), &json!({"op":"inbox"}), true)?).len(),
        3
    );
    let after = run(
        tmp.path(),
        &json!({"op":"ack","id":cards(&three)[0]["id"]}),
        true,
    )?;
    assert_eq!(cards(&after)[0]["read"], true);
    Ok(())
}

#[test]
fn un_report_ne_deplace_pas_le_rendez_vous_et_ne_se_rejoue_pas() -> Result<()> {
    let tmp = tempdir()?;
    let mut db = open(tmp.path())?;
    let req = snapshot();
    let first = collect(&mut db, &req, at("14:30"), false)?
        .visible
        .remove(0);
    let snooze = json!({"op":"snooze","id":first["id"],"minutes":10});
    let after = update(&mut db, &snooze, at("14:30"), false)?;
    assert_eq!(after["snoozedUntil"], "2027-01-07T14:40");
    assert!(cards(&after).is_empty());
    assert!(update(&mut db, &snooze, at("14:31"), false).is_err());
    let waiting = collect(&mut db, &req, at("14:35"), false)?;
    assert!(waiting.visible.is_empty());
    assert_eq!(waiting.dismiss, vec![text(&first, "id")]);
    assert_eq!(waiting.next, Some(at("14:40")));
    let reported = collect(&mut db, &req, at("14:40"), false)?
        .visible
        .remove(0);
    assert_eq!(reported["start"], "2027-01-07T15:00");
    assert_eq!(reported["id"], first["id"]);
    assert!(
        collect(&mut db, &req, at("14:40"), false)?
            .visible
            .is_empty()
    );
    Ok(())
}

#[test]
fn report_de_minuit_persistant_ne_sonne_pas_une_minute_trop_tot() -> Result<()> {
    let tmp = tempdir()?;
    let mut req = snapshot();
    req["settings"]["quiet"] = json!(false);
    req["events"][0]["start"] = json!("2027-01-07T23:59");
    req["events"][0]["end"] = json!("2027-01-08T00:15");
    req["events"][0]["reminders"] = json!([{"type":"alarm","minutes":0}]);
    let clicked = at("23:59") + Duration::seconds(59);
    let expected = clicked + Duration::minutes(1);
    let id = {
        let mut db = open(tmp.path())?;
        let first = collect(&mut db, &req, clicked, false)?.visible.remove(0);
        let id = text(&first, "id").to_owned();
        set(&db, "open", &id)?;
        update(
            &mut db,
            &json!({"op":"snooze","id":id,"minutes":1}),
            clicked,
            false,
        )?;
        id
    };
    let mut reopened = open(tmp.path())?;
    let early = collect(&mut reopened, &req, expected - Duration::seconds(1), false)?;
    assert!(early.visible.is_empty());
    assert!(early.open_id.is_empty());
    assert_eq!(early.next, Some(expected));
    assert_eq!(precise(early.next.unwrap()), "2027-01-08T00:00:59");
    let due = collect(&mut reopened, &req, expected, true)?;
    assert_eq!(due.visible.len(), 1);
    assert_eq!(due.visible[0]["id"], id);
    assert_eq!(due.visible[0]["at"], "2027-01-08T00:00");
    assert!(
        collect(&mut reopened, &req, expected, false)?
            .visible
            .is_empty()
    );
    Ok(())
}

#[test]
fn un_report_deja_enregistre_a_la_minute_reste_lisible() -> Result<()> {
    let tmp = tempdir()?;
    let mut db = open(tmp.path())?;
    let req = snapshot();
    let card = collect(&mut db, &req, at("14:30"), false)?
        .visible
        .remove(0);
    db.execute(
        "UPDATE notices SET at='2027-01-07T14:37',pending=1 WHERE id=?1",
        [text(&card, "id")],
    )?;
    let wait = collect(&mut db, &req, at("14:36"), false)?;
    assert_eq!(wait.next, Some(at("14:37")));
    assert!(wait.visible.is_empty());
    let due = collect(&mut db, &req, at("14:37"), false)?;
    assert_eq!(due.visible[0]["id"], card["id"]);
    assert_eq!(due.visible[0]["snoozed"], true);
    Ok(())
}

#[test]
fn un_clic_sur_un_rappel_supprime_avant_ouverture_est_ignore() -> Result<()> {
    let tmp = tempdir()?;
    let mut req = snapshot();
    let mut db = open(tmp.path())?;
    let card = collect(&mut db, &req, at("14:30"), false)?
        .visible
        .remove(0);
    set(&db, "open", text(&card, "id"))?;
    req["events"] = json!([]);
    let result = tick(&mut db, &req, at("14:30"), false, false)?;
    assert!(result["openId"].is_null());
    assert_eq!(result["dismiss"], json!([card["id"]]));
    assert!(cards(&inbox(&db)?).is_empty());
    Ok(())
}

#[test]
fn un_rappel_silencieux_signale_le_changement_du_centre_une_seule_fois() -> Result<()> {
    let tmp = tempdir()?;
    let mut req = snapshot();
    req["settings"]["quietStart"] = json!("14:00");
    req["settings"]["quietEnd"] = json!("15:00");
    let mut db = open(tmp.path())?;
    let now = at("14:30") + Duration::seconds(49);
    let first = tick(&mut db, &req, now, false, false)?;
    assert_eq!(first["inboxChanged"], true);
    assert!(cards(&first).is_empty());
    assert_eq!(cards(&inbox(&db)?).len(), 1);
    let second = tick(&mut db, &req, now + Duration::seconds(5), false, false)?;
    assert_eq!(second["inboxChanged"], false);
    assert!(cards(&second).is_empty());
    Ok(())
}

#[test]
fn delai_reel_et_heure_civile_de_la_veille() -> Result<()> {
    for day in ["2027-03-28", "2027-10-31"] {
        let start = parse(&format!("{day}T15:00"))?;
        let before = deadline(start, &json!({"minutes":1440}))?;
        let instant = |value| Local.from_local_datetime(&value).earliest().unwrap();
        assert_eq!(instant(start) - instant(before), Duration::hours(24));
        let eve = deadline(start, &json!({"time":"18:00","minutes":0}))?;
        assert_eq!(eve.date(), start.date().pred_opt().unwrap());
        assert_eq!(eve.time(), time("18:00")?);
    }
    Ok(())
}

#[test]
fn supprimer_ou_reprogrammer_une_occurrence_revoque_son_ancien_report() -> Result<()> {
    for remove in [false, true] {
        let tmp = tempdir()?;
        let mut db = open(tmp.path())?;
        let mut req = snapshot();
        let first = collect(&mut db, &req, at("14:30"), false)?
            .visible
            .remove(0);
        update(
            &mut db,
            &json!({"op":"snooze","id":first["id"],"minutes":10}),
            at("14:30"),
            false,
        )?;
        if remove {
            req["events"] = json!([]);
        } else {
            req["events"][0]["start"] = json!("2027-01-07T16:00");
        }
        let next = collect(&mut db, &req, at("14:40"), false)?;
        assert!(next.visible.is_empty());
        assert_eq!(next.dismiss.len(), 1);
        assert_eq!(next.next, (!remove).then(|| at("15:30")));
        assert!(cards(&inbox(&db)?).is_empty());
    }
    Ok(())
}

#[test]
fn une_seule_synthese_des_rappels_manques_apres_une_interruption() -> Result<()> {
    let tmp = tempdir()?;
    let mut db = open(tmp.path())?;
    let req = snapshot();
    collect(&mut db, &req, at("14:20"), false)?;
    let late = collect(&mut db, &req, at("15:25"), false)?;
    assert_eq!(late.visible.len(), 1);
    assert_eq!(late.visible[0]["missed"], true);
    assert!(text(&late.visible[0], "message").starts_with('2'));
    assert!(
        collect(&mut db, &req, at("15:26"), false)?
            .visible
            .is_empty()
    );
    assert_eq!(cards(&inbox(&db)?).len(), 3);
    update(
        &mut db,
        &json!({"op":"snooze","id":late.visible[0]["id"],"minutes":3}),
        at("15:26"),
        false,
    )?;
    let retry = collect(&mut db, &req, at("15:29"), false)?;
    assert_eq!(retry.visible.len(), 1);
    assert_eq!(retry.visible[0]["id"], late.visible[0]["id"]);
    assert_eq!(retry.visible[0]["snoozed"], true);
    Ok(())
}

#[test]
fn relais_desactive_aucun_rattrapage_windows_de_bulles_et_alarmes() -> Result<()> {
    let tmp = tempdir()?;
    let mut db = open(tmp.path())?;
    let mut req = snapshot();
    req["settings"]["fallback"] = json!(false);
    let waiting = collect(&mut db, &req, at("14:20"), false)?;
    assert_eq!(waiting.next, None);
    let late = collect(&mut db, &req, at("15:25"), true)?;
    assert!(late.visible.is_empty());
    assert_eq!(cards(&inbox(&db)?).len(), 2);
    Ok(())
}

#[test]
fn une_tache_terminee_ou_deja_reservee_n_emet_pas_deux_fois_son_echeance() -> Result<()> {
    let tmp = tempdir()?;
    let mut db = open(tmp.path())?;
    let mut req = snapshot();
    req["events"] = json!([]);
    req["tasks"] = json!([
        {"id":"a","title":"Devis","due":"2027-01-07","reminders":[{"type":"bubble","minutes":15}]},
        {"id":"b","title":"Fait","due":"2027-01-07","done":true,"reminders":[{"type":"alarm","minutes":15}]},
        {"id":"c","title":"Prévu","due":"2027-01-07","reservedMinutes":60,"reminders":[{"type":"windows","minutes":15}]}
    ]);
    let batch = collect(&mut db, &req, at("19:45"), false)?;
    assert_eq!(batch.visible.len(), 1);
    assert_eq!(batch.visible[0]["taskId"], "a");
    req["tasks"][0]["done"] = json!(true);
    let refresh = tick(&mut db, &req, at("19:45"), false, false)?;
    assert_eq!(refresh["dismiss"], json!([batch.visible[0]["id"]]));
    assert!(cards(&inbox(&db)?).is_empty());
    Ok(())
}

#[test]
fn horaires_silencieux_et_relais_desactivable() -> Result<()> {
    let tmp = tempdir()?;
    let mut db = open(tmp.path())?;
    let mut req = snapshot();
    assert!(quiet(&req["settings"], time("23:00")?));
    assert!(quiet(&req["settings"], time("06:59")?));
    assert!(!quiet(&req["settings"], time("07:00")?));
    req["settings"]["quietStart"] = json!("14:00");
    req["settings"]["quietEnd"] = json!("15:00");
    req["settings"]["fallback"] = json!(false);
    assert!(
        collect(&mut db, &req, at("14:30"), false)?
            .visible
            .is_empty()
    );
    assert_eq!(cards(&inbox(&db)?).len(), 1);
    assert!(
        collect(&mut db, &req, at("15:00"), true)?
            .visible
            .is_empty()
    );
    assert_eq!(cards(&inbox(&db)?).len(), 2);
    assert!(can_notify(
        &json!({"type":"windows"}),
        &req["settings"],
        true
    ));
    req["settings"]["windows"] = json!(false);
    assert!(!can_notify(
        &json!({"type":"windows"}),
        &req["settings"],
        true
    ));
    Ok(())
}

#[test]
fn le_bilan_suit_la_progression_enregistree_pas_le_simple_passage_du_temps() -> Result<()> {
    let tmp = tempdir()?;
    let mut db = open(tmp.path())?;
    let mut req = snapshot();
    req["settings"]["morning"] = json!("08:00");
    req["settings"]["evening"] = json!("20:00");
    req["tasks"] = json!([{"id":"t","title":"Préparer le dossier","done":false,"due":"2027-01-07","remainingMinutes":45}]);
    let morning = collect(&mut db, &req, at("08:00"), false)?
        .visible
        .remove(0);
    assert!(text(&morning, "message").contains("Médecin"));
    assert!(text(&morning, "message").contains("Préparer le dossier"));
    collect(&mut db, &req, at("19:59"), false)?;
    let evening = collect(&mut db, &req, at("20:00"), false)?
        .visible
        .remove(0);
    assert!(text(&evening, "message").contains("45 min"));
    assert!(text(&evening, "message").contains("terminées : 0"));
    assert_eq!(req["tasks"][0]["done"], false);
    Ok(())
}

#[test]
fn les_delais_invalides_n_ecrivent_rien_et_aucun_effet_systeme_en_diagnostic() -> Result<()> {
    let tmp = tempdir()?;
    let mut req = snapshot();
    req["events"][0]["reminders"][1]["minutes"] = json!(-1);
    assert!(run(tmp.path(), &req, true).is_err());
    assert!(
        run(
            tmp.path(),
            &json!({"op":"snooze","id":"absent","minutes":10}),
            true
        )
        .is_err()
    );
    assert!(
        run(
            tmp.path(),
            &json!({"op":"snooze","id":"x","minutes":0}),
            true
        )
        .is_err()
    );
    assert!(run(tmp.path(), &json!({"op":"ack","id":"x"}), true).is_err());
    assert!(cards(&run(tmp.path(), &json!({"op":"inbox"}), true)?).is_empty());
    assert_eq!(
        run(tmp.path(), &json!({"op":"previewSound"}), true)?["ok"],
        true
    );
    assert!(get(&open(tmp.path())?, "wake")?.is_empty());
    Ok(())
}
