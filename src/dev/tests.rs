use super::*;
use crate::{bridge, model::Model, runtime::Engine, storage::Storage};
use std::sync::Arc;

#[test]
fn demande_polie_et_question_sur_la_creation_dans_dev() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let db = Storage::open(tmp.path())?;
    let b = bridge::mock();
    let token = CancellationToken::new();
    for (input, documentary) in [
        ("Peux-tu créer un convertisseur Python ?", false),
        ("Pourrais-tu me créer un convertisseur Python ?", false),
        ("Crée un convertisseur Python ?", false),
        ("Comment créer un convertisseur Python ?", true),
        ("Explique la fonction calculer dans src/calcul.rs", true),
        ("Crée un plan de correction sans rien modifier", true),
    ] {
        let mut turn = Turn::new(String::new(), input.into(), Mode::Dev, Model::Small);
        turn.web = true;
        db.begin(&turn, "")?;
        let brain = Scenarios::new(vec![]);
        let agent = Agent::new(
            &brain,
            &mut turn,
            &token,
            &db,
            &b,
            tmp.path(),
            String::new(),
        )?;
        assert_eq!(agent.documentary_request(), documentary, "{input}");
        if input.contains("src/calcul.rs") {
            assert!(!agent.needs_documentation());
        }
    }
    Ok(())
}
#[test]
fn sources_limitees_et_versions() -> Result<()> {
    let empty = Files::new();
    for bad in [
        "../mon.py",
        "con.py",
        "a.dll",
        "../a/evil.py",
        "main.exe",
        "C:/main.py",
        "packages/a.py",
        "setup.bat",
    ] {
        assert!(apply_changes(&empty,&json!({"fichiers":[{"nom":"main.py","contenu":"pass"},{"nom":bad,"contenu":"pass"}]})).is_err())
    }
    let first = apply_changes(
        &empty,
        &json!({"fichiers":[{"nom":"main.py","contenu":"pass"}]}),
    )?;
    let next = apply_changes(
        &first,
        &json!({"fichiers":[{"nom":"main.py","contenu":"print(1)"}]}),
    )?;
    assert_eq!(changes(&first, &next)[0]["removed"], 1);
    assert_eq!(first["main.py"], "pass");
    let diff = changes(
        &Files::from([("a.py".into(), "a\nx\nx\nb\ny\nc".into())]),
        &Files::from([("a.py".into(), "a\nx\nb\nz\nc".into())]),
    );
    assert_eq!(diff[0]["added"], 1);
    assert_eq!(diff[0]["removed"], 2);
    assert_eq!(diff[0]["patch"][0], "-    3   x");
    assert_eq!(diff[0]["patch"][2], "+    4   z");
    assert!(entry_is_test(&Files::from([(
        "main.py".into(),
        "import unittest\nunittest.main()".into()
    )])));
    assert!(!entry_is_test(&next));
    let d = tempfile::tempdir()?;
    let mut turn = Turn::new("".into(), "Projet".into(), Mode::Dev, Model::Small);
    deliver(d.path(), &mut turn, &next)?;
    assert_eq!(read_program(d.path(), &turn)?, next);
    assert!(deliver(d.path(), &mut turn, &first).is_err());
    Ok(())
}
#[tokio::test]
#[ignore = "Vrai Qwen et Python sous AppContainer"]
async fn developpement_reel() -> Result<()> {
    let dir = std::env::current_dir()?
        .join("target")
        .join("volume test é");
    fs::create_dir_all(&dir)?;
    let d = tempfile::tempdir_in(&dir)?;
    let db = Storage::open(d.path())?;
    let mut t=Turn::new("".into(),"Crée un petit programme Python qui convertit des degrés Celsius en Fahrenheit avec une fonction convertir(c) et des tests de zéro, du gel et d'une température négative. Utilise uniquement la bibliothèque standard et affiche des exemples.".into(),Mode::Dev,Model::Small);
    t.thinking = true;
    db.begin(&t, "")?;
    let c = CancellationToken::new();
    let mut b = bridge::mock();
    b.emit = Arc::new(|msg| println!("{}", msg["label"]));
    let mut engine = Engine::default();
    let mp = model::discover()?;
    let server = engine.ready(&mp, 8192, false, &c, Arc::new(|_| {})).await?;
    let mut agent = Agent::new(server, &mut t, &c, &db, &b, &dir, "".into())?;
    tokio::time::timeout(std::time::Duration::from_secs(340), develop(&mut agent)).await??;
    println!(
        "{} {} · {}",
        agent.turn.answer, agent.turn.info, agent.turn.extra["checks"]
    );
    assert_eq!(agent.turn.extra["tested"], true);
    let code = read_program(&dir, agent.turn)?;
    assert!(code.values().any(|s| s.contains("def convertir(")));
    assert!(!entry_is_test(&code));
    let result = rerun(&dir, agent.turn, Entry::Main, RunInput::default(), &c).await?;
    println!("{result}");
    assert!(result.starts_with("Code de sortie 0"));
    assert!(result.contains("32") || result.contains("-40"));
    Ok(())
}

#[test]
fn refuser_entrees_invalides() -> Result<()> {
    let dir = tempfile::tempdir()?;
    for args in [
        vec!["\0".into()],
        vec!["x".into(); 49],
        vec!["x".repeat(1025)],
    ] {
        assert!(
            RunInput {
                args,
                stdin: String::new()
            }
            .write(dir.path())
            .is_err()
        )
    }
    assert!(
        RunInput {
            args: vec![],
            stdin: "x".repeat(32001)
        }
        .write(dir.path())
        .is_err()
    );
    assert_eq!(fs::read_dir(dir.path())?.count(), 0);
    Ok(())
}

#[tokio::test]
#[ignore = "Vrai Python AppContainer, entrées littérales et interface Tk locale éphémère"]
async fn entree_console_et_tk() -> Result<()> {
    let dir = std::env::current_dir()?
        .join("target")
        .join("volume test é");
    let file = Files::from([(
        "main.py".into(),
        r#"import sys
import tkinter as tk
print(sys.argv[1])
print(sys.argv[2])
print(input() + ' / ' + input())
root=tk.Tk()
root.withdraw()
tk.Label(root, text='Essai').pack()
root.update_idletasks()
print('Tk prêt')
root.destroy()
"#
        .into(),
    )]);
    let input = RunInput {
        args: vec!["été en forêt".into(), r#"" & ; ' aucun shell"#.into()],
        stdin: "mélange\n42".into(),
    };
    let run = execute(
        &dir,
        &file,
        &[],
        Entry::Main,
        input,
        &CancellationToken::new(),
    )
    .await?;
    println!("{}", run.text);
    assert!(run.text.contains("été en forêt"));
    assert!(run.text.contains(r#"" & ; ' aucun shell"#));
    assert!(run.text.contains("mélange / 42"));
    assert!(run.text.contains("Tk prêt"));
    assert_eq!(run.code, 0);
    Ok(())
}

#[tokio::test]
#[ignore = "Vrai Python AppContainer avec projet simulé, première réponse erronée"]
async fn correction_trieur_photos() -> Result<()> {
    use crate::runtime::{Answer, Prompt};
    use std::{collections::VecDeque, sync::Mutex};
    struct Propositions(Mutex<VecDeque<Value>>);
    impl Brain for Propositions {
        fn context(&self) -> u32 {
            8192
        }
        async fn generate(
            &self,
            p: &Prompt,
            _: &CancellationToken,
            _: impl FnMut(&str) + Send,
        ) -> Result<Answer> {
            let mut queue = self.0.lock().unwrap();
            if queue.len() == 1 {
                ensure!(
                    p.messages[1]["content"]
                        .as_str()
                        .unwrap_or("")
                        .contains("AssertionError"),
                    "Le diagnostic n’a pas été transmis."
                );
            }
            Ok(Answer {
                text: queue
                    .pop_front()
                    .context("Plus de réponses simulées")?
                    .to_string(),
                ..Default::default()
            })
        }
    }
    let base = std::env::current_dir()?
        .join("target")
        .join("volume test é");
    let temp = tempfile::tempdir_in(&base)?;
    let db = Storage::open(temp.path())?;
    let token = CancellationToken::new();
    let b = bridge::mock();
    let mut turn = Turn::new(
        "".into(),
        "Classe ces noms de photos fictives par année. Ne perds pas les doublons.".into(),
        Mode::Dev,
        Model::Small,
    );
    turn.thinking = true;
    db.begin(&turn, "")?;
    let tests = r#"import unittest
from main import tri
class Essai(unittest.TestCase):
    def test_sans_date(self):
        self.assertEqual(tri(['photo.jpg']),{'sans-date':['photo.jpg']})
    def test_doublons(self):
        self.assertEqual(tri(['2026-a.jpg']*2),{'2026':['2026-a.jpg','2026-a.jpg']})
"#;
    let valid = r#"def tri(items):
    result = {}
    for nom in items:
        an = nom[:4] if nom[:4].isdigit() else 'sans-date'
        result.setdefault(an,[]).append(nom)
    return result
if __name__ == '__main__':
    print(tri(['2026-a.jpg'] * 2 + ['photo.jpg']))
"#;
    let brain = Propositions(Mutex::new(VecDeque::from([
        json!({"plan":"Tester le classement","cas":["Doublon","Sans date"]}),
        json!({"fichiers":[{"nom":"main.py","contenu":"def tri(items): return {}"},{"nom":"test_main.py","contenu":tests}],"paquets":[],"utilisation":"Classe les exemples."}),
        json!({"fichiers":[{"nom":"main.py","contenu":valid}],"paquets":[],"utilisation":"Classe les exemples."}),
    ])));
    let mut a = Agent::new(&brain, &mut turn, &token, &db, &b, &base, "".into())?;
    develop(&mut a).await?;
    assert_eq!(a.turn.extra["checks"][0]["ok"], false);
    assert_eq!(a.turn.extra["checks"][1]["ok"], true);
    assert_eq!(a.turn.extra["tested"], true);
    assert_eq!(read_program(&base, a.turn)?["test_main.py"], tests);
    let res = rerun(&base, a.turn, Entry::Main, RunInput::default(), &token).await?;
    assert!(res.contains("sans-date") && res.matches("2026-a.jpg").count() == 2);
    Ok(())
}

pub(super) const VIS_SOURCE: &str =
    "class Vis3D:\n    def __init__(self, screen):\n        self.screen = screen\n";
pub(super) const VIS_TESTS: &str = r#"import unittest
from main import Vis3D
class TestVis(unittest.TestCase):
    def test_initialisation(self):
        ecran = object()
        vis = Vis3D(ecran)
        self.assertIs(vis.screen, ecran)

    def test_sans_ecran(self):
        self.assertIsNone(Vis3D(None).screen)
"#;

pub(super) fn exemple(programme: &str, tests: &str) -> Files {
    Files::from([
        ("main.py".into(), programme.into()),
        ("test_main.py".into(), tests.into()),
    ])
}

pub(super) fn base_test() -> Result<PathBuf> {
    let dir = std::env::current_dir()?
        .join("target")
        .join("volume test é");
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

#[tokio::test]
#[ignore = "Interpréteur privé Python, vrai jeton AppContainer et scénarios synthétiques V05, V06 et V11"]
async fn diagnostic_vis_et_faux_succes() -> Result<()> {
    let root = base_test()?;
    let token = CancellationToken::new();
    let mauvais = VIS_TESTS.replace("vis = Vis3D(ecran)", "vis = Vis3D.__new__(Vis3D)");
    let mut origin = exemple(VIS_SOURCE, &mauvais);
    let initial = check_project(&root, &origin, &[], false, None, &token).await?;
    assert!(!initial.ok && !initial.tested);
    for indice in [
        "test_initialisation",
        "test_main.py",
        "AttributeError",
        "screen",
    ] {
        assert!(initial.summary.contains(indice), "{}", initial.summary);
    }
    origin = exemple(VIS_SOURCE, VIS_TESTS);
    let corrige = check_project(&root, &origin, &[], false, Some(&initial), &token).await?;
    assert!(
        corrige.ok && corrige.tested && corrige.started,
        "{}",
        corrige.summary
    );
    let mutation = exemple(
        &VIS_SOURCE.replace("self.screen = screen", "pass"),
        VIS_TESTS,
    );
    let casse = check_project(&root, &mutation, &[], false, Some(&corrige), &token).await?;
    assert!(!casse.ok && casse.summary.contains("AttributeError"));
    let lancement = exemple(
        &(VIS_SOURCE.to_owned()
            + "if __name__ == '__main__': raise RuntimeError('arrêt au lancement')\n"),
        VIS_TESTS,
    );
    let partiel = check_project(&root, &lancement, &[], false, Some(&corrige), &token).await?;
    assert!(
        partiel.tested
            && !partiel.started
            && !partiel.ok
            && partiel.summary.contains("RuntimeError")
    );
    let mut commentaires = vec![];
    for invalide in [
        "print('Issou-tests 4\\nOK')".to_owned(),
        "import module_entierement_absent".to_owned(),
        VIS_TESTS.replace("class TestVis", "@unittest.skip('ignoré')\nclass TestVis"),
        VIS_TESTS.replace("def test_initialisation", "def autre_methode"),
        VIS_TESTS.replace("self.assertIs(vis.screen, ecran)", "self.assertTrue(True)"),
        VIS_TESTS.replace("self.assertIs(vis.screen, ecran)", "pass"),
        VIS_TESTS.replace(
            "vis = Vis3D(ecran)",
            "print('x' * 150000)\n        vis = Vis3D.__new__(Vis3D)",
        ),
    ] {
        let candidat = exemple(VIS_SOURCE, &invalide);
        let rapport = check_project(&root, &candidat, &[], false, Some(&corrige), &token).await?;
        assert!(!rapport.ok && !rapport.tested, "{invalide}");
        if invalide.contains("150000") {
            assert!(rapport.summary.contains("AttributeError"));
            assert!(rapport.text.contains("tronqu"));
        }
        commentaires.push(rapport.summary);
    }
    println!("{commentaires:#?}");
    Ok(())
}

#[test]
fn deux_projets_et_une_modification() {
    for question in [
        "Crée une animation 3D d'un vis",
        "Crée une animation 3D d’un vis",
        "Crée-moi un nouveau programme",
        "Un nouveau projet de zéro",
    ] {
        assert!(separate_project(question), "{question}");
    }
    for question in [
        "Fais-la tourner deux fois plus vite",
        "Ajoute une animation à ce programme",
        "Crée une nouvelle fonction dans ce script",
        "Garde la même animation",
    ] {
        assert!(!separate_project(question), "{question}");
    }
}

async fn mesurer_fenetre(dir: &Path, t: &Turn, token: &CancellationToken) -> Result<Value> {
    let output = rerun(
        dir,
        t,
        Entry::Main,
        RunInput {
            args: vec!["--qualification".into()],
            ..Default::default()
        },
        token,
    )
    .await?;
    ensure!(
        output.starts_with("Code de sortie 0"),
        "Le lancement Tk a échoué. {output}"
    );
    let line = output
        .lines()
        .find_map(|s| s.strip_prefix("ISSOU_ATELIER "))
        .context("Mesures de la fenêtre absentes")?;
    let mesure: Value = serde_json::from_str(line)?;
    println!("Édition {} · {}", t.id, mesure);
    ensure!(
        mesure["pause"] == true
            && mesure["faces"].as_u64().unwrap_or_default() > 70
            && mesure["initial"]["images"].as_u64().unwrap_or_default() >= 3,
        "Mesure graphique insuffisante"
    );
    Ok(mesure)
}

#[tokio::test]
#[ignore = "Épreuve A, quatre demandes sur le 9B local et cinq ouvertures de la fenêtre Tk"]
async fn animation_quatre_demandes_9b() -> Result<()> {
    let dir = base_test()?;
    let essai = tempfile::tempdir_in(&dir)?;
    let db = Storage::open(essai.path())?;
    let token = CancellationToken::new();
    let mut b = bridge::mock();
    b.emit = Arc::new(|e| assert_ne!(e["type"], "permission"));
    let mut engine = Engine::default();
    let mp = model::discover()?;
    ensure!(
        mp.model == Model::Small,
        "Le scénario est réservé au modèle 9B existant."
    );
    let server = engine
        .ready(&mp, 8192, false, &token, Arc::new(|_| {}))
        .await?;
    let mut fil = String::new();
    let mut dernier = String::new();
    let mut mesures = Vec::new();
    let mut archives = Vec::new();
    for (i,prompt) in [
        "Crée en Python une animation 3D d’une vis filetée qui tourne et avance, avec pause et reprise.",
        "Double sa vitesse sans modifier sa forme.",
        "Ajoute un curseur de vitesse.",
        "Modernise l’interface et améliore les matériaux et les couleurs.",
    ].into_iter().enumerate(){
        let mut t=Turn::new(fil.clone(), prompt.into(),Mode::Dev,Model::Small);
        t.web=false;
        t.thinking=true;
        t.checkpoint.version=1;
        db.begin(&t,&fil)?;
        let mut agent=Agent::new(server,&mut t,&token,&db,&b,&dir,"".into())?;
        tokio::time::timeout(Duration::from_secs(340),develop(&mut agent)).await??;
        assert!(agent.calls>=2 && agent.turn.sources.is_empty());
        println!("Demande {} · {} appels · entrée estimée {} · sortie signalée {}",i+1,agent.calls,agent.turn.checkpoint.estimated_input,agent.turn.checkpoint.generated_tokens);
        assert_eq!(t.extra["base"],dernier);
        assert!(t.activity.iter().any(|e|e.role=="Esclave 2 · Architecte"));
        assert!(t.activity.iter().any(|e|e.role=="Esclave 6 · Testeur"));
        for key in ["animation","tested","started","behavior"] {
            assert_eq!(t.extra[key],true,"{key} · {}",t.info)
        }
        let scene=&t.extra["scene3d"];
        assert_eq!(scene["objet"],"vis");
        assert_eq!(scene["mouvement"],"vissage");
        assert_eq!(scene["curseur"],i>=2);
        assert_eq!(scene["moderne"],i==3);
        let mesure=mesurer_fenetre(&dir,&t,&token).await?;
        let pas=5.4/scene["tours"].as_f64().unwrap();
        assert!((mesure["initial"]["pas"].as_f64().unwrap()-pas).abs()<0.000001);
        if i>=2 {
            let vitesses=mesure["curseur"].as_array().unwrap();
            assert_eq!(vitesses.len(),2);
            assert!((vitesses[0]["tr_min"].as_f64().unwrap()-30.).abs()<=1.);
            assert!((vitesses[1]["tr_min"].as_f64().unwrap()-110.).abs()<=1.);
        }
        mesures.push(mesure);
        archives.push(t.files[0].clone());
        t.status="done".into();
        db.update(&t)?;
        dernier=t.id;
        fil=t.thread;
    }
    let vitesse = |i: usize| mesures[i]["initial"]["tr_min"].as_f64().unwrap();
    assert!((1.8..=2.2).contains(&(vitesse(1) / vitesse(0))));
    for i in [1, 2, 3] {
        assert_eq!(mesures[i]["geometrie"], mesures[0]["geometrie"]);
        assert_eq!(vitesse(i), vitesse(1));
    }
    assert_ne!(mesures[3]["fond"], mesures[2]["fond"]);
    assert_ne!(mesures[3]["materiau"], mesures[2]["materiau"]);
    drop(db);
    let reopened = Storage::open(essai.path())?;
    let last = reopened.turn(&dernier)?;
    for archive in &archives {
        policy::known_file(&dir, archive)?;
    }
    let replay = mesurer_fenetre(&dir, &last, &token).await?;
    for key in ["geometrie", "materiau", "fond"] {
        assert_eq!(replay[key], mesures[3][key]);
    }
    assert_eq!(replay["initial"]["tr_min"], mesures[3]["initial"]["tr_min"]);
    Ok(())
}

#[tokio::test]
#[ignore = "Vrai Qwen 3.5 9B et Python isolé, sans réseau ni éditeur"]
async fn animations_reelles() -> Result<()> {
    let dir = base_test()?;
    let d = tempfile::tempdir_in(&dir)?;
    let db = Storage::open(d.path())?;
    let token = CancellationToken::new();
    let mut b = bridge::mock();
    b.emit = Arc::new(|msg| {
        assert_ne!(msg["type"], "permission");
        if msg["type"] == "step" {
            println!("{}", msg["label"]);
        }
    });
    let mut engine = Engine::default();
    let mp = model::discover()?;
    ensure!(
        mp.model == Model::Small,
        "Le scénario est réservé au modèle 9B déjà présent."
    );
    let server = engine
        .ready(&mp, 8192, false, &token, Arc::new(|_| {}))
        .await?;
    let mut initial = Turn::new(
        "".into(),
        "Calcule la médiane".into(),
        Mode::Dev,
        Model::Small,
    );
    db.begin(&initial, "")?;
    let mediane = Files::from([
        (
            "main.py".into(),
            "from statistics import median\nprint(median([3,5,8]))\n".into(),
        ),
        (
            "mediane.txt".into(),
            "uniquement dans le premier projet".into(),
        ),
    ]);
    deliver(&dir, &mut initial, &mediane)?;
    initial.status = "done".into();
    initial.answer = "Programme de calcul de médiane".into();
    db.update(&initial)?;
    let mut preceding = None;
    for (prompt, objet) in [
        ("Crée une animation 3D d’un vis", "vis"),
        ("Fais-la tourner deux fois plus vite", "vis"),
        (
            "Crée une animation 3D d’un ressort qui se comprime",
            "ressort",
        ),
    ] {
        let mut t = Turn::new(
            initial.thread.clone(),
            prompt.into(),
            Mode::Dev,
            Model::Small,
        );
        t.web = false;
        t.thinking = true;
        t.checkpoint.version = 1;
        db.begin(&t, &initial.thread)?;
        let mut a = Agent::new(server, &mut t, &token, &db, &b, &dir, "".into())?;
        tokio::time::timeout(Duration::from_secs(300), develop(&mut a)).await??;
        ensure!(
            a.calls >= 2 && a.turn.sources.is_empty(),
            "Qwen doit construire la scène localement."
        );
        let code = read_program(&dir, &t)?;
        ensure!(
            !code.contains_key("mediane.txt"),
            "Le premier projet a contaminé le second."
        );
        println!("{} · {} · {}", t.id, t.extra["scene3d"], t.extra["checks"]);
        for key in ["animation", "tested", "started", "behavior"] {
            assert_eq!(t.extra[key], true, "{}", t.info)
        }
        assert_eq!(t.extra["scene3d"]["objet"], objet);
        if prompt.starts_with("Fais") {
            let (id, speed) = preceding.take().unwrap();
            assert_eq!(t.extra["base"], id);
            assert_eq!(t.extra["scene3d"]["vitesse"].as_u64(), Some(speed * 2));
        } else {
            assert_eq!(t.extra["base"], "");
        }
        let zip = policy::known_file(&dir, &t.files[0])?;
        let unpack = tempfile::tempdir_in(&dir)?;
        archive::unpack(File::open(&zip)?, unpack.path(), 300_000, &token, |_| true)?;
        for (nom, contenu) in &code {
            assert_eq!(fs::read_to_string(unpack.path().join(nom))?, *contenu)
        }
        let result = rerun(&dir, &t, Entry::Tests, RunInput::default(), &token).await?;
        assert!(result.starts_with("Code de sortie 0") && result.contains("Issou-tests 4"));
        let launch = rerun(
            &dir,
            &t,
            Entry::Main,
            RunInput {
                args: vec!["--verification".into()],
                ..Default::default()
            },
            &token,
        )
        .await?;
        assert!(launch.starts_with("Code de sortie 0") && launch.contains("Animation vérifiée"));
        println!("Version contrôlée · {}", zip.display());
        if preceding.is_none()
            && objet == "vis"
            && t.extra["base"] == ""
            && std::env::var("ISSOU_APERCU_3D").as_deref() == Ok("1")
        {
            println!("Ouverture de l’aperçu Tk pendant 20 secondes");
            let visible = rerun(
                &dir,
                &t,
                Entry::Main,
                RunInput {
                    args: vec!["--apercu".into()],
                    ..Default::default()
                },
                &token,
            )
            .await?;
            println!("{visible}");
            assert!(
                visible.starts_with("Code de sortie 0")
                    && visible.contains("Aperçu terminé")
                    && !visible.contains("Traceback")
            );
        }
        preceding = Some((
            t.id.clone(),
            t.extra["scene3d"]["vitesse"].as_u64().unwrap(),
        ));
        t.status = "done".into();
        db.update(&t)?;
    }
    assert_eq!(read_program(&dir, &initial)?, mediane);
    Ok(())
}

pub(super) struct Scenarios(std::sync::Mutex<std::collections::VecDeque<crate::runtime::Answer>>);
impl Scenarios {
    pub(super) fn new(reponses: Vec<Value>) -> Self {
        Self(std::sync::Mutex::new(
            reponses
                .into_iter()
                .map(|value| crate::runtime::Answer {
                    text: value.to_string(),
                    ..Default::default()
                })
                .collect(),
        ))
    }
}
impl Brain for Scenarios {
    fn context(&self) -> u32 {
        8192
    }
    async fn generate(
        &self,
        _: &crate::runtime::Prompt,
        _: &CancellationToken,
        _: impl FnMut(&str) + Send,
    ) -> Result<crate::runtime::Answer> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .pop_front()
            .expect("Appel du modèle non prévu"))
    }
}
fn exemple_vis(code: &str, tests: &str) -> Value {
    json!({"fichiers":[{"nom":"main.py","contenu":code},{"nom":"test_main.py","contenu":tests}],"paquets":[],"utilisation":"Lance la démo."})
}

#[tokio::test]
#[ignore = "Vrai Python AppContainer, tests et publication dans un dossier temporaire"]
async fn repondre_maintenant_dev_plan_edition_unique() -> Result<()> {
    use crate::runtime::{Answer, Prompt};
    struct Architecte(Scenarios);
    impl Brain for Architecte {
        fn context(&self) -> u32 {
            self.0.context()
        }
        async fn generate(
            &self,
            p: &Prompt,
            cancel: &CancellationToken,
            chunk: impl FnMut(&str) + Send,
        ) -> Result<Answer> {
            assert!(!p.thinking && !cancel.is_cancelled());
            self.0.generate(p, cancel, chunk).await
        }
        async fn generate_observed(
            &self,
            p: &Prompt,
            cancel: &CancellationToken,
            chunk: impl FnMut(&str) + Send,
            mut phase: impl FnMut(bool) + Send,
        ) -> Result<Answer> {
            if p.thinking {
                assert!(p.schema.is_some());
                phase(true);
                assert!(cancel.is_cancelled());
                anyhow::bail!("Plan interrompu avant le premier fragment")
            }
            self.generate(p, cancel, chunk).await
        }
    }
    let dir = tempfile::tempdir_in(base_test()?)?;
    let root = dir.path();
    let db = Storage::open(root)?;
    let mut t = Turn::new(
        "".into(),
        "Vérifier le constructeur".into(),
        Mode::Dev,
        Model::Small,
    );
    t.thinking = true;
    t.checkpoint.version = 1;
    db.begin(&t, "")?;
    let gate = crate::agent::AnswerNow::default();
    let click = gate.clone();
    let mut b = bridge::mock();
    b.emit = Arc::new(move |e| {
        if e["type"] == "activity" && e["canAnswerNow"] == true {
            let last = e["activity"].as_array().unwrap().last().unwrap();
            assert!(last["role"].as_str().unwrap().ends_with("Architecte"));
            click
                .request(last["seq"].as_u64().unwrap() as usize)
                .unwrap();
        }
    });
    let token = CancellationToken::new();
    let brain = Architecte(Scenarios::new(vec![
        json!({"plan":"Vérifier le constructeur","cas":["Avec écran","Sans écran"]}),
        exemple_vis(VIS_SOURCE, VIS_TESTS),
    ]));
    let mut a = Agent::new(&brain, &mut t, &token, &db, &b, root, "".into())?;
    a.answer_now = gate;
    develop(&mut a).await?;
    assert!(a.answer_now.accepted() && !token.is_cancelled() && a.turn.multi_agent());
    assert_eq!(a.calls, 3);
    assert_eq!(a.turn.extra["checks"].as_array().unwrap().len(), 1);
    assert_eq!(a.turn.extra["tested"], true);
    assert_eq!(a.turn.extra["started"], true);
    let project = read_program(root, a.turn)?;
    assert_eq!(project["main.py"], VIS_SOURCE);
    assert_eq!(project["test_main.py"], VIS_TESTS);
    let versions = root.join("Projets").join(&a.turn.thread);
    assert_eq!(fs::read_dir(&versions)?.count(), 1);
    assert_eq!(
        fs::read_dir(versions.join(&a.turn.id))?.count(),
        project.len() + 1
    );
    assert_eq!(a.turn.files.iter().filter(|f| f.kind == "zip").count(), 1);
    Ok(())
}

#[tokio::test]
async fn structure_coupee_et_chemins_refuses() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Storage::open(dir.path())?;
    let token = CancellationToken::new();
    let b = bridge::mock();
    let mut t = Turn::new(
        "".into(),
        "Crée un script sans Internet".into(),
        Mode::Dev,
        Model::Small,
    );
    t.thinking = true;
    db.begin(&t, "")?;
    let mut bad = exemple_vis("pass", VIS_TESTS);
    bad["fichiers"][0]["nom"] = json!("../main.py");
    let brain = Scenarios::new(vec![
        json!({"plan":"Refus","cas":[]}),
        json!({}),
        bad.clone(),
        bad.clone(),
        bad.clone(),
    ]);
    let mut a = Agent::new(&brain, &mut t, &token, &db, &b, dir.path(), "".into())?;
    let err = develop(&mut a).await.unwrap_err();
    ensure!(err.to_string().contains("source invalide"), "{err}");
    assert!(
        a.turn.files.is_empty()
            && !dir.path().join("Essais").exists()
            && !dir.path().join("Projets").exists()
    );
    Ok(())
}

#[tokio::test]
async fn dev_direct_repare_seulement_la_forme() -> Result<()> {
    for demande in [
        "Crée un script de calcul",
        "Crée une animation 3D d'une vis",
    ] {
        let dir = tempfile::tempdir()?;
        let db = Storage::open(dir.path())?;
        let token = CancellationToken::new();
        let b = bridge::mock();
        let mut t = Turn::new("".into(), demande.into(), Mode::Dev, Model::Small);
        t.thinking = false;
        db.begin(&t, "")?;
        let brain = Scenarios::new(vec![json!({"incomplet":true}), json!({})]);
        let mut a = Agent::new(&brain, &mut t, &token, &db, &b, dir.path(), "".into())?;
        let erreur = develop(&mut a).await.unwrap_err();
        assert!(erreur.is::<crate::agent::IncompleteJson>(), "{erreur}");
        assert_eq!(a.calls, 2);
        assert!(
            a.turn
                .steps
                .iter()
                .any(|s| s.contains(if demande.contains("3D") {
                    "géométrie"
                } else {
                    "Écriture des sources"
                }))
        );
        assert!(a.turn.steps.iter().all(|s| !s.contains("Plan du projet")));
        assert!(a.turn.activity.iter().all(|s| s.phase != "correction"));
        assert!(!dir.path().join("Essais").exists() && !dir.path().join("Projets").exists());
    }
    Ok(())
}

#[tokio::test]
#[ignore = "Vrai Python AppContainer, une seule génération directe, résultat complet puis partiel"]
async fn dev_direct_sans_boucle() -> Result<()> {
    let root = base_test()?;
    let dir = tempfile::tempdir_in(&root)?;
    let db = Storage::open(dir.path())?;
    let b = bridge::mock();
    let token = CancellationToken::new();
    for correct in [true, false] {
        let mut t = Turn::new(
            "".into(),
            "Crée un script de démonstration".into(),
            Mode::Dev,
            Model::Small,
        );
        t.thinking = false;
        t.checkpoint.version = 1;
        db.begin(&t, "")?;
        let tests = if correct {
            VIS_TESTS.to_owned()
        } else {
            VIS_TESTS.replace("vis = Vis3D(ecran)", "vis = Vis3D.__new__(Vis3D)")
        };
        let brain = Scenarios::new(vec![
            json!({"main":VIS_SOURCE,"tests":tests,"modules":[],"paquets":[],"utilisation":"Lance la démo."}),
        ]);
        let mut a = Agent::new(&brain, &mut t, &token, &db, &b, &root, "".into())?;
        develop(&mut a).await?;
        assert_eq!(a.calls, 1);
        assert!(a.turn.extra["plan"].is_null());
        assert_eq!(a.turn.extra["checks"].as_array().unwrap().len(), 1);
        assert_eq!(a.turn.extra["tested"], correct);
        assert_eq!(a.turn.extra["started"], correct);
        assert_eq!(a.turn.info.contains("AttributeError"), !correct);
        assert!(
            a.turn
                .activity
                .iter()
                .all(|s| s.phase != "correction" && s.role == "Issou.AI")
        );
        assert_eq!(a.turn.files[0].kind, "zip");
        assert_eq!(read_program(&root, a.turn)?["test_main.py"], tests);
        assert_eq!(db.turn(&a.turn.id)?.files[0].sha, a.turn.files[0].sha);
    }
    Ok(())
}

#[test]
fn panne_zip_sans_perdre_la_version_precedente() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let mut initial = Turn::new("".into(), "Original".into(), Mode::Dev, Model::Small);
    let code = exemple(VIS_SOURCE, VIS_TESTS);
    deliver(root, &mut initial, &code)?;
    let ajout = Turn::new(
        initial.thread.clone(),
        "Ajouter".into(),
        Mode::Dev,
        Model::Small,
    );
    let erreur = Edition::prepare_with(root, &ajout, &code, |_, zip| {
        fs::write(zip, b"archive incomplete")?;
        Err(std::io::Error::from_raw_os_error(112).into())
    });
    assert!(erreur.is_err());
    assert_eq!(
        fs::read_dir(root.join("Projets").join(&initial.thread))?.count(),
        1
    );
    assert_eq!(read_program(root, &initial)?, code);
    Ok(())
}

#[tokio::test]
async fn pas_de_paquet_sans_internet_et_repli_scene_invalide() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Storage::open(dir.path())?;
    let token = CancellationToken::new();
    let mut b = bridge::mock();
    b.emit = Arc::new(|event| assert_ne!(event["type"], "permission"));
    let mut t = Turn::new(
        "".into(),
        "Sans Internet, anime une vis 3D.".into(),
        Mode::Dev,
        Model::Small,
    );
    t.web = true;
    t.thinking = true;
    db.begin(&t, "")?;
    let mut proposition = exemple_vis(VIS_SOURCE, VIS_TESTS);
    proposition["paquets"] = json!(["temoin"]);
    let brain = Scenarios::new(vec![
        json!({"plan":"Créer un modèle de vis","cas":["Rotation"]}),
        json!({"objet":"vis","metal":"acier","tours":0,"vitesse":45,"mouvement":"vissage"}),
        json!({"objet":"vis","metal":"acier","tours":11,"vitesse":"rapide","mouvement":"vissage"}),
        proposition.clone(),
        proposition.clone(),
        proposition,
    ]);
    let mut a = Agent::new(&brain, &mut t, &token, &db, &b, dir.path(), "".into())?;
    let err = develop(&mut a).await.unwrap_err();
    ensure!(err.to_string().contains("bibliothèque standard"), "{err}");
    assert!(
        a.turn
            .steps
            .iter()
            .any(|s| s.contains("Paramètres 3D inutilisables"))
    );
    assert!(
        !a.turn.web && !dir.path().join("Projets").exists() && !dir.path().join("Essais").exists()
    );
    Ok(())
}

#[tokio::test]
#[ignore = "Vrai AppContainer et corrections simulées après une répétition et une régression"]
async fn strategie_et_conservation_des_tests() -> Result<()> {
    let root = base_test()?;
    let dir = tempfile::tempdir_in(&root)?;
    let db = Storage::open(dir.path())?;
    let token = CancellationToken::new();
    let b = bridge::mock();
    let mut t = Turn::new(
        "".into(),
        "Vérifie l’initialisation ici.".into(),
        Mode::Dev,
        Model::Small,
    );
    t.thinking = true;
    db.begin(&t, "")?;
    let mauvais = VIS_TESTS.replace("vis = Vis3D(ecran)", "vis = Vis3D.__new__(Vis3D)");
    let mutant = VIS_SOURCE.replace("self.screen = screen", "pass");
    let brain = Scenarios::new(vec![
        json!({"plan":"Tester le constructeur","cas":["Avec écran","Sans écran"]}),
        exemple_vis(VIS_SOURCE, &mauvais),
        exemple_vis(VIS_SOURCE, &mauvais),
        exemple_vis(&mutant, VIS_TESTS),
        exemple_vis(VIS_SOURCE, VIS_TESTS),
    ]);
    let mut a = Agent::new(&brain, &mut t, &token, &db, &b, &root, "".into())?;
    develop(&mut a).await?;
    assert_eq!(a.turn.extra["checks"].as_array().unwrap().len(), 3);
    assert_eq!(a.turn.extra["tested"], true);
    assert_eq!(a.turn.extra["started"], true);
    assert!(a.turn.steps.iter().any(|s| s.contains("Même code")));
    assert!(a.turn.steps.iter().any(|s| s.contains("Régression")));
    assert!(a.turn.steps.iter().any(|s| s.contains("Test réparé")));
    assert_eq!(a.calls, 5);
    Ok(())
}

#[tokio::test]
#[ignore = "Vrai AppContainer, refus du catalogue, repli local et génération séparée"]
async fn repli_local_et_generation_separee() -> Result<()> {
    let root = base_test()?;
    let dir = tempfile::tempdir_in(&root)?;
    let db = Storage::open(dir.path())?;
    let token = CancellationToken::new();
    let b = bridge::mock();
    let mut t = Turn::new(
        "".into(),
        "Crée un programme de démonstration".into(),
        Mode::Dev,
        Model::Small,
    );
    t.web = true;
    t.thinking = true;
    db.begin(&t, "")?;
    let mut avec_paquet = exemple_vis(VIS_SOURCE, VIS_TESTS);
    avec_paquet["paquets"] = json!(["paquet-temoin"]);
    let brain = Scenarios::new(vec![
        json!({"plan":"Plan coupé","cas":[]}),
        json!({"inattendu":false}),
        avec_paquet,
        exemple_vis("raise RuntimeError('Réponse tronquée')", VIS_TESTS),
        json!({"fichiers":[]}),
        json!({"contenu":VIS_SOURCE}),
        json!({"contenu":VIS_TESTS}),
    ]);
    brain.0.lock().unwrap()[0].truncated = true;
    brain.0.lock().unwrap()[3].truncated = true;
    let mut a = Agent::new(&brain, &mut t, &token, &db, &b, &root, "".into())?;
    let refus = async {
        loop {
            if let Some(key) = b.pending_test() {
                return b.resolve(&key, None);
            }
            tokio::task::yield_now().await;
        }
    };
    let (a1, a2) = tokio::time::timeout(Duration::from_secs(30), async {
        tokio::join!(develop(&mut a), refus)
    })
    .await?;
    a1?;
    a2?;
    assert_eq!(a.turn.extra["tested"], true);
    assert_eq!(a.turn.extra["wheels"], json!([]));
    assert!(
        !root
            .join("Projets")
            .join(&a.turn.thread)
            .join("Bibliotheques")
            .exists()
    );
    assert!(a.turn.activity.iter().any(|e| e.phase == "waiting"));
    assert_eq!(read_program(&root, a.turn)?["main.py"], VIS_SOURCE);
    Ok(())
}

#[tokio::test]
#[ignore = "Reprise d’une proposition complète après interruption des tests en AppContainer"]
async fn reprise_sans_regenerer_et_sans_ecraser() -> Result<()> {
    let root = base_test()?;
    let dir = tempfile::tempdir_in(&root)?;
    let db = Storage::open(dir.path())?;
    let token = CancellationToken::new();
    let mut b = bridge::mock();
    let stop = token.clone();
    b.emit = Arc::new(move |event| {
        if event["type"] == "step"
            && event["label"]
                .as_str()
                .is_some_and(|s| s.starts_with("Exécution des tests"))
        {
            stop.cancel();
        }
    });
    let mut t = Turn::new(
        "".into(),
        "Vérifier le constructeur".into(),
        Mode::Dev,
        Model::Small,
    );
    t.checkpoint.version = 1;
    t.thinking = true;
    db.begin(&t, "")?;
    let brain = Scenarios::new(vec![
        json!({"plan":"Vérifier","cas":[]}),
        exemple_vis(VIS_SOURCE, VIS_TESTS),
    ]);
    let mut a = Agent::new(&brain, &mut t, &token, &db, &b, &root, "".into())?;
    assert!(develop(&mut a).await.is_err());
    assert!(token.is_cancelled() && a.turn.files.is_empty());
    let db = Storage::open(dir.path())?;
    let ancien = db.turn(&t.id)?;
    assert_eq!(ancien.status, "interrupted");
    assert_eq!(
        ancien.checkpoint.dev["pending"]["files"]["main.py"],
        VIS_SOURCE
    );
    let mut reprise = Turn::new(t.thread.clone(), t.input.clone(), Mode::Dev, Model::Small);
    reprise.checkpoint = ancien.checkpoint;
    reprise.checkpoint.parent = t.id;
    db.save_draft(&t.thread, "Brouillon indépendant")?;
    reprise.thinking = true;
    db.begin(&reprise, &t.thread)?;
    let b = bridge::mock();
    let token = CancellationToken::new();
    let mut a = Agent::new(&brain, &mut reprise, &token, &db, &b, &root, "".into())?;
    develop(&mut a).await?;
    assert_eq!(a.calls, 0);
    assert_eq!(db.draft(&t.thread)?, "Brouillon indépendant");
    assert_eq!(read_program(&root, a.turn)?["test_main.py"], VIS_TESTS);
    let mut rattache = Turn::new(t.thread.clone(), t.input.clone(), Mode::Dev, Model::Small);
    rattache.checkpoint = reprise.checkpoint.clone();
    rattache.checkpoint.parent = reprise.id.clone();
    rattache.thinking = true;
    db.begin(&rattache, &t.thread)?;
    let mut a = Agent::new(&brain, &mut rattache, &token, &db, &b, &root, "".into())?;
    develop(&mut a).await?;
    assert_eq!(a.calls, 0);
    assert_eq!(a.turn.files[0].path, reprise.files[0].path);
    assert_eq!(a.turn.extra["edition"], reprise.id);
    let fichier = reprise.files.iter().find(|f| f.name == "main.py").unwrap();
    let path = policy::known_file(&root, fichier)?;
    fs::write(&path, "# Modification manuelle dans le projet témoin")?;
    let mut autre = Turn::new(t.thread.clone(), t.input.clone(), Mode::Dev, Model::Small);
    autre.checkpoint = rattache.checkpoint.clone();
    autre.checkpoint.parent = rattache.id.clone();
    autre.thinking = true;
    db.begin(&autre, &t.thread)?;
    let mut a = Agent::new(&brain, &mut autre, &token, &db, &b, &root, "".into())?;
    let err = develop(&mut a).await.unwrap_err().to_string();
    assert!(err.contains("changé"), "{err}");
    assert_eq!(
        fs::read_to_string(path)?,
        "# Modification manuelle dans le projet témoin"
    );
    Ok(())
}

#[tokio::test]
#[ignore = "Vraie comparaison de flottants et tests Python sous AppContainer"]
async fn precision_decimale_sans_arrondir_le_programme() -> Result<()> {
    let root = base_test()?;
    let dir = tempfile::tempdir_in(&root)?;
    let db = Storage::open(dir.path())?;
    let token = CancellationToken::new();
    let b = bridge::mock();
    let mut t = Turn::new(
        "".into(),
        "Crée un convertisseur de températures.".into(),
        Mode::Dev,
        Model::Small,
    );
    t.thinking = true;
    db.begin(&t, "")?;
    let source = "def convertir(c):\n    return c * 9 / 5 + 32\n\nif __name__ == '__main__':\n    print(convertir(0.12345))\n";
    let tests = "import unittest\nfrom main import convertir\nclass Cas(unittest.TestCase):\n    def test_zero(self):\n        self.assertEqual(convertir(0), 32)\n    def test_froid(self):\n        self.assertEqual(convertir(-12), 10.4)\n";
    let brain = Scenarios::new(vec![
        json!({"plan":"Convertir","cas":["Zéro","Négatif"]}),
        exemple_vis(source, tests),
    ]);
    let mut a = Agent::new(&brain, &mut t, &token, &db, &b, &root, "".into())?;
    develop(&mut a).await?;
    assert_eq!(a.turn.extra["tested"], true, "{}", a.turn.info);
    assert!(
        a.turn
            .activity
            .iter()
            .any(|e| e.label.contains("12 décimales"))
    );
    let files = read_program(&root, a.turn)?;
    assert_eq!(files["main.py"], source);
    assert!(files["test_main.py"].contains("assertAlmostEqual(convertir(-12), 10.4, places=12)"));
    let bad = exemple(source, &tests.replace("10.4", "10.5"));
    let failed = check_project(&root, &bad, &[], false, None, &token).await?;
    assert!(!failed.ok && failed.precision_fix(&bad).is_none());
    let weakened = exemple(
        source,
        &tests.replace(
            "assertEqual(convertir(-12), 10.4)",
            "assertAlmostEqual(convertir(-12), 10.5, places=0)",
        ),
    );
    let rejected = check_project(&root, &weakened, &[], false, Some(&failed), &token).await?;
    assert!(rejected.regresses(&failed) && !rejected.ok);
    Ok(())
}
