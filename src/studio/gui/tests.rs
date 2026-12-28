use super::*;

fn gestes() -> Value {
    json!({"gestes":[{"op":"saisir","id":0,"valeur":"0"},{"op":"cliquer","id":1,"valeur":""}],"attendu":"32"})
}

#[test]
fn gestes_bornes_et_verifiables() -> Result<()> {
    let arbre = json!({"controles":[{"id":0,"op":"saisir","actif":true},{"id":1,"op":"cliquer","actif":true}]});
    validate_plan(&arbre, &gestes())?;
    for entree in [
        "",
        "../secret",
        "D:\\secret",
        "1\n2",
        "<script>",
        "& cmd",
        "../",
        "    ",
    ] {
        let mut plan = gestes();
        plan["gestes"][0]["valeur"] = json!(entree);
        assert!(validate_plan(&arbre, &plan).is_err());
    }
    for op in ["ouvrir", "executer", "cliquer"] {
        let mut plan = gestes();
        plan["gestes"][0]["op"] = json!(op);
        assert!(validate_plan(&arbre, &plan).is_err());
    }
    let mut plan = gestes();
    plan["gestes"][1]["id"] = json!(75);
    assert!(validate_plan(&arbre, &plan).is_err());
    let mut plan = gestes();
    plan["attendu"] = json!("");
    assert!(validate_plan(&arbre, &plan).is_err());
    assert!(!stock_contract(&Sources::new(), &arbre));
    Ok(())
}

#[tokio::test]
#[ignore = "Vraie fenêtre Tk, deux processus et vérification d'un résultat modifié sous AppContainer"]
async fn fenetre_conversion_et_faux_succes() -> Result<()> {
    let d = tempfile::tempdir_in(std::env::current_dir()?.join("target"))?;
    let token = CancellationToken::new();
    let code = r#"import tkinter as tk
root=tk.Tk()
x=tk.Entry(root)
x.pack()
y=tk.Label(root,text="Résultat")
btn=tk.Button(root,text="Convertir",command=lambda:y.config(text=str(32+float(x.get())*1.8)))
btn.pack()
y.pack()
root.mainloop()
"#;
    let src = Sources::from([("main.py".into(), code.into())]);
    let stage = Stage::create(d.path(), &src)?;
    let arbre = run(d.path(), &stage, DRIVER, json!({"mode":"observer"}), &token).await?;
    validate_plan(&arbre, &gestes())?;
    let requete = json!({"mode":"agir","plan":gestes(),"arbre":arbre["arbre"]});
    let bilan = run(d.path(), &stage, DRIVER, requete.clone(), &token).await?;
    assert_eq!(bilan["apres"], "32.0");
    fs::write(stage.dir.join("main.py"), code.replace("32+", "320+"))?;
    assert!(
        run(d.path(), &stage, DRIVER, requete, &token)
            .await
            .is_err()
    );
    fs::write(stage.dir.join("main.py"), "print('Interface verte')")?;
    assert!(
        run(d.path(), &stage, DRIVER, json!({"mode":"observer"}), &token)
            .await
            .is_err()
    );
    Ok(())
}

#[tokio::test]
#[ignore = "Vrai Tk sous AppContainer, contrôle désactivé, rappel en erreur, arrêt brutal et fenêtre figée"]
async fn fenetre_tk_erreur_blocage_et_annulation() -> Result<()> {
    let d = tempfile::tempdir_in(std::env::current_dir()?.join("target"))?;
    let token = CancellationToken::new();
    let code = r#"import tkinter as tk
import os, time
from pathlib import Path
root = tk.Tk()
tk.Entry(root).pack()
def rappel():
    Path('clic.txt').write_text('clic')
    raise ValueError('RAPPEL_TEST')
tk.Button(root,text='Calculer',command=rappel).pack()
root.mainloop()
"#;
    let stage = Stage::create(d.path(), &Sources::from([("main.py".into(), code.into())]))?;
    let file = stage.dir.join("main.py");
    let marker = stage.dir.join("clic.txt");
    let observe = json!({"mode":"observer"});
    let tree = run(d.path(), &stage, DRIVER, observe.clone(), &token).await?;
    validate_plan(&tree, &gestes())?;
    let request = json!({"mode":"agir","plan":gestes(),"arbre":tree["arbre"]});

    // L'identité du contrôle doit être revérifiée au moment de l'action.
    fs::write(
        &file,
        code.replace("command=rappel", "state='disabled',command=rappel"),
    )?;
    let disabled = run(d.path(), &stage, DRIVER, observe.clone(), &token).await?;
    assert!(validate_plan(&disabled, &gestes()).is_err());
    assert!(
        run(d.path(), &stage, DRIVER, request.clone(), &token)
            .await
            .is_err()
    );
    assert!(!marker.exists());

    fs::write(&file, code)?;
    let error = run(d.path(), &stage, DRIVER, request.clone(), &token)
        .await
        .unwrap_err();
    ensure!(format!("{error:#}").contains("RAPPEL_TEST"), "{error:#}");
    assert_eq!(fs::read_to_string(&marker)?, "clic");
    fs::remove_file(&marker)?;

    // Le programme s'arrête après la création de la fenêtre et avant le reçu.
    fs::write(
        &file,
        code.replace("root.mainloop()", "root.update()\nos._exit(47)"),
    )?;
    let crash = run(d.path(), &stage, DRIVER, observe.clone(), &token)
        .await
        .unwrap_err();
    ensure!(format!("{crash:#}").contains("(47)"), "{crash:#}");

    // Je ne déclenche l'arrêt qu'après le vrai clic dans le rappel bloqué.
    fs::write(
        &file,
        code.replace("raise ValueError('RAPPEL_TEST')", "time.sleep(60)"),
    )?;
    let stop = token.child_token();
    let blocked = run(d.path(), &stage, DRIVER, request, &stop);
    let cancel = async {
        while !marker.is_file() {
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        stop.cancel();
    };
    let (result, _) = tokio::time::timeout(Duration::from_secs(18), async {
        tokio::join!(blocked, cancel)
    })
    .await
    .context("La fenêtre Tk figée n'a pas été interrompue")?;
    let error = result.unwrap_err();
    ensure!(format!("{error:#}").contains("annul"), "{error:#}");
    // Un nouvel essai du même projet doit rester possible.
    fs::write(&file, code)?;
    let reopened = run(d.path(), &stage, DRIVER, observe, &token).await?;
    assert_eq!(tree["arbre"], reopened["arbre"]);
    Ok(())
}

#[tokio::test]
#[ignore = "Témoin de calibration Tk et contrôles SQLite/CSV indépendants, sous AppContainer"]
async fn fenetre_stocks_et_export_factice() -> Result<()> {
    let d = tempfile::tempdir_in(std::env::current_dir()?.join("target"))?;
    let token = CancellationToken::new();
    let src = Sources::from([("main.py".into(), include_str!("test_stock.py").into())]);
    let stage = Stage::create(d.path(), &src)?;
    let arbre = run(d.path(), &stage, DRIVER, json!({"mode":"observer"}), &token).await?;
    assert!(stock_contract(&src, &arbre));
    let demande = json!({"mode":"creation","essai":{"a":"A234","b":"B123","plus":6}});
    let interface = run(d.path(), &stage, DRIVER, demande.clone(), &token).await?;
    assert_eq!(interface["stock"], 11);
    assert_eq!(interface["refus_negatifs"], json!(["ajouter", "modifier"]));
    let initial = run(d.path(), &stage, ORACLE, demande.clone(), &token).await?;
    assert_eq!(initial["sqlite"], true);
    assert_eq!(initial["refus_absent"], true);
    // Deux témoins défectueux. Le premier accepte un stock négatif,
    // le deuxième ne change que le nom et la catégorie malgré le refus attendu.
    for (accepte, refuse) in [("ajouter", "modifier"), ("modifier", "ajouter")] {
        let code = include_str!("test_stock.py").replace(
            r#"if op in ("ajouter", "modifier") and"#,
            &format!("if op == \"{refuse}\" and"),
        );
        let faulty = Stage::create(d.path(), &Sources::from([("main.py".into(), code)]))?;
        let erreur = run(d.path(), &faulty, DRIVER, demande.clone(), &token)
            .await
            .unwrap_err();
        ensure!(
            format!("{erreur:#}").contains(&format!("mutation interdite après {accepte}")),
            "{erreur:#}"
        );
    }
    let reprise = json!({"mode":"reprise","essai":{"a":"A234","b":"B123","plus":6}});
    run(d.path(), &stage, DRIVER, reprise.clone(), &token).await?;
    let finalite = run(d.path(), &stage, ORACLE, reprise.clone(), &token).await?;
    assert_eq!(finalite["stock"], 17);
    // La même application, relancée dans une autre copie, ne doit pas voir
    // les références ni l'historique du précédent scénario.
    let fresh = Stage::create(d.path(), &src)?;
    assert_ne!(fresh.dir, stage.dir);
    assert!(!fresh.dir.join("stocks.db").exists());
    run(d.path(), &fresh, DRIVER, json!({"mode":"observer"}), &token).await?;
    let counts = |s: &Stage| -> Result<(i64, i64)> {
        let db = rusqlite::Connection::open_with_flags(
            s.dir.join("stocks.db"),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )?;
        Ok(db.query_row(
            "SELECT (SELECT count(*) FROM produits), (SELECT count(*) FROM mouvements)",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?)
    };
    assert_eq!(counts(&fresh)?, (0, 0));
    assert!(!fresh.dir.join("stocks.csv").exists());
    assert_eq!(counts(&stage)?, (2, 3));
    fs::write(stage.dir.join("stocks.csv"), "Tout va bien")?;
    let erreur = run(d.path(), &stage, ORACLE, reprise, &token)
        .await
        .unwrap_err();
    ensure!(format!("{erreur:#}").contains("CSV"), "{erreur}");
    Ok(())
}
