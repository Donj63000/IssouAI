use super::*;

#[test]
fn historique_cible_le_dernier_plan_effectif_non_annule() -> Result<()> {
    let d = tempfile::tempdir()?;
    let root = d.path();
    let plans =
        || -> Result<Value> { Ok(call(root, json!({"op":"history"}))?["lastPlanId"].clone()) };
    assert!(plans()?.is_null());
    let plan = json!({"action":"plan","from":"2024-01-01","to":"2024-01-01","reorganize":true});
    let task = json!({"action":"task","task":{"title":"Sport","minutes":30}});
    call(root, update("ajout", 0, json!([task])))?;
    assert!(plans()?.is_null());
    call(root, update("organiser", 1, json!([plan])))?;
    let more = json!({"action":"task","task":{"title":"Travail","minutes":60}});
    call(root, update("autre", 2, json!([more, plan])))?;
    assert_eq!(plans()?, "autre");
    let later = save("Courrier", "2024-01-01T14:00", "2024-01-01T14:30");
    call(root, update("manuel", 3, json!([later, plan])))?;
    assert_eq!(plans()?, "autre");
    call(root, undo("autre", 4, "annuler_bis"))?;
    assert_eq!(plans()?, "organiser");
    call(root, undo("organiser", 5, "annuler_un"))?;
    assert!(plans()?.is_null());
    let saved = day(root, "2024-01-01")?;
    assert_eq!(saved["events"].as_array().unwrap().len(), 1);
    assert_eq!(saved["events"][0]["title"], "Courrier");
    Ok(())
}

#[test]
fn sauvegarde_inchangee_ne_detache_pas_une_occurrence() -> Result<()> {
    let d = tempfile::tempdir()?;
    let root = d.path();
    let mut event = save("Yoga", "2024-01-01T08:00", "2024-01-01T09:00");
    event["event"]["repeat"] = json!("weekly");
    call(root, update("serie", 0, json!([event])))?;
    let second = day(root, "2024-01-08")?["events"][0].clone();
    let keep = json!({"action":"save","event":second,"scope":"one"});
    let receipt = call(root, update("inchange", 1, json!([keep])))?;
    assert_eq!(receipt["revision"], 1);
    assert_eq!(receipt["changes"], json!([]));
    let first = day(root, "2024-01-01")?["events"][0].clone();
    let edit = change_time(&first, "2024-01-01T12:00", "2024-01-01T13:00", "all");
    call(root, update("modifier", 1, json!([edit])))?;
    assert_eq!(
        day(root, "2024-01-08")?["events"][0]["start"],
        "2024-01-08T12:00"
    );
    Ok(())
}

#[test]
fn scission_actualise_les_exceptions_et_ne_resuscite_pas_la_suite() -> Result<()> {
    let d = tempfile::tempdir()?;
    let root = d.path();
    let mut series = save("Lecture", "2024-01-01T10:00", "2024-01-01T11:00");
    series["event"]["repeat"] = json!("weekly");
    call(root, update("serie", 0, json!([series])))?;
    let first = day(root, "2024-01-01")?["events"][0].clone();
    let except = change_time(&first, "2024-01-01T11:00", "2024-01-01T12:00", "one");
    call(root, update("exception", 1, json!([except])))?;
    let next = day(root, "2024-01-15")?["events"][0].clone();
    let cut = change_time(&next, "2024-01-15T13:00", "2024-01-15T14:00", "following");
    call(root, update("couper", 2, json!([cut])))?;
    let head = day(root, "2024-01-01")?["events"][0].clone();
    assert_eq!(head["until"], "2024-01-14");
    let update_head = change_time(&head, "2024-01-01T08:00", "2024-01-01T09:00", "all");
    call(root, update("modifier", 3, json!([update_head])))?;
    assert_eq!(
        day(root, "2024-01-01")?["events"][0]["start"],
        "2024-01-01T08:00"
    );
    assert_eq!(
        day(root, "2024-01-08")?["events"][0]["start"],
        "2024-01-08T08:00"
    );
    assert_eq!(
        day(root, "2024-01-15")?["events"].as_array().unwrap().len(),
        1
    );
    let mut preview = undo("couper", 4, "annulation");
    preview["preview"] = json!(true);
    assert!(call(root, preview).is_err());
    assert_eq!(
        day(root, "2024-01-22")?["events"][0]["start"],
        "2024-01-22T13:00"
    );
    Ok(())
}

#[test]
fn annulation_ciblee_ne_duplique_pas_une_suite_retouchee() -> Result<()> {
    let d = tempfile::tempdir()?;
    let root = d.path();
    let mut series = save("Yoga", "2024-01-01T08:00", "2024-01-01T09:00");
    series["event"]["repeat"] = json!("weekly");
    call(root, update("serie", 0, json!([series])))?;
    let second = day(root, "2024-01-08")?["events"][0].clone();
    let cut = change_time(&second, "2024-01-08T10:00", "2024-01-08T11:00", "following");
    call(root, update("couper", 1, json!([cut])))?;
    let tail = day(root, "2024-01-15")?["events"][0].clone();
    let edit = change_time(&tail, "2024-01-15T12:00", "2024-01-15T13:00", "one");
    call(root, update("retouche", 2, json!([edit])))?;
    let mut preview = undo("couper", 3, "annulation");
    preview["preview"] = json!(true);
    assert!(call(root, preview.clone()).is_err());
    // Je rejoue la même annulation sur une entrée antérieure à l'ajout
    // des liens entre les deux séries, sans toucher à une vraie base.
    journal::open(root)?.execute(
        "UPDATE log SET receipt=json_remove(receipt,'$.planned'),
        delta=json_remove(delta,'$[0].split_from','$[1].split_from') WHERE id='couper'",
        [],
    )?;
    assert!(call(root, preview).is_err());
    assert!(
        call(
            root,
            json!({"op":"undo","revision":3,"requestId":"mauvais","id":9})
        )
        .is_err()
    );
    assert_eq!(
        day(root, "2024-01-15")?["events"][0]["start"],
        "2024-01-15T12:00"
    );
    call(root, undo("retouche", 3, "premier_retour"))?;
    call(root, undo("couper", 4, "second_retour"))?;
    assert_eq!(
        day(root, "2024-01-15")?["events"][0]["start"],
        "2024-01-15T08:00"
    );
    Ok(())
}

#[test]
fn reorganisation_reduit_les_blocs_apres_saisie_avancement() -> Result<()> {
    let d = tempfile::tempdir()?;
    let root = d.path();
    let plan = json!({"action":"plan","from":"2024-01-01","to":"2024-01-01","reorganize":true});
    let task = json!({"action":"task","task":{"title":"Révision","minutes":120}});
    call(root, update("reservation", 0, json!([task, plan])))?;
    let mut t = day(root, "2024-01-01")?["tasks"][0].clone();
    t["completedMinutes"] = json!(45);
    call(
        root,
        update("avance", 1, json!([{"action":"task","task":t}])),
    )?;
    call(root, update("ajuster", 2, json!([plan])))?;
    let reduced = day(root, "2024-01-01")?;
    assert_eq!(reduced["tasks"][0]["reservedMinutes"], 75);
    assert_eq!(reduced["events"][0]["end"], "2024-01-01T09:15");
    assert_eq!(reduced["tasks"][0]["remainingMinutes"], 0);
    t["done"] = json!(true);
    call(root, update("fini", 3, json!([{"action":"task","task":t}])))?;
    assert!(call(root, undo("ajuster", 4, "retour")).is_err());
    assert_eq!(day(root, "2024-01-01")?["events"], reduced["events"]);
    Ok(())
}

#[test]
fn recherche_et_conflit_hors_de_la_premiere_page() -> Result<()> {
    let d = tempfile::tempdir()?;
    let root = d.path();
    let mut regular = save("Lecture", "2020-01-01T10:00", "2020-01-01T10:15");
    regular["event"]["repeat"] = json!("daily");
    regular["event"]["until"] = json!("2029-12-31");
    let old = save("Réunion", "2018-06-02T18:00", "2018-06-02T18:30");
    let last = save("Bilan", "2029-12-30T12:00", "2029-12-30T13:00");
    call(root, update("dix_ans", 0, json!([old, regular, last])))?;
    let all = call(root, json!({"op":"list","query":"lecture"}))?;
    assert_eq!(all["events"].as_array().unwrap().len(), 3653);
    assert_eq!(all["totalMinutes"], 3653 * 15);
    assert_eq!(all["events"][3652]["occurrence"], "2029-12-31");
    assert_eq!(
        call(root, json!({"op":"list","query":"Reunion"}))?["events"][0]["start"],
        "2018-06-02T18:00"
    );
    let other = save("Collision", "2029-12-31T10:10", "2029-12-31T10:30");
    assert!(call(root, update("tail", 1, json!([other]))).is_err());
    Ok(())
}

#[test]
fn blocs_de_deux_heures_et_une_exception_en_fin_de_serie() -> Result<()> {
    let d = tempfile::tempdir()?;
    let root = d.path();
    let settings = json!({"action":"settings","settings":{"dayStart":"08:00","dayEnd":"10:00"}});
    let task = json!({"action":"task","task":{"title":"DONJ","minutes":180,"minBlock":120}});
    let plan = json!({"action":"plan","from":"2024-01-01","to":"2024-01-02"});
    let mut habit = save("Trajet", "2024-01-05T07:00", "2024-01-05T08:00");
    habit["event"]["repeat"] = json!("weekdays");
    habit["event"]["until"] = json!("2024-01-05");
    let result = call(
        root,
        update("base", 0, json!([settings, task, habit, plan])),
    )?;
    assert_eq!(result["remaining"][0]["minutes"], 60);
    assert_eq!(day(root, "2024-01-02")?["events"], json!([]));
    let rerun = call(root, update("reprise", 1, json!([plan])))?;
    assert_eq!(rerun["remaining"][0]["minutes"], 60);
    assert_eq!(rerun["changes"], json!([]));
    let original = day(root, "2024-01-05")?["events"][0].clone();
    let moved = change_time(&original, "2024-01-06T08:00", "2024-01-06T09:00", "one");
    call(root, update("weekend", 1, json!([moved])))?;
    assert_eq!(
        day(root, "2024-01-06")?["events"][0]["occurrence"],
        "2024-01-05"
    );
    Ok(())
}

#[test]
fn imprevu_decale_une_seule_habitude_et_preserve_ses_rappels() -> Result<()> {
    let d = tempfile::tempdir()?;
    let root = d.path();
    let mut walk = save("Marche", "2024-01-01T10:00", "2024-01-01T10:30");
    walk["event"]["kind"] = json!("habit");
    walk["event"]["repeat"] = json!("daily");
    walk["event"]["reminders"] = json!([{"type":"bubble","minutes":10}]);
    let mut locked = save("Pause", "2024-01-01T08:00", "2024-01-01T08:30");
    locked["event"]["kind"] = json!("flex");
    locked["event"]["locked"] = json!(true);
    call(root, update("base", 0, json!([walk, locked])))?;
    let before = day(root, "2024-01-01")?["events"].clone();
    let blocked = save("Travail", "2024-01-01T08:10", "2024-01-01T11:00");
    let plan = json!({"action":"plan","from":"2024-01-01","to":"2024-01-02","reorganize":true});
    assert!(call(root, update("protege", 1, json!([blocked, plan]))).is_err());
    let full = save("Journée", "2024-01-01T08:30", "2024-01-01T20:00");
    assert!(call(root, update("impossible", 1, json!([full, plan]))).is_err());
    assert_eq!(day(root, "2024-01-01")?["events"], before);
    let work = save("Appel", "2024-01-01T10:00", "2024-01-01T11:00");
    let mut req = update("bon", 1, json!([work, plan]));
    req["op"] = json!("preview");
    let preview = call(root, req.clone())?;
    assert_eq!(preview["changes"].as_array().unwrap().len(), 2);
    assert_eq!(day(root, "2024-01-01")?["events"], before);
    req["op"] = json!("apply");
    call(root, req)?;
    let after = day(root, "2024-01-01")?["events"].clone();
    assert_eq!(after[0], before[0]);
    assert_eq!(after[1]["id"], before[1]["id"]);
    assert_eq!(after[1]["start"], "2024-01-01T08:30");
    assert_eq!(after[1]["reminders"], before[1]["reminders"]);
    assert_eq!(
        day(root, "2024-01-02")?["events"][0]["start"],
        "2024-01-02T10:00"
    );
    call(root, undo("bon", 2, "annuler"))?;
    assert_eq!(day(root, "2024-01-01")?["events"], before);
    Ok(())
}

#[test]
fn bloc_personnalise_reorganise_sans_perdre_son_lieu_ni_son_alarme() -> Result<()> {
    let d = tempfile::tempdir()?;
    let root = d.path();
    let task = json!({"action":"task","task":{"title":"Préparation","minutes":90,"due":"2024-01-01",
        "reminders":[{"type":"bubble","minutes":5}]}});
    let plan = json!({"action":"plan","from":"2024-01-01","to":"2024-01-02","reorganize":true});
    call(root, update("base", 0, json!([task, plan])))?;
    let mut block = day(root, "2024-01-01")?["events"][0].clone();
    assert_eq!(block["reminders"][0]["type"], "bubble");
    block["location"] = json!("Bureau");
    block["reminders"] = json!([{"type":"alarm","minutes":45}]);
    call(
        root,
        update("perso", 1, json!([{"action":"save","event":block}])),
    )?;
    let full = save("Retard", "2024-01-01T08:00", "2024-01-01T20:00");
    assert!(call(root, update("hors_delai", 2, json!([full, plan]))).is_err());
    let meeting = save("Appel", "2024-01-01T08:00", "2024-01-01T09:00");
    call(root, update("decaler", 2, json!([meeting, plan])))?;
    let agenda = day(root, "2024-01-01")?;
    let moved = &agenda["events"][1];
    assert_eq!(moved["id"], block["id"]);
    assert_eq!(moved["taskId"], block["taskId"]);
    assert_eq!(moved["start"], "2024-01-01T09:00");
    assert_eq!(moved["end"], "2024-01-01T10:30");
    assert_eq!(moved["location"], "Bureau");
    assert_eq!(moved["reminders"], block["reminders"]);
    assert_eq!(agenda["tasks"][0]["reservedMinutes"], 90);
    assert_eq!(agenda["tasks"][0]["remainingMinutes"], 0);
    Ok(())
}

#[test]
fn recherche_sans_date_inclut_la_fin_de_la_derniere_nuit() -> Result<()> {
    let d = tempfile::tempdir()?;
    let root = d.path();
    let mut night = save("Garde", "2024-01-01T22:00", "2024-01-02T06:00");
    night["event"]["repeat"] = json!("daily");
    night["event"]["until"] = json!("2024-01-02");
    call(root, update("nuits", 0, json!([night])))?;
    let result = call(root, json!({"op":"list","query":"garde"}))?;
    assert_eq!(result["to"], "2024-01-03");
    assert_eq!(result["totalMinutes"], 960);
    Ok(())
}

#[test]
fn la_liste_et_les_disponibilites_excluent_le_temps_deja_ecoule() -> Result<()> {
    let d = tempfile::tempdir()?;
    let root = d.path();
    let past = save("Lecture", "2024-01-01T10:00", "2024-01-01T10:45");
    let future = save("Appel", "2024-01-01T18:00", "2024-01-01T19:00");
    call(root, update("jour", 0, json!([past, future])))?;
    let now = moment("2024-01-01T17:20")? + Duration::seconds(15);
    for op in ["list", "free"] {
        let mut query = json!({"op":op,"from":"2024-01-01","to":"2024-01-01"});
        let response = execute(root, &query, now)?;
        assert_eq!(response["free"][0]["start"], "2024-01-01T17:21");
        assert_eq!(response["free"][0]["minutes"], 39);
        assert_eq!(response["free"][1]["minutes"], 60);
        if op == "list" {
            assert_eq!(response["events"][0]["title"], "Lecture");
            assert_eq!(response["totalMinutes"], 105);
        }
        query["minutes"] = json!(40);
        assert_eq!(
            execute(root, &query, now)?["free"][0]["start"],
            "2024-01-01T19:00"
        );
        let exact = execute(root, &query, moment("2024-01-01T17:20")?)?;
        assert_eq!(exact["free"][0]["minutes"], 40);
        assert_eq!(
            execute(root, &query, moment("2024-01-02T08:00")?)?["free"],
            json!([])
        );
    }
    Ok(())
}

#[test]
fn une_tache_terminee_ne_redevient_pas_a_faire_apres_annulation() -> Result<()> {
    let d = tempfile::tempdir()?;
    let root = d.path();
    let task = json!({"action":"task","task":{"title":"DONJ","minutes":90,"completedMinutes":15}});
    call(root, update("ajout", 0, json!([task])))?;
    let mut saved = day(root, "2024-01-01")?["tasks"][0].clone();
    assert_eq!(saved["remainingMinutes"], 75);
    saved["done"] = json!(true);
    call(
        root,
        update("fin", 1, json!([{"action":"task","task":saved}])),
    )?;
    assert!(call(root, undo("ajout", 2, "supprimer")).is_err());
    let task = day(root, "2024-01-01")?["tasks"][0].clone();
    assert_eq!(task["remainingMinutes"], 0);
    assert_eq!(task["done"], true);
    Ok(())
}

// Je fixe l'heure pour pouvoir rejouer les cas de nuit et les échéances
// indépendamment du jour où la suite de tests est exécutée.
fn call(root: &Path, request: Value) -> Result<Value> {
    execute(root, &request, moment("2024-01-01T04:30")?)
}
fn save(title: &str, start: &str, end: &str) -> Value {
    json!({"action":"save","event":{"title":title,"kind":"fixed","start":start,"end":end}})
}
fn update(id: &str, rev: i64, edits: Value) -> Value {
    json!({"op":"apply","requestId":id,"revision":rev,"changes":edits})
}
fn undo(id: &str, rev: i64, request: &str) -> Value {
    json!({"op":"undo","requestId":request,"id":id,"revision":rev})
}
fn day(root: &Path, d: &str) -> Result<Value> {
    call(root, json!({"op":"list","from":d,"to":d}))
}
fn change_time(item: &Value, a: &str, b: &str, scope: &str) -> Value {
    let mut event = item.clone();
    event["start"] = json!(a);
    event["end"] = json!(b);
    json!({"action":"save","event":event,"scope":scope})
}

#[test]
fn stockage_independant_double_clic_et_relecture_apres_redemarrage() -> Result<()> {
    let d = tempfile::tempdir()?;
    let file = d.path().join("issou.sqlite3");
    std::fs::write(&file, b"conversations")?;
    let root = d.path();
    let initial = run(
        root,
        &json!({"op":"list","from":"2024-01-01","to":"2024-01-01"}),
    )?;
    assert_eq!(initial["revision"], 0);
    assert_eq!(initial["settings"]["days"], json!([1, 2, 3, 4, 5, 6]));
    let mut req = update(
        "operation",
        0,
        json!([save("Médecin", "2024-01-01T17:00", "2024-01-01T18:00")]),
    );
    req["changes"][0]["event"]["reminders"] = json!([{"type":"windows","minutes":1440,"time":"18:00"},
        {"type":"alarm","minutes":0},{"type":"bubble","minutes":30}]);
    let receipt = run(root, &req)?;
    assert_eq!(run(root, &req)?, receipt);
    req["changes"][0]["event"]["title"] = json!("Autre");
    assert!(run(root, &req).is_err());
    let found = call(root, json!({"op":"list","query":"medecin"}))?;
    assert_eq!(found["events"].as_array().unwrap().len(), 1);
    assert_eq!(found["events"][0]["reminders"].as_array().unwrap().len(), 3);
    assert_eq!(
        found["events"][0]["id"],
        receipt["changes"][0]["after"]["id"]
    );
    assert_eq!(found["totalMinutes"], 60);
    assert_eq!(std::fs::read(file)?, b"conversations");
    Ok(())
}

#[test]
fn chevauchement_bornes_et_apercu_perime() -> Result<()> {
    let d = tempfile::tempdir()?;
    let root = d.path();
    let first = save("A", "2024-01-01T17:00", "2024-01-01T18:00");
    let next = save("B", "2024-01-01T18:00", "2024-01-01T19:00");
    let conflict = save("C", "2024-01-01T17:30", "2024-01-01T18:30");
    call(root, update("a", 0, json!([first])))?;
    let mut preview = update("preview", 1, json!([next]));
    preview["op"] = json!("preview");
    let card = call(root, preview.clone())?;
    assert_eq!(card["revision"], 1);
    assert!(call(root, update("batch", 1, json!([next, conflict]))).is_err());
    let free = call(
        root,
        json!({"op":"free","from":"2024-01-01","to":"2024-01-01","minutes":90}),
    )?;
    assert_eq!(free["free"][1]["start"], "2024-01-01T18:00");
    assert_eq!(free["free"][1]["minutes"], 120);
    preview["op"] = json!("apply");
    preview["changes"][0]["event"]["title"] = json!("Changée");
    assert!(call(root, preview.clone()).is_err());
    call(root, update("autre", 1, json!([next])))?;
    preview["changes"][0]["event"]["title"] = json!("B");
    assert!(call(root, preview).is_err());
    let events = day(root, "2024-01-01")?["events"].clone();
    let a = change_time(&events[0], "2024-01-01T18:00", "2024-01-01T19:00", "one");
    let b = change_time(&events[1], "2024-01-01T17:00", "2024-01-01T18:00", "one");
    call(root, update("swap", 2, json!([a, b])))?;
    assert_eq!(day(root, "2024-01-01")?["events"][0]["title"], "B");
    Ok(())
}

#[test]
fn panne_au_second_enregistrement_annule_le_lot_et_le_recu() -> Result<()> {
    let d = tempfile::tempdir()?;
    let root = d.path();
    let db = journal::open(root)?;
    db.execute_batch(
        "CREATE TRIGGER panne BEFORE INSERT ON records WHEN (SELECT count(*) FROM records)=1
        BEGIN SELECT RAISE(ABORT,'panne simulée'); END;",
    )?;
    let req = update(
        "tentative",
        0,
        json!([
            save("A", "2024-01-01T10:00", "2024-01-01T11:00"),
            save("B", "2024-01-01T11:00", "2024-01-01T12:00")
        ]),
    );
    assert!(call(root, req.clone()).is_err());
    assert_eq!(day(root, "2024-01-01")?["events"], json!([]));
    assert_eq!(call(root, json!({"op":"history"}))?["history"], json!([]));
    db.execute_batch("DROP TRIGGER panne;")?;
    assert_eq!(call(root, req)?["revision"], 1);
    Ok(())
}

#[test]
fn annulation_ciblee_preserve_les_retouches_et_les_creneaux_reoccupes() -> Result<()> {
    let d = tempfile::tempdir()?;
    let root = d.path();
    let first = save("A", "2024-01-01T17:00", "2024-01-01T18:00");
    let next = save("B", "2024-01-02T18:00", "2024-01-02T19:00");
    call(root, update("lot", 0, json!([first, next])))?;
    let original = day(root, "2024-01-01")?["events"][0].clone();
    let moved = change_time(&original, "2024-01-01T18:30", "2024-01-01T19:30", "one");
    call(root, update("manuel", 1, json!([moved])))?;
    assert!(call(root, undo("lot", 2, "test")).is_err());
    let mut preview = undo("lot", 2, "partial");
    preview["preview"] = json!(true);
    let remaining = call(root, preview.clone())?;
    assert_eq!(remaining["skipped"], json!(["A"]));
    assert_eq!(remaining["changes"][0]["before"]["title"], "B");
    preview["partial"] = json!(true);
    preview["preview"] = json!(false);
    call(root, preview)?;
    call(root, update("occupe", 3, json!([first])))?;
    assert!(call(root, undo("manuel", 4, "intrus")).is_err());
    call(root, undo("occupe", 4, "enlever"))?;
    call(root, update("sansrapport", 5, json!([next])))?;
    call(root, undo("manuel", 6, "retour"))?;
    assert_eq!(day(root, "2024-01-01")?["events"][0], original);
    assert_eq!(day(root, "2024-01-02")?["events"][0]["title"], "B");
    let history = call(root, json!({"op":"history"}))?;
    assert_eq!(history["history"][0]["undone"], false);
    assert_eq!(history["history"][1]["undone"], true);
    Ok(())
}

#[test]
fn series_exceptions_deplacees_et_suite_apres_redemarrage() -> Result<()> {
    let d = tempfile::tempdir()?;
    let root = d.path();
    let mut series = save("Sport", "2024-01-01T17:00", "2024-01-01T18:00");
    series["event"]["repeat"] = json!("weekly");
    call(root, update("s", 0, json!([series])))?;
    let second = day(root, "2024-01-08")?["events"][0].clone();
    let moved = change_time(&second, "2024-01-10T18:30", "2024-01-10T19:30", "one");
    let diff = call(root, update("move", 1, json!([moved])))?;
    assert_eq!(diff["changes"][0]["after"]["occurrence"], "2024-01-08");
    assert_eq!(day(root, "2024-01-08")?["events"], json!([]));
    assert_eq!(
        day(root, "2024-01-10")?["events"][0]["occurrence"],
        "2024-01-08"
    );
    let next = day(root, "2024-01-15")?["events"][0].clone();
    let tail = change_time(&next, "2024-01-15T16:30", "2024-01-15T17:30", "following");
    call(root, update("tail", 2, json!([tail])))?;
    assert_eq!(
        day(root, "2024-01-01")?["events"][0]["start"],
        "2024-01-01T17:00"
    );
    assert_eq!(
        day(root, "2024-01-10")?["events"][0]["start"],
        "2024-01-10T18:30"
    );
    let e = day(root, "2024-01-22")?["events"][0].clone();
    assert_eq!(e["start"], "2024-01-22T16:30");
    call(
        root,
        update(
            "del",
            3,
            json!([{"action":"delete","id":e["id"],"scope":"one","occurrence":e["occurrence"]}]),
        ),
    )?;
    assert_eq!(day(root, "2024-01-22")?["events"], json!([]));
    assert_eq!(day(root, "2024-01-29")?["events"][0]["title"], "Sport");
    call(root, undo("del", 4, "restore"))?;
    assert_eq!(day(root, "2024-01-22")?["events"][0], e);
    Ok(())
}

#[test]
fn nuits_mois_bissextiles_et_collisions_lointaines() -> Result<()> {
    let d = tempfile::tempdir()?;
    let root = d.path();
    let mut monthly = save("Clôture", "2024-01-31T23:00", "2024-02-01T01:00");
    monthly["event"]["repeat"] = json!("monthly");
    let mut daily = save("Déjeuner", "2024-02-28T12:00", "2024-02-28T13:00");
    daily["event"]["repeat"] = json!("daily");
    daily["event"]["until"] = json!("2024-03-01");
    call(
        root,
        update(
            "lot",
            0,
            json!([monthly,daily,{"action":"settings","settings":{"days":[3],"dayStart":"22:00","dayEnd":"06:00"}}]),
        ),
    )?;
    let night = day(root, "2024-02-01")?;
    assert_eq!(night["totalMinutes"], 60);
    assert_eq!(night["free"][0]["start"], "2024-02-01T01:00");
    assert_eq!(night["free"][0]["minutes"], 300);
    assert_eq!(day(root, "2024-02-29")?["events"][0]["title"], "Déjeuner");
    assert_eq!(
        day(root, "2024-03-01")?["events"].as_array().unwrap().len(),
        1
    );
    assert_eq!(
        day(root, "2024-04-01")?["events"][0]["occurrence"],
        "2024-03-31"
    );
    let mut other = save("Nuit", "2039-01-01T00:40", "2039-01-01T02:00");
    other["event"]["repeat"] = json!("weekly");
    assert!(call(root, update("overlap", 1, json!([other]))).is_err());
    let conflict = save("Autre", "2044-04-01T00:30", "2044-04-01T00:45");
    assert!(call(root, update("futur", 1, json!([conflict]))).is_err());
    Ok(())
}

#[test]
fn priorites_blocs_repos_avancement_et_echeance() -> Result<()> {
    let d = tempfile::tempdir()?;
    let root = d.path();
    let settings =
        json!({"action":"settings","settings":{"dayStart":"08:00","dayEnd":"12:00","days":[1,2]}});
    let mut rest = save("Repos", "2024-01-01T10:00", "2024-01-01T12:00");
    rest["event"]["kind"] = json!("rest");
    rest["event"]["locked"] = json!(true);
    let one = json!({"action":"task","task":{"title":"Rapport","minutes":480,"minBlock":120,"priority":3,"project":"DONJ","due":"2024-01-02"}});
    let two = json!({"action":"task","task":{"title":"Divers","minutes":80,"priority":1,"due":"2024-01-02"}});
    let plan = json!({"action":"plan","from":"2024-01-01","to":"2024-01-02"});
    let receipt = call(
        root,
        update("plan", 0, json!([settings, rest, one, two, plan])),
    )?;
    assert_eq!(receipt["remaining"][0]["minutes"], 120);
    assert_eq!(receipt["remaining"][1]["minutes"], 80);
    let found = call(root, json!({"op":"list","query":"donj"}))?;
    assert_eq!(found["totalMinutes"], 360);
    assert_eq!(found["tasks"][0]["reservedMinutes"], 360);
    assert_eq!(found["tasks"][0]["remainingMinutes"], 120);
    assert_eq!(found["events"][1]["end"], "2024-01-02T12:00");
    assert_eq!(day(root, "2024-01-01")?["events"][1]["title"], "Repos");
    assert_eq!(
        call(root, update("bis", 1, json!([plan])))?["changes"],
        json!([])
    );
    let late = execute(
        root,
        &json!({"op":"list","query":"DONJ"}),
        moment("2024-01-03T08:00")?,
    )?;
    assert_eq!(late["tasks"][0]["done"], false);
    assert_eq!(late["tasks"][0]["remainingMinutes"], 480);
    Ok(())
}

#[test]
fn indisponibilite_une_seule_tache_replacee_apres_imprevu() -> Result<()> {
    let d = tempfile::tempdir()?;
    let root = d.path();
    let plan = json!({"action":"plan","from":"2024-01-01","to":"2024-01-02","reorganize":true});
    let settings = json!({"action":"settings","settings":{"dayStart":"14:00","dayEnd":"17:00"}});
    let task = json!({"action":"task","task":{"title":"DONJ","minutes":180,"due":"2024-01-02"}});
    call(root, update("base", 0, json!([settings, task, plan])))?;
    let original = day(root, "2024-01-01")?["events"][0].clone();
    assert_eq!(original["title"], "DONJ");
    let work = save("Travail", "2024-01-01T05:00", "2024-01-01T15:00");
    let rest = save("Repos", "2024-01-01T15:00", "2024-01-01T17:00");
    call(root, update("replace", 1, json!([work, rest, plan])))?;
    assert_eq!(
        day(root, "2024-01-02")?["events"][0]["start"],
        "2024-01-02T14:00"
    );
    call(root, undo("replace", 2, "retour"))?;
    assert_eq!(day(root, "2024-01-01")?["events"][0], original);
    assert_eq!(day(root, "2024-01-02")?["events"], json!([]));
    Ok(())
}

#[test]
fn dates_invalides_erreurs_et_changement_heure() -> Result<()> {
    let d = tempfile::tempdir()?;
    let root = d.path();
    for edit in [
        save("A", "2023-02-29T17:00", "2023-02-29T18:00"),
        save("A", "2024-01-01T17:00", "2024-01-01T17:00"),
        save("A", "2024-01-01T24:30", "2024-01-02T05:00"),
        json!({"action":"save","event":{"kind":"flex","start":"2024-01-01T07:00"}}),
        json!({"action":"task","task":{"title":"X","minutes":5,"minBlock":30}}),
        json!({"action":"settings","settings":{"days":[7,1,1]}}),
        json!({"action":"settings","settings":{"speechRate":6}}),
        json!({"action":"settings","settings":{"readAloud":"oui"}}),
        json!({"action":"settings","settings":{"volume":101}}),
        json!({"action":"settings","settings":{"defaultReminders":[{"type":"alarm","minutes":0},{"type":"alarm","minutes":0}]}}),
        json!({"action":"settings","settings":{"defaultReminders":[{"type":"alarm","minutes":-5}]}}),
        json!({"action":"settings","settings":{"defaultReminders":[{"type":"sms","minutes":0}]}}),
    ] {
        assert!(call(root, update("wrong", 0, json!([edit]))).is_err());
    }
    for day in 0..366 {
        let current = midnight(date("2024-01-01")?) + Duration::days(day);
        for hour in 0..4 {
            let t = current + Duration::minutes(hour * 60 + 30);
            if Local.from_local_datetime(&t).single().is_none() {
                assert!(local(t).is_err());
                assert!(
                    call(
                        root,
                        update(
                            "dst",
                            0,
                            json!([save(
                                "Heure douteuse",
                                &iso(t),
                                &iso(t + Duration::hours(2))
                            )])
                        )
                    )
                    .is_err()
                );
            }
        }
    }
    assert_eq!(day(root, "2024-01-01")?["revision"], 0);
    Ok(())
}
