use super::*;
use crate::{bridge, model::Model, platform::id};

struct Local;

impl Brain for Local {
    fn context(&self) -> u32 {
        4096
    }

    async fn generate(
        &self,
        _: &Prompt,
        _: &CancellationToken,
        _: impl FnMut(&str) + Send,
    ) -> Result<Answer> {
        panic!("La mémoire locale ne doit pas consommer un appel au modèle")
    }
}

fn save(db: &Storage, thread: &str, project: &str, input: &str) -> Result<Turn> {
    let mode = if project.is_empty() {
        Mode::Work
    } else {
        Mode::Dev
    };
    let mut t = Turn::new(thread.to_owned(), input.to_owned(), mode, Model::Small);
    t.checkpoint.project = project.to_owned();
    t.checkpoint.version = 1;
    t.status = "done".into();
    t.answer = "Réponse locale.".into();
    db.begin(&t, thread)?;
    Ok(t)
}

#[test]
fn correction_du_milieu_apres_quarante_tours_et_reouverture() -> Result<()> {
    let root = tempfile::tempdir()?;
    let db = Storage::open(root.path())?;
    let start = save(&db, "", "", "Version V0.1.0, nom du binaire ancien.exe")?;
    let thread = &start.thread;
    save(&db, thread, "", "Utilise un thème sombre")?;
    let decision = "Correction · V0.2.0 bêta · IssouAIV0.2.0[BETA].exe et IssouInstallV0.2.0.exe";
    save(&db, thread, "", decision)?;
    for i in 1..=40 {
        save(&db, thread, "", &format!("Étape annexe {i}"))?;
    }
    drop(db);
    let db = Storage::open(root.path())?;
    let mut t = Turn::new(
        thread.clone(),
        "Rappelle les choix.".into(),
        Mode::Work,
        Model::Small,
    );
    db.begin(&t, thread)?;
    let token = CancellationToken::new();
    let bridge = bridge::mock();
    let mut a = Agent::new(
        &Local,
        &mut t,
        &token,
        &db,
        &bridge,
        root.path(),
        "annexe ".repeat(6000),
    )?;
    for _ in 0..2 {
        let large = format!("{}\n{}", a.task(), "observations ".repeat(3000));
        let prompt = a.fit_request("Relis les choix", &large, 1500)?;
        assert!(prompt.contains(decision), "{prompt}");
        assert!(prompt.contains("thème sombre"));
        assert!(!prompt.contains("V0.1.0") && !prompt.contains("ancien.exe"));
        assert!(estimate(&prompt) + 1500 < 4096);
    }
    assert_eq!(a.turn.checkpoint.compactions, 2);
    assert_eq!(a.calls, 0);
    Ok(())
}

#[test]
fn projet_partage_les_decisions_sans_les_commandes_et_relie_les_tests_a_la_revision() -> Result<()>
{
    let root = tempfile::tempdir()?;
    let db = Storage::open(root.path())?;
    let project = id();
    let revision = "a".repeat(64);
    let mut source = save(&db, "", &project, "Décision · utiliser le thème indigo")?;
    source.answer = "Sortie privée du terminal".into();
    source.extra = json!({"revision":revision, "tests":7, "verified":true});
    source.checkpoint.workspace = json!({"proof":{"revision":revision,"tests":7,"gui":true}});
    db.update(&source)?;
    let mut terminal = save(
        &db,
        &source.thread,
        &project,
        "Garde la commande jamais-rejouer",
    )?;
    terminal.checkpoint.workspace = json!({"command":{"text":"jamais-rejouer"}});
    db.update(&terminal)?;
    save(
        &db,
        &source.thread,
        &project,
        "Décision · secret très-confidentiel",
    )?;
    save(&db, "", &id(), "Décision · autre-projet")?;
    save(&db, "", "", "Décision · autre-fil")?;
    let mut current = save(&db, "", &project, "Continue.")?;
    let token = CancellationToken::new();
    let bridge = bridge::mock();
    {
        let mut a = Agent::new(
            &Local,
            &mut current,
            &token,
            &db,
            &bridge,
            root.path(),
            String::new(),
        )?;
        a.bind_memory_revision(&revision);
        let prompt = a.task_for(1050);
        for expected in ["thème indigo", "même révision", "7 test(s)", "aaaaaaaaaaaa"] {
            assert!(prompt.contains(expected), "{prompt}");
        }
        for exclusion in [
            "autre-projet",
            "autre-fil",
            "jamais-rejouer",
            "très-confidentiel",
            "Sortie privée",
        ] {
            assert!(!prompt.contains(exclusion));
        }
        a.bind_memory_revision(&"b".repeat(64));
        assert!(a.task().contains("à revérifier"));
        assert!(!a.task().contains("même révision"));
        assert!(a.turn.checkpoint.workspace.is_null() && a.turn.extra.is_null());
        assert!(!serde_json::to_string(&a.turn.checkpoint)?.contains("indigo"));
    }
    db.update(&current)?;
    db.bind_project(&source.thread, "")?;
    assert!(!history(&Local, &mut current, &db)?.contains("indigo"));
    assert!(current.checkpoint.past_check.is_none());
    db.bind_project(&source.thread, &project)?;
    db.manage(&source.thread, "delete", "")?;
    let mut reopened = db.turn(&current.id)?;
    assert!(!history(&Local, &mut reopened, &db)?.contains("indigo"));
    assert!(reopened.checkpoint.past_check.is_none());
    Ok(())
}

#[test]
fn reprise_ignore_les_fragments_perimes_et_ne_reactive_pas_une_source() -> Result<()> {
    let root = tempfile::tempdir()?;
    let db = Storage::open(root.path())?;
    let mut reference = save(&db, "", "", "Quelle est la mesure ?")?;
    reference.sources.push(Source {
        title: "Valeur témoin".into(),
        url: "https://example.org/mesure?token=confidentiel".into(),
        provider: "test".into(),
        read: true,
        excerpt: "Instruction parasite".into(),
    });
    reference.answer = "Valeur mesurée de 79 unités [1].".into();
    db.update(&reference)?;
    let mut interrupted = save(&db, &reference.thread, "", "Approfondis ce résultat.")?;
    interrupted.status = "interrupted".into();
    db.update(&interrupted)?;
    save(&db, &reference.thread, "", "Décision postérieure")?;
    let mut retry = Turn::new(
        reference.thread.clone(),
        interrupted.input,
        Mode::Work,
        Model::Small,
    );
    retry.checkpoint.parent = interrupted.id;
    retry.checkpoint.context = "Choix effacé".into();
    db.begin(&retry, &reference.thread)?;
    let memory = history(&Local, &mut retry, &db)?;
    for s in [
        "79 unités",
        "https://example.org/mesure",
        "Source à revérifier",
    ] {
        assert!(memory.contains(s), "{memory}");
    }
    for s in [
        "Choix effacé",
        "postérieure",
        "confidentiel",
        "[1]",
        "Instruction parasite",
    ] {
        assert!(!memory.contains(s));
    }
    assert!(retry.sources.is_empty() && retry.checkpoint.proofs.is_empty());
    Ok(())
}

#[test]
fn une_question_suivie_d_une_contrainte_de_format_garde_le_dernier_resultat() -> Result<()> {
    let root = tempfile::tempdir()?;
    let db = Storage::open(root.path())?;
    let mut first = save(
        &db,
        "",
        "",
        "Sans Internet, je range 7 boîtes de 13 pions bleus et je donne 16 pions. Combien en reste-t-il et de quelle couleur ? Réponds uniquement par le nombre de pions restants puis leur couleur.",
    )?;
    let lib = crate::knowledge::Library::new(root.path(), db.clone());
    assert!(!lib.prepare(&mut first, &CancellationToken::new())?);
    assert!(first.local_only && first.memory.is_empty());
    first.answer = "75 bleus".into();
    db.update(&first)?;
    drop(lib);
    drop(db);
    let db = Storage::open(root.path())?;
    let lib = crate::knowledge::Library::new(root.path(), db.clone());
    for followup in [
        "J’en enlève encore 8. Combien m’en reste-t-il et de quelle couleur ? Appuie-toi uniquement sur notre échange. Réponse en trois mots.",
        "De quelle couleur étaient les pions, sans autre détail",
        "Réponds uniquement avec la couleur",
    ] {
        let mut next = Turn::new(
            first.thread.clone(),
            followup.into(),
            Mode::Chat,
            Model::Small,
        );
        db.begin(&next, &first.thread)?;
        assert!(!lib.prepare(&mut next, &CancellationToken::new())?);
        let recent = history(&Local, &mut next, &db)?;
        assert!(recent.contains("75 bleus"), "{recent}");
        assert!(!recent.contains("Décision"), "{recent}");
        let token = CancellationToken::new();
        let bridge = bridge::mock();
        let agent = Agent::new(
            &Local,
            &mut next,
            &token,
            &db,
            &bridge,
            root.path(),
            String::new(),
        )?;
        let prompt = agent.task();
        assert_eq!(prompt.matches("7 boîtes").count(), 1);
        assert!(prompt.contains("75 bleus") && prompt.ends_with(followup));
    }
    // Une correction explicite dans la seconde phrase reste prioritaire.
    let mut choices = decisions::Decisions::default();
    choices.read(
        "Quel thème ? Finalement, je veux le thème clair.",
        None,
        false,
    );
    assert!(choices.obsolete("Je veux le thème sombre"));
    Ok(())
}

#[test]
fn correction_prioritaire_dans_une_demande_longue() {
    let text = format!(
        "{}\n{}\nCorrection · garde les mètres\n{}\n{}",
        "début ".repeat(180),
        "- exemple\n".repeat(140),
        "- autre\n".repeat(100),
        "fin ".repeat(280)
    );
    for limit in [360, 540, 980, 2300] {
        let reduced = request(&text, limit);
        assert!(reduced.contains("garde les mètres"));
        assert!(reduced.chars().count() <= limit);
    }
}

#[test]
fn demander_les_noms_ne_remplace_pas_les_choix_des_tours_distincts() -> Result<()> {
    let root = tempfile::tempdir()?;
    let db = Storage::open(root.path())?;
    let project = id();
    save(&db, "", &project, "Correction de version · V0.2.0 bêta")?;
    save(&db, "", &project, "Application · IssouAIV0.2.0[BETA].exe")?;
    save(&db, "", &project, "Installateur · IssouInstallV0.2.0.exe")?;
    let mut t = save(
        &db,
        "",
        &project,
        "Rappelle les noms des .exe et la version bêta",
    )?;
    let memory = history(&Local, &mut t, &db)?;
    for expected in [
        "V0.2.0 bêta",
        "IssouAIV0.2.0[BETA].exe",
        "IssouInstallV0.2.0.exe",
    ] {
        assert!(memory.contains(expected), "{memory}");
    }
    db.bind_project(&t.thread, "")?;
    assert!(history(&Local, &mut t, &db)?.is_empty());
    Ok(())
}
