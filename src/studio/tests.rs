use super::*;
use crate::{
    bridge,
    model::Model,
    runtime::{Answer, Prompt},
    storage::{Mode, Storage, Turn},
};
use std::sync::Mutex;

struct Diagnostic(Mutex<usize>);

#[derive(Default)]
struct Atelier(Mutex<Vec<String>>);

impl Brain for Atelier {
    fn context(&self) -> u32 {
        8192
    }

    async fn generate(
        &self,
        prompt: &Prompt,
        _: &CancellationToken,
        _: impl FnMut(&str) + Send,
    ) -> Result<Answer> {
        let mut calls = self.0.lock().unwrap();
        let task = prompt.messages[1]["content"].as_str().unwrap();
        calls.push(task.into());
        let answer = match calls.len() {
            1 if task.contains("sortie-conservée") => {
                json!({"bilan":"Synthèse du résultat enregistré"})
            }
            1 => json!({"action":if task.contains("Corrige uniquement") {"develop"} else {"read"},
                "objectif":"Étude", "fichiers":["notes/mon texte.md", "autre.md"],
                "criteres":[],"commande":"echo interdit","interface":false}),
            2 if task.contains("FICHIER VISÉ") => json!({"original":"avant", "contenu":"après"}),
            2 => json!({"rapport":"Le calcul est dans la source."}),
            _ => bail!("Aucune correction automatique de l’environnement ne doit être demandée."),
        };
        Ok(Answer {
            text: answer.to_string(),
            ..Default::default()
        })
    }
}

#[tokio::test]
async fn modele_hors_perimetre_et_projet_sans_profil_ou_paquet_local() -> Result<()> {
    for (request, node) in [
        ("Crée un plan de correction sans rien modifier", false),
        ("Explique la fonction calculer dans src/calcul.rs", false),
        (r#"Corrige uniquement "notes\mon texte.md""#, false),
        (r"Corrige uniquement notes/mon-texte.md", true),
    ] {
        let tmp = tempfile::tempdir()?;
        let data = tmp.path().join("profil");
        let source = tmp.path().join("projet");
        let target = if node {
            "notes/mon-texte.md"
        } else {
            "notes/mon texte.md"
        };
        fs::create_dir(&data)?;
        fs::create_dir_all(source.join("notes"))?;
        fs::create_dir_all(source.join("src"))?;
        fs::write(source.join(target), "avant")?;
        fs::write(source.join("autre.md"), "intact")?;
        fs::write(source.join("src/calcul.rs"), "fn calculer() -> u8 { 37 }")?;
        if node {
            fs::create_dir_all(source.join("node_modules/paquet"))?;
            fs::write(
                source.join("node_modules/paquet/index.js"),
                "module.exports=1;",
            )?;
            fs::write(
                source.join("package.json"),
                r#"{"dependencies":{"paquet":"file:./paquet"}}"#,
            )?;
        }
        let p = Project::open(&data, &source)?;
        let db = Storage::open(&data)?;
        let token = CancellationToken::new();
        let bridge = bridge::mock();
        let mock = Atelier::default();
        let mut t = Turn::new(String::new(), request.into(), Mode::Dev, Model::Small);
        t.web = true;
        t.thinking = true;
        t.checkpoint.project = p.id.clone();
        db.begin(&t, "")?;
        let mut agent = Agent::new(&mock, &mut t, &token, &db, &bridge, &data, String::new())?;
        assert!(!agent.needs_documentation());
        let mut expected = extended::project_sources(&p, &token)?;
        develop(&mut agent, &p, false).await?;
        if request.starts_with("Corrige") {
            expected.insert(target.into(), "après".into());
            assert_eq!(agent.turn.extra["attempts"], 1);
            assert_eq!(agent.turn.checkpoint.workspace["proof"]["blocked"], true);
            assert!(
                agent
                    .turn
                    .answer
                    .contains(if node { "node_modules" } else { "Aucun profil" })
            );
        } else {
            assert!(agent.turn.files.is_empty());
            assert!(mock.0.lock().unwrap()[1].contains("fn calculer() -> u8 { 37 }"));
        }
        assert_eq!(mock.0.lock().unwrap().len(), 2);
        let late = change(
            "autre.md",
            expected.get("autre.md"),
            &json!({"original":"intact", "contenu":"interdit"}),
        )?;
        assert!(save(&mut agent, &p, &expected, vec![late], 2).is_err());
        assert_eq!(
            fingerprint(&extended::project_sources(&p, &token)?),
            fingerprint(&expected)
        );
        assert_eq!(fs::read_to_string(source.join("autre.md"))?, "intact");
    }
    Ok(())
}

#[test]
fn test_verrouille_invalide_la_revision_jusqua_liberation() -> Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    let tmp = tempfile::tempdir()?;
    let data = tmp.path().join("profil");
    let source = tmp.path().join("sources");
    fs::create_dir(&data)?;
    fs::create_dir(&source)?;
    fs::write(source.join("test_un.py"), "assert 1")?;
    let file = source.join("test_deux.py");
    fs::write(&file, "assert 2")?;
    fs::write(source.join("image.png"), [255, 0])?;
    let p = Project::open(&data, &source)?;
    let token = CancellationToken::new();
    let initial = checked_revision(&p, &token)?;
    let lock = fs::OpenOptions::new().read(true).share_mode(0).open(file)?;
    let err = checked_revision(&p, &token).unwrap_err();
    assert!(err.to_string().contains("test_deux.py"), "{err:#}");
    let visible = extended::searchable_sources(&p, &token)?;
    assert_eq!(visible.len(), 1);
    assert!(visible.contains_key("test_un.py"));
    drop(lock);
    assert_eq!(extended::project_sources(&p, &token)?.len(), 2);
    assert_eq!(checked_revision(&p, &token)?, initial);
    Ok(())
}

#[tokio::test]
async fn synthese_interrompue_reutilise_les_sorties_sans_lancer_de_processus() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let data = tmp.path().join("profil");
    let source = tmp.path().join("projet");
    fs::create_dir(&data)?;
    fs::create_dir(&source)?;
    let p = Project::open(&data, &source)?;
    let line = "echo diagnostic";
    let receipt = json!({"state":"finished","line":line,"code":9,
        "results":[{"line":line,"code":9,"text":"sortie-conservée"}]});
    let workspace = json!({"plan":{"action":"terminal","commande":line},"command":receipt});
    let (db, p, mut t) = rouvrir_mission(&data, &p, workspace)?;
    let mock = Atelier::default();
    let token = CancellationToken::new();
    let bridge = bridge::mock();
    let mut a = Agent::new(&mock, &mut t, &token, &db, &bridge, &data, String::new())?;
    develop(&mut a, &p, true).await?;
    assert_eq!(mock.0.lock().unwrap().len(), 1);
    assert!(t.answer.contains("sortie-conservée") && t.answer.contains("code 9"));
    assert!(t.answer.contains("Synthèse du résultat enregistré"));
    assert_eq!(db.turn(&t.id)?.checkpoint.workspace["command"], receipt);
    assert!(!t.steps.iter().any(|s| s.contains(line)));
    assert!(bridge.pending_test().is_none());
    Ok(())
}

#[tokio::test]
async fn relecture_confirme_le_cas_ou_conserve_la_revision() -> Result<()> {
    struct Reviewer(&'static str, Mutex<usize>);
    impl Brain for Reviewer {
        fn context(&self) -> u32 {
            8192
        }
        async fn generate(
            &self,
            prompt: &Prompt,
            _: &CancellationToken,
            _: impl FnMut(&str) + Send,
        ) -> Result<Answer> {
            let mut n = self.1.lock().unwrap();
            *n += 1;
            assert!(
                !prompt.messages[0]["content"]
                    .as_str()
                    .unwrap()
                    .contains("Style personnel")
            );
            let data = prompt.messages[1]["content"].as_str().unwrap();
            assert!(data.contains("Essai avec b=0"));
            let answer = match *n {
                1 => {
                    json!({"defauts":[{"demande":"additionner", "fichier":"src.py", "ligne":"return a - b", "symptome":"Soustraction"}]})
                }
                2 => {
                    assert!(data.contains("src.py, ligne 2"));
                    json!({"cas":self.0})
                }
                _ => bail!("Nouvelle relecture inattendue"),
            };
            Ok(Answer {
                text: answer.to_string(),
                ..Default::default()
            })
        }
    }
    let src = Sources::from([(
        "src.py".into(),
        "def somme(a,b):\n    return a - b\n".into(),
    )]);
    let proof = verify::Proof {
        passed: 1,
        checks: vec!["Essai avec b=0".into()],
        ..Default::default()
    };
    for case in ["", "2 et 1 donnent 1 au lieu de 3"] {
        let tmp = tempfile::tempdir()?;
        let db = Storage::open(tmp.path())?;
        let mut t = Turn::new(
            String::new(),
            "Je veux additionner".into(),
            Mode::Dev,
            Model::Small,
        );
        t.thinking = true;
        t.checkpoint.preferences = Some(crate::preferences::Style {
            general: "Style personnel".into(),
            ..Default::default()
        });
        db.begin(&t, "")?;
        let token = CancellationToken::new();
        let bridge = bridge::mock();
        let brain = Reviewer(case, Mutex::new(0));
        let mut a = Agent::new(
            &brain,
            &mut t,
            &token,
            &db,
            &bridge,
            tmp.path(),
            String::new(),
        )?;
        let issue = review::check(&mut a, &src, &proof, 1).await?;
        assert_eq!(issue.is_none(), case.is_empty());
        assert_eq!(a.calls, 2);
    }
    Ok(())
}

// J'enregistre une mission encore active, puis je rouvre le profil comme après
// une fermeture brutale. La reprise conserve le point de contrôle du parent.
fn rouvrir_mission(
    data: &Path,
    projet: &Project,
    workspace: Value,
) -> Result<(Storage, Project, Turn)> {
    let mut t = Turn::new(
        String::new(),
        "Poursuis le travail".into(),
        Mode::Dev,
        Model::Small,
    );
    t.thinking = true;
    t.checkpoint.version = 1;
    t.checkpoint.project = projet.id.clone();
    t.checkpoint.workspace = workspace;
    // Deux appels restent possibles pour détecter une proposition indue, sans
    // lancer de cycle de correction après le contrôle d'un document seul.
    t.checkpoint.calls = 70;
    Storage::open(data)?.begin(&t, "")?;
    let db = Storage::open(data)?;
    let old = db.turn(&t.id)?;
    assert_eq!(old.status, "interrupted");
    assert!(old.can_resume());
    let p = Project::load(data, &old.checkpoint.project)?;
    let mut next = Turn::new(old.thread, old.input, old.mode, old.model);
    next.thinking = old.thinking;
    next.checkpoint = old.checkpoint;
    next.checkpoint.parent = old.id;
    db.begin(&next, &next.thread)?;
    Ok((db, p, next))
}

#[tokio::test]
async fn reprise_commande_indeterminee_sans_rejeu() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let data = tmp.path().join("profil");
    let source = tmp.path().join("projet");
    fs::create_dir(&data)?;
    fs::create_dir(&source)?;
    let p = Project::open(&data, &source)?;
    let line = "echo diagnostic";
    let command = json!({"state":"pending","line":line,"results":[{"line":"echo avant","code":0,"text":"avant"}]});
    let workspace = json!({"plan":{"action":"terminal","commande":line},"command":command});
    let (db, p, mut t) = rouvrir_mission(&data, &p, workspace)?;
    let mock = Script::default();
    let token = CancellationToken::new();
    let bridge = bridge::mock();
    let mut a = Agent::new(&mock, &mut t, &token, &db, &bridge, &data, String::new())?;
    let err = develop(&mut a, &p, false).await.unwrap_err();
    assert!(
        err.to_string().contains("commande a déjà été tentée"),
        "{err}"
    );
    assert!(mock.0.lock().unwrap().is_empty());
    assert!(!t.steps.iter().any(|s| s.contains(line)));
    assert_eq!(db.turn(&t.id)?.checkpoint.workspace["command"], command);
    Ok(())
}

#[tokio::test]
async fn reprise_patch_deja_applique_sans_reecriture() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let data = tmp.path().join("profil");
    let source = tmp.path().join("projet");
    fs::create_dir(&data)?;
    fs::create_dir(&source)?;
    let p = Project::open(&data, &source)?;
    let path = "notice.md";
    let body = "Version corrigée\n";
    let after = fingerprint(&Sources::from([(path.into(), body.into())]));
    let update = change(path, None, &json!({"original":"","contenu":body}))?;
    let patch = p.apply(&data, vec![update])?;
    // Les fichiers sont déjà écrits, mais la confirmation de leur relecture
    // n'est pas encore enregistrée dans SQLite.
    let workspace = json!({
        "plan":{"action":"develop","objectif":"Corriger la notice","fichiers":[path],"interface":false},
        "pending":{"before":fingerprint(&Sources::new()),"after":after,"paths":[path]}
    });
    let (db, p, mut t) = rouvrir_mission(&data, &p, workspace)?;
    let mock = Script::default();
    let token = CancellationToken::new();
    let bridge = bridge::mock();
    let mut a = Agent::new(&mock, &mut t, &token, &db, &bridge, &data, String::new())?;
    develop(&mut a, &p, false).await?;
    assert!(mock.0.lock().unwrap().is_empty());
    assert!(t.files.is_empty());
    assert_eq!(fs::read_to_string(source.join(path))?, body);
    assert_eq!(p.last_patch(&data)?, patch);
    assert_eq!(t.checkpoint.workspace["proof"]["revision"], after);
    assert_eq!(t.extra["verified"], false);
    Ok(())
}

#[test]
fn contrats_python_avant_les_extraits_de_fenetre() {
    let src = Sources::from([
        ("main.py".to_owned(), "x".repeat(9000)),
        (
            "module/test_ancien.py".to_owned(),
            "def test_perime(): pass".to_owned(),
        ),
        (
            "module/metier.py".to_owned(),
            format!(
                "class Depot:\n    def regler(self, montant):\n        {}\n        if montant < 0: raise ValueError('refus')\n        return self.solde\n",
                "#".repeat(4400)
            ),
        ),
    ]);
    let part = python_context(&src, "Écris les tests", 500);
    for wanted in [
        "module/metier.py",
        "def regler",
        "raise ValueError",
        "return self.solde",
    ] {
        assert!(part.contains(wanted), "{part}");
    }
    assert!(!part.contains("test_perime"));
    assert!(part.chars().count() <= 500);
}

#[tokio::test]
#[ignore = "Tests Node puis lancement du vrai point d'entrée sous Windows"]
async fn node_sur_disque() -> Result<()> {
    let tmp = tempfile::tempdir_in(std::env::current_dir()?.join("target"))?;
    let data = tmp.path().join("Profil");
    let dir = tmp.path().join("Projet");
    fs::create_dir(&dir)?;
    let db = Storage::open(&data)?;
    let p = Project::open(&data, &dir)?;
    let mut t = Turn::new(
        "".into(),
        "Vérifie le projet Node".into(),
        Mode::Dev,
        Model::Small,
    );
    t.thinking = false;
    t.checkpoint.project = p.id.clone();
    t.checkpoint.workspace = json!({});
    db.begin(&t, "")?;
    let b = bridge::mock();
    let token = CancellationToken::new();
    let mut a = Agent::new(&Blocs, &mut t, &token, &db, &b, &data, String::new())?;
    let src=Sources::from([
        ("index.js".into(),"function carre(x){return x*x}\nmodule.exports=carre;\nif(require.main===module)console.log('Calcul '+carre(13));".into()),
        ("calcul.test.js".into(),"const {test}=require('node:test'),assert=require('node:assert/strict'),carre=require('./index.js');\ntest('negatif',()=>assert.equal(carre(-9),81));\ntest('zero',()=>assert.equal(carre(0),0));".into()),
        ("test/été & carré.mjs".into(),"import test from 'node:test';import assert from 'node:assert/strict';import carre from '../index.js';test('positif',()=>assert.equal(carre(4),16));".into())
    ]);
    let tools = system::prerequisites::prepare(&mut a, &p, false, &src, 1).await?;
    assert!(tools.iter().any(|entry| entry.contains("Node.js")));
    let proof = verify::check(&mut a, &src, 1, false).await?;
    assert!(proof.success() && proof.passed == 3, "{}", proof.issue);
    assert!(proof.checks.iter().any(|s| s.contains("Calcul 169")));
    Ok(())
}
impl Brain for Diagnostic {
    fn context(&self) -> u32 {
        8192
    }
    async fn generate(
        &self,
        p: &Prompt,
        _: &CancellationToken,
        _: impl FnMut(&str) + Send,
    ) -> Result<Answer> {
        let mut n = self.0.lock().unwrap();
        *n += 1;
        let prompt = p.messages[1]["content"].as_str().unwrap();
        assert!(prompt.contains("recette-13"));
        if *n == 2 {
            assert!(prompt.contains("recette-27"));
        }
        Ok(Answer {
            text: json!({"bilan":"Message observé","commande":"echo recette-27"}).to_string(),
            ..Default::default()
        })
    }
}

#[tokio::test]
#[ignore = "Vraie commande interactive et cache Cargo privé dans AppContainer"]
async fn reprise_terminal_et_cache_cargo_isoles() -> Result<()> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    struct Synthese;
    impl Brain for Synthese {
        fn context(&self) -> u32 {
            8192
        }
        async fn generate(
            &self,
            prompt: &Prompt,
            _: &CancellationToken,
            _: impl FnMut(&str) + Send,
        ) -> Result<Answer> {
            let task = prompt.messages[1]["content"].as_str().unwrap();
            assert!(task.contains("sortie-conservee"));
            if !task.contains("Résultats enregistrés") {
                bail!("Coupure simulée pendant la synthèse");
            }
            Ok(Answer {
                text: json!({"bilan":"Relecture terminée"}).to_string(),
                ..Default::default()
            })
        }
    }

    let tmp = tempfile::tempdir_in(std::env::current_dir()?.join("target"))?;
    let data = tmp.path().join("profil");
    let source = tmp.path().join("sources");
    fs::create_dir(&data)?;
    fs::create_dir(&source)?;
    let p = Project::open(&data, &source)?;
    let token = CancellationToken::new();
    let mut bridge = bridge::mock();
    let launches = Arc::new(AtomicUsize::new(0));
    let counter = launches.clone();
    bridge.emit = Arc::new(move |event| {
        if event["output"] == "\n> echo sortie-conservee\n" {
            counter.fetch_add(1, Ordering::SeqCst);
        }
    });
    let db = Storage::open(&data)?;
    let mut t = Turn::new(
        String::new(),
        "Lance la commande et explique sa sortie".into(),
        Mode::Dev,
        Model::Small,
    );
    t.thinking = true;
    t.checkpoint.version = 1;
    t.checkpoint.project = p.id.clone();
    t.checkpoint.workspace =
        json!({"plan":{"action":"terminal","commande":"echo sortie-conservee"}});
    db.begin(&t, "")?;
    let mut a = Agent::new(
        &Synthese,
        &mut t,
        &token,
        &db,
        &bridge,
        &data,
        String::new(),
    )?;
    let interrupted = terminal_action(&mut a, &p, false, "echo sortie-conservee")
        .await
        .unwrap_err();
    assert!(
        interrupted.to_string().contains("Coupure simulée"),
        "{interrupted:#}"
    );
    let reopened = Storage::open(&data)?;
    let old = reopened.turn(&t.id)?;
    assert!(old.can_resume());
    let result = &old.checkpoint.workspace["command"]["results"][0];
    assert_eq!(result["code"], 0);
    assert!(
        result["text"]
            .as_str()
            .unwrap()
            .contains("sortie-conservee")
    );
    let mut next = Turn::new(old.thread, old.input, old.mode, old.model);
    next.checkpoint = old.checkpoint;
    next.checkpoint.parent = old.id;
    next.thinking = true;
    reopened.begin(&next, &next.thread)?;
    let mut a = Agent::new(
        &Synthese,
        &mut next,
        &token,
        &reopened,
        &bridge,
        &data,
        String::new(),
    )?;
    develop(&mut a, &p, false).await?;
    assert!(a.turn.answer.contains("Relecture terminée"));
    assert_eq!(launches.load(Ordering::SeqCst), 1);

    // serde_json est disponible pour compiler Issou, mais le terminal isolé
    // démarre avec un CARGO_HOME vide et sans accès au registre distant.
    let src = Sources::from([
        ("Cargo.toml".into(), "[package]\nname='essai'\nversion='1.0.0'\nedition='2021'\n[dependencies]\nserde_json='1'\n".into()),
        ("src/lib.rs".into(), "#[test] fn lire() { assert!(serde_json::Value::Null.is_null()); }".into()),
    ]);
    let proof = verify::check(&mut a, &src, 1, false).await?;
    assert!(
        proof.blocked && proof.issue.contains("hors ligne") && proof.issue.contains("serde_json"),
        "{}",
        proof.issue
    );
    assert_eq!(a.calls, 1);
    Ok(())
}

#[tokio::test]
#[ignore = "Vraies commandes Windows sur une copie isolée"]
async fn commandes_successives_sans_double_execution() -> Result<()> {
    let tmp = tempfile::tempdir_in(std::env::current_dir()?.join("target"))?;
    let sources = tmp.path().join("Projet");
    let data = tmp.path().join("Profil");
    fs::create_dir(&sources)?;
    fs::create_dir(&data)?;
    let p = Project::open(&data, &sources)?;
    let db = Storage::open(&data)?;
    let mut t = Turn::new(
        "".into(),
        "Lance la commande et explique les deux résultats.".into(),
        Mode::Dev,
        Model::Small,
    );
    t.thinking = true;
    t.checkpoint.project = p.id.clone();
    t.checkpoint.workspace = json!({});
    db.begin(&t, "")?;
    let fake = Diagnostic(Mutex::new(0));
    let token = CancellationToken::new();
    let b = bridge::mock();
    let mut a = Agent::new(&fake, &mut t, &token, &db, &b, &data, String::new())?;
    terminal_action(&mut a, &p, false, "echo recette-13").await?;
    assert_eq!(
        a.turn.checkpoint.workspace["command"]["results"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert!(a.turn.answer.contains("recette-27"));
    assert!(a.turn.info.contains("sans répétition"));
    assert!(
        terminal_action(&mut a, &p, false, "echo non")
            .await
            .is_err()
    );
    Ok(())
}

#[test]
fn plage_visible_seulement_et_conservation_des_lignes() -> Result<()> {
    let file = "manuel\r\nsuite\r\n    fin\r\naprès\r\n".to_string();
    let edit = |start: usize, end: usize, body: &str| {
        range_edit(
            &file,
            2,
            3,
            &json!({"debut":start,"fin":end,"contenu":body}),
        )
    };
    let value = edit(2, 3, "correction\n    fin\n")?;
    assert_eq!(
        change("a.py", Some(&file), &value)?.content.unwrap(),
        "manuel\r\ncorrection\r\n    fin\r\naprès\r\n"
    );
    assert!(edit(1, 3, "invisible").is_err());
    assert!(edit(3, 2, "inversé").is_err());
    assert!(edit(2, 4, "hors extrait").is_err());
    assert!(edit(2, 3, "2 | code").is_err());
    Ok(())
}
#[test]
fn refus_assertions_vides_avec_le_meme_nombre_de_tests() {
    for (before, after) in [
        ("self.assertEqual(total, 3)", "self.assertEqual(3, 3)"),
        ("assert_eq!(valeur, 42);", "assert_eq!(valeur, valeur);"),
        ("assert.ok(output)", "assert.ok(true)"),
        (
            "self.assertTrue(result)",
            "self.assertTrue(True, 'aucune vérification')",
        ),
    ] {
        assert!(
            change(
                "tests.txt",
                Some(&before.to_owned()),
                &json!({"original":before,"contenu":after})
            )
            .is_err()
        );
    }
}

#[test]
fn patch_windows_exact_sans_effacer_les_tests() -> Result<()> {
    let source = "test(é)\r\n    début\r\n    fin\r\n".to_owned();
    let candidate = |before: &str, after: &str| {
        change(
            "a.js",
            Some(&source),
            &json!({"original":before,"contenu":after}),
        )
    };
    let patch = candidate("    début\n    fin", "    entrée\n    sortie")?;
    assert_eq!(
        patch.content.unwrap(),
        "test(é)\r\n    entrée\r\n    sortie\r\n"
    );
    assert!(candidate("test(é)", "test.skip(é)").is_err());
    assert!(candidate("test(é)", "// ignoré").is_err());
    assert!(candidate(" ", "a").is_err());
    assert!(candidate("entrée", "fin").is_err());
    assert!(candidate("fin", "fin").is_err());
    assert!(candidate("t", "z").is_err());
    Ok(())
}

#[derive(Default)]
struct Blocs;
impl Brain for Blocs {
    fn context(&self) -> u32 {
        4096
    }
    async fn generate(
        &self,
        p: &Prompt,
        _: &CancellationToken,
        _: impl FnMut(&str) + Send,
    ) -> Result<Answer> {
        let input = p.messages[1]["content"].as_str().unwrap();
        Ok(Answer {
            text: if input == "fragment" {
                "<<<SOURCE>>>\nx=1".into()
            } else {
                "<<<SOURCE>>>\nx=1\n<<<FIN>>>".into()
            },
            truncated: input == "coupe",
            ..Default::default()
        })
    }
}
#[tokio::test]
async fn bloc_source_incomplet_refuse() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Storage::open(dir.path())?;
    let mut t = Turn::new(
        "".into(),
        "Crée un module Python".into(),
        Mode::Dev,
        Model::Small,
    );
    db.begin(&t, "")?;
    let token = CancellationToken::new();
    let b = bridge::mock();
    let mut a = Agent::new(&Blocs, &mut t, &token, &db, &b, dir.path(), String::new())?;
    assert!(a.source_block("source", "fragment").await.is_err());
    assert!(a.source_block("source", "coupe").await.is_err());
    assert_eq!(a.source_block("source", "normal").await?, "x=1\n");
    Ok(())
}

#[derive(Default)]
struct Script(Mutex<Vec<String>>);
impl Brain for Script {
    fn context(&self) -> u32 {
        8192
    }
    async fn generate(
        &self,
        p: &Prompt,
        _: &CancellationToken,
        _: impl FnMut(&str) + Send,
    ) -> Result<Answer> {
        let mut calls = self.0.lock().unwrap();
        calls.push(format!("{:?}", p.messages));
        let answer = match calls.len() {
            1 => {
                json!({"action":"develop","objectif":"Additionner","fichiers":["main.py","test_main.py"],"criteres":["2+3 donne 5"],"commande":"","interface":false})
            }
            2 => json!({"contenu":"def addition(a, b):\n    return a - b\n"}),
            3 => {
                json!({"contenu":"import unittest\nfrom main import addition\nclass TestCalcul(unittest.TestCase):\n    def test_somme(self):\n        self.assertEqual(addition(2, 3), 5)\n"})
            }
            4 => json!({"cause":"La soustraction est incorrecte","fichiers":["main.py"]}),
            5 => json!({"original":"return a - b","contenu":"return a + b"}),
            6 => json!({"defauts":[]}),
            _ => bail!("Nouvel appel inattendu"),
        };
        Ok(Answer {
            text: answer.to_string(),
            ..Default::default()
        })
    }
}

#[tokio::test]
#[ignore = "Exécute le Python embarqué dans deux copies Windows isolées"]
async fn boucle_reelle_echec_et_rectification() -> Result<()> {
    let tmp = tempfile::tempdir_in("target")?;
    let dir = tmp.path().canonicalize()?;
    let source = dir.join("sources");
    let data = dir.join("essai");
    fs::create_dir(&source)?;
    fs::create_dir(&data)?;
    let p = Project::open(&data, &source)?;
    let db = Storage::open(&data)?;
    let mut t = Turn::new(
        "".into(),
        "Crée une fonction d’addition.".into(),
        Mode::Dev,
        Model::Small,
    );
    t.thinking = true;
    t.web = false;
    t.checkpoint.project = p.id.clone();
    t.checkpoint.version = 1;
    db.begin(&t, "")?;
    let mock = Script::default();
    let token = CancellationToken::new();
    let bridge = bridge::mock();
    let mut a = Agent::new(&mock, &mut t, &token, &db, &bridge, &data, String::new())?;
    develop(&mut a, &p, false).await?;
    {
        let calls = mock.0.lock().unwrap();
        assert!(calls[3].contains("AssertionError"), "{}", calls[3]);
        assert!(calls[4].contains("soustraction"));
    }
    assert_eq!(t.extra["checks"][0]["ok"], false);
    assert_eq!(t.extra["checks"][1]["ok"], true, "{}", t.info);
    assert_eq!(t.extra["tests"], 1);
    assert_eq!(t.extra["verified"], true);
    assert_eq!(t.extra["launch"], "python");
    let replay = || {
        let (_, rx) = std::sync::mpsc::channel();
        manual(
            &data,
            &p,
            true,
            "ne doit jamais partir",
            &bridge,
            &t.id,
            &token,
            rx,
            Arc::new(|_| {}),
            Some(&t),
        )
    };
    assert_eq!(replay().await?, 0);
    assert_eq!(
        t.files
            .iter()
            .filter(|f| f.name.ends_with(".patch"))
            .count(),
        2
    );
    assert_eq!(
        fs::read_to_string(source.join("main.py"))?,
        "def addition(a, b):\n    return a + b\n"
    );
    fs::write(source.join("main.py"), "print('modification')")?;
    assert!(
        replay()
            .await
            .unwrap_err()
            .to_string()
            .contains("sources ont changé")
    );
    Ok(())
}
