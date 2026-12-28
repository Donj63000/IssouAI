//! Un programme qui écrit « succès » ne suffit pas. Les commandes de test sont
//! choisies par le moteur et portent sur une révision isolée et identifiée.
use super::*;
use regex::Regex;
use std::sync::LazyLock;
mod cargo;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Language {
    Cargo,
    Python,
    Node,
    Other,
}
pub(super) fn profile(src: &Sources) -> Language {
    if src.contains_key("Cargo.toml") {
        Language::Cargo
    } else if src.contains_key("package.json")
        || src.keys().any(|k| k.ends_with(".js")) && !src.contains_key("main.py")
    {
        Language::Node
    } else if src.keys().any(|k| k.ends_with(".py")) {
        Language::Python
    } else {
        Language::Other
    }
}
fn detects_gui(lang: Language, src: &Sources) -> bool {
    // Je saute les commentaires et les chaînes pour ne pas prendre un exemple
    // de code imprimé dans la console pour une demande de lancement graphique.
    static WINDOWS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?s)/\*.*?\*/|//[^\n]*|\bwindows_subsystem\s*=\s*"windows"|"(?:\\.|[^"\\])*"|\b(?:CreateWindow(?:Ex)?[AW]?|eframe::run_native)\s*\("#).unwrap()
    });
    src.iter().any(|(path, body)| {
        let name = path.rsplit('/').next().unwrap_or("");
        if path
            .split('/')
            .any(|p| matches!(p, "test" | "tests" | "target" | "packages"))
            || name.starts_with("test_")
            || name.ends_with("_test.py")
        {
            return false;
        }
        match lang {
            Language::Python if name.ends_with(".py") => {
                super::dependencies::modules(body).any(|module| module == "tkinter")
            }
            Language::Cargo if name.ends_with(".rs") && name != "build.rs" => WINDOWS
                .find_iter(body)
                .any(|m| !m.as_str().starts_with(['/', '"'])),
            _ => false,
        }
    })
}

// Une simple ligne « test result: ok. » peut venir de build.rs. Pour chaque
// suite j'exige aussi l'annonce de Cargo et un résultat par cas réellement vu.
fn cargo_count(out: &str) -> Result<usize> {
    static START: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^running ([0-9]+) tests?$").unwrap());
    static END: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^test result: ok\. ([0-9]+) passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in [0-9.]+s$").unwrap()
    });
    let mut announced = false;
    let mut expected = None;
    let mut cases = BTreeSet::new();
    let mut count = 0;
    for line in out.lines().map(str::trim) {
        if line.starts_with("Running ") || line.starts_with("Doc-tests ") {
            ensure!(!announced, "Suite Cargo précédente sans résultat complet.");
            announced = true;
        } else if let Some(c) = START.captures(line) {
            ensure!(
                announced && expected.is_none(),
                "Annonce de suite Cargo incohérente."
            );
            expected = Some(c[1].parse::<usize>()?);
        } else if line.starts_with("test result:") {
            let summary = END
                .captures(line)
                .context("Suite Cargo incomplète, en échec, ignorée ou filtrée.")?;
            ensure!(
                expected.take() == Some(cases.len()) && summary[1].parse::<usize>()? == cases.len(),
                "Le nombre de tests Cargo ne concorde pas avec les cas observés."
            );
            count += cases.len();
            cases.clear();
            announced = false;
        } else if let Some(case) = line.strip_prefix("test ") {
            let name = case
                .strip_suffix(" ... ok")
                .context("Test Cargo ignoré ou en échec.")?;
            ensure!(
                expected.is_some() && !name.is_empty() && cases.insert(name),
                "Cas Cargo absent, dupliqué ou non annoncé."
            );
        }
    }
    ensure!(
        !announced && count > 0,
        "Aucun test Cargo confirmé ou suite inachevée."
    );
    Ok(count)
}

// Je limite la découverte de Node aux modules de test de la révision.
// Dans AppContainer, une recherche récursive depuis le terminal peut tourner
// jusqu'au délai limite. Les chemins ne passent jamais dans la ligne de commande.
fn node_driver(src: &Sources) -> Result<String> {
    let files = src
        .keys()
        .filter(|path| {
            let name = path.rsplit('/').next().unwrap_or(path);
            let Some((stem, ext)) = name.rsplit_once('.') else {
                return false;
            };
            matches!(ext, "js" | "cjs" | "mjs")
                && (stem == "test"
                    || stem.ends_with(".test")
                    || stem.ends_with(".spec")
                    || stem.starts_with("test-")
                    || stem.ends_with("-test")
                    || stem.ends_with("_test")
                    || path.split('/').any(|s| s == "test"))
        })
        .collect::<Vec<_>>();
    ensure!(
        !files.is_empty(),
        "Aucun module de tests Node identifié. Utilise par exemple calcul.test.js avec node:test."
    );
    let paths = serde_json::to_string(&files)?;
    Ok(format!(
        "import {{pathToFileURL}} from 'node:url';\nfor (const name of {paths}) await import(pathToFileURL(name).href);\n"
    ))
}

// Je demande le rapport TAP de Node pour disposer des mêmes compteurs, même
// si l'affichage par défaut du terminal change suivant la version de Node.
fn node_count(out: &str, src: &Sources) -> Result<usize> {
    let mut lines = out.lines();
    ensure!(
        lines.next() == Some("TAP version 13"),
        "Rapport TAP de Node absent."
    );
    let mut totals = BTreeMap::new();
    let mut plan = None;
    let mut cases = 0;
    let mut observed = 0;
    for line in lines {
        if line.trim_start().starts_with("ok ") {
            observed += 1;
        }
        if let Some(size) = line.strip_prefix("1..") {
            ensure!(
                plan.replace(size.parse::<usize>()?).is_none(),
                "Plan TAP dupliqué."
            );
        } else if let Some(ok) = line.strip_prefix("ok ") {
            cases += 1;
            let title = ok
                .strip_prefix(&format!("{cases} - "))
                .filter(|_| plan.is_none())
                .context("Ordre TAP incohérent.")?;
            // Node compte aussi un fichier sans appel à test() comme un cas
            // réussi, même s'il n'a fait qu'imprimer du texte avant de quitter.
            let title = title.trim().replace('\\', "/");
            let path = title.strip_prefix("./").unwrap_or(&title);
            ensure!(
                !path.is_empty() && !src.contains_key(path),
                "Node a seulement lancé le fichier {path}. Déclare des cas nommés avec node:test."
            );
        } else if let Some(summary) = line.strip_prefix("# ") {
            if let Some((key, raw)) = summary.split_once(' ')
                && matches!(
                    key,
                    "tests" | "suites" | "pass" | "fail" | "cancelled" | "skipped" | "todo"
                )
            {
                ensure!(
                    plan.is_some() && totals.insert(key, raw.parse::<usize>()?).is_none(),
                    "Bilan TAP dupliqué ou prématuré."
                );
            }
        }
        ensure!(
            !line.trim_start().starts_with("not ok ")
                && !line.contains(" # SKIP")
                && !line.contains(" # TODO"),
            "Test Node ignoré, incomplet ou en échec."
        );
    }
    let passed = *totals.get("pass").context("Nombre de tests Node absent.")?;
    ensure!(
        passed > 0
            && cases > 0
            && plan == Some(cases)
            && totals.get("tests") == Some(&passed)
            && passed.checked_add(*totals.get("suites").unwrap_or(&0)) == Some(observed)
            && ["fail", "cancelled", "skipped", "todo"]
                .iter()
                .all(|k| totals.get(*k) == Some(&0)),
        "Tests Node manquants, annulés ou ignorés."
    );
    Ok(passed)
}

// Le pilote charge la bibliothèque standard avant l'application et compte les
// rappels de unittest. Une impression de « Ran 3 tests » ou une sortie anticipée
// avec le code 0 ne produisent pas ce reçu, distinct du flux de la console.
const COMPILE: &str = r#"import json
from pathlib import Path

pilot = Path(__file__).resolve()
root = pilot.parent
if root != Path.cwd().resolve():
    raise RuntimeError("Dossier d'essai incorrect")
for name in json.loads(pilot.with_suffix('.json').read_bytes()):
    source = (root / name).resolve(strict=True)
    if not source.is_relative_to(root):
        raise RuntimeError("Source hors du répertoire d'essai")
    compile(source.read_bytes(), name, 'exec')
"#;

const UNITTEST: &str = r#"import json, sys, unittest
from pathlib import Path

pilot = Path(__file__).resolve()
root = pilot.parent
sys.path[:0] = [str(root), str(root / 'packages')]
successes = set()

class Observation(unittest.TextTestResult):
    def addSuccess(self, test):
        successes.add(test.id())
        super().addSuccess(test)

suite = unittest.TestLoader().discover(str(root))
expected = suite.countTestCases()
result = unittest.TextTestRunner(verbosity=2, resultclass=Observation).run(suite)
with pilot.with_suffix('.out').open('x', encoding='utf-8') as receipt:
    json.dump(dict(id=pilot.stem, expected=expected, run=result.testsRun,
                   passed=len(successes), ok=result.wasSuccessful(),
                   skipped=len(result.skipped), xfail=len(result.expectedFailures)), receipt)
sys.exit(0 if result.wasSuccessful() else 1)
"#;

fn python_count(stage: &Stage, key: &str) -> Result<usize> {
    policy::regular(&stage.dir)?;
    let script = stage.dir.join(format!("{key}.py"));
    let report = stage.dir.join(format!("{key}.out"));
    ensure!(
        policy::bounded(&script, 8192)? == UNITTEST.as_bytes(),
        "Pilote unittest modifié."
    );
    let receipt: Value = serde_json::from_slice(
        &policy::bounded(&report, 4096)
            .context("Aucun reçu du pilote unittest. Vérifie les sorties anticipées.")?,
    )?;
    let n = receipt["passed"]
        .as_u64()
        .context("Bilan unittest illisible.")?;
    ensure!(
        receipt["id"] == key
            && receipt["ok"] == true
            && receipt["skipped"] == 0
            && receipt["xfail"] == 0
            && n > 0
            && receipt["expected"] == n
            && receipt["run"] == n,
        "Tests unittest absents, ignorés, en double ou incomplets."
    );
    fs::remove_file(script)?;
    fs::remove_file(report)?;
    Ok(usize::try_from(n)?)
}

fn diagnostic(out: &str, limit: usize) -> String {
    // La première erreur de compilation peut se trouver entre deux grands
    // blocs d'avertissements. Je conserve aussi la fin de la pile d'exception.
    if let Some(offset) = out
        .lines()
        .find(|line| {
            let line = line.trim_start();
            line.starts_with("error[")
                || line.starts_with("error:")
                || line.starts_with("ERROR:")
                || line.starts_with("FAIL:")
                || line.starts_with("not ok ")
                || line.starts_with("Traceback (")
                || line.contains(" panicked at ")
        })
        .and_then(|line| out.find(line))
        && out.chars().count() > limit
    {
        return view(&out[offset..], limit);
    }
    view(out, limit)
}
#[derive(Default, Debug)]
pub(super) struct Proof {
    pub passed: usize,
    pub checks: Vec<String>,
    pub issue: String,
    pub binary: Option<Vec<u8>>,
    pub gui: bool,
    pub start: String,
    pub blocked: bool,
}
impl Proof {
    pub(super) fn blocked(issue: String) -> Self {
        Self {
            checks: vec![issue.clone()],
            issue,
            blocked: true,
            ..Self::default()
        }
    }

    pub fn success(&self) -> bool {
        !self.blocked && self.passed > 0 && self.issue.is_empty()
    }

    fn command_failure(&mut self, cmd: &str, code: u32, output: &str) {
        let lower = output.to_ascii_lowercase();
        let absent = |patterns: &[&str]| patterns.iter().any(|s| lower.contains(s));
        let reason = if cmd.starts_with("cargo ")
            && absent(&[
                "no matching package named",
                "failed to get ",
                "failed to download",
                "failed to load source for dependency",
                "failed to select a version",
                "failed to resolve patches for",
                "offline mode",
                "specified --offline",
                "unable to update",
                "could not find native static library",
                "linker \x60link.exe\x60 not found",
            ]) {
            Some(
                "Résolution Cargo indisponible hors ligne. Le cache du profil n’est pas partagé avec l’essai.",
            )
        } else if cmd.starts_with("node ")
            && absent(&[
                "err_module_not_found",
                "module_not_found",
                "cannot find package",
                "cannot find module",
            ])
        {
            Some("Module Node introuvable. La copie isolée ne reprend pas node_modules.")
        } else if cmd.starts_with("python ")
            && absent(&["modulenotfounderror:", "dll load failed", "no module named"])
        {
            Some("Module Python indisponible dans la copie isolée.")
        } else if absent(&[
            "access is denied",
            "permission denied",
            "accès refusé",
            "os error 5)",
            "no space left on device",
            "not enough space",
        ]) {
            Some("Accès ou espace insuffisant dans l’environnement de vérification.")
        } else {
            None
        };
        let detail = format!("Échec de {cmd} ({code}).\n{}", diagnostic(output, 2100));
        self.issue = if let Some(reason) = reason {
            self.blocked = true;
            self.checks.push(reason.into());
            format!("{reason}\n{detail}")
        } else {
            detail
        };
    }
}

pub(super) fn prerequisite(src: &Sources) -> Option<String> {
    match profile(src) {
        Language::Other => Some("Aucun profil automatique de tests reconnu. Précise la commande dans le terminal du projet.".into()),
        Language::Node => {
            let manifest: Value = serde_json::from_str(src.get("package.json")?).ok()?;
            let names = ["dependencies", "devDependencies", "peerDependencies"].into_iter()
                .filter_map(|field| manifest[field].as_object())
                .flat_map(|group| group.keys())
                .take(8).cloned().collect::<Vec<_>>();
            (!names.is_empty()).then(|| format!(
                "Les paquets npm déclarés sont absents de la copie isolée (node_modules exclu) · {}.",
                shorten(&names.join(", "), 320)))
        }
        _ => None,
    }
}
async fn step<B: Brain>(
    a: &mut Agent<'_, B>,
    stage: &Stage,
    proof: &mut Proof,
    cmd: &str,
    role: &str,
    round: usize,
) -> Result<Option<Outcome>> {
    a.activity(role, "work", round, cmd)?;
    notify(a, "output", &format!("\n> {cmd}\n"));
    let result = command(
        &stage.dir,
        a.root,
        cmd,
        false,
        a.cancel,
        None,
        Arc::new(|_| {}),
    )
    .await;
    a.check()?;
    let out = match result {
        Ok(out) => out,
        Err(e) => {
            proof.blocked = true;
            proof.issue = format!(
                "Interruption de {cmd} · {}",
                diagnostic(&format!("{e:#}"), 2100)
            );
            proof.checks.push(format!("{cmd} · commande interrompue"));
            notify(a, "output", &proof.issue);
            return Ok(None);
        }
    };
    let msg = format!(
        "{cmd} · code {} · {:.2} s",
        out.code,
        out.elapsed.as_secs_f32()
    );
    notify(a, "output", &format!("{}\n{msg}\n", view(&out.text, 5000)));
    proof.checks.push(msg);
    if out.code != 0 {
        proof.command_failure(cmd, out.code, &out.text);
        return Ok(None);
    }
    Ok(Some(out))
}
pub(super) async fn check<B: Brain>(
    a: &mut Agent<'_, B>,
    src: &Sources,
    round: usize,
    gui: bool,
) -> Result<Proof> {
    if let Some(reason) = prerequisite(src) {
        return Ok(Proof::blocked(reason));
    }
    let stage = Stage::create(a.root, src)?;
    let mut proof = Proof::default();
    let lang = profile(src);
    let mut gui = gui || lang != Language::Cargo && detects_gui(lang, src);
    if lang == Language::Python
        && let Err(e) = super::dependencies::prepare(a, src, &stage).await
    {
        a.check()?;
        return Ok(Proof::blocked(format!(
            "Préparation Python impossible · {e:#}"
        )));
    }
    let mut exe = None;
    let key = format!(".issou-unittest-{}", platform::id());
    let unittest = format!("python -I -S -B -X utf8 {key}.py");
    let compiler = format!("python -I -S -B -X utf8 {key}-compile.py");
    let node_name = format!(".issou-node-{}.mjs", platform::id());
    let node_run = format!("node --test-reporter=tap {node_name}");
    let (build, tests, start) = match lang {
        Language::Cargo => (
            cargo::BUILD,
            "cargo test --offline -j 1",
            "cargo run --offline",
        ),
        Language::Python => {
            // J'énumère les sources de la révision. Jamais de compilation
            // récursive de tout le dossier courant ou du cache des dépendances.
            let names = src
                .keys()
                .filter(|s| s.ends_with(".py"))
                .collect::<Vec<_>>();
            policy::write_new(
                &stage.dir.join(format!("{key}-compile.py")),
                COMPILE.as_bytes(),
            )?;
            policy::write_new(
                &stage.dir.join(format!("{key}-compile.json")),
                &serde_json::to_vec(&names)?,
            )?;
            (compiler.as_str(), unittest.as_str(), "python main.py")
        }
        Language::Node => {
            let driver = match node_driver(src) {
                Ok(driver) => driver,
                Err(e) => {
                    proof.issue = e.to_string();
                    return Ok(proof);
                }
            };
            policy::write_new(&stage.dir.join(&node_name), driver.as_bytes())?;
            ("node --version", node_run.as_str(), "node index.js")
        }
        Language::Other => unreachable!(),
    };
    proof.start = start.into();
    let Some(build_out) = step(a, &stage, &mut proof, build, "Opérateur terminal", round).await?
    else {
        return Ok(proof);
    };
    if lang == Language::Cargo {
        // Une ambiguïté de lancement ne se corrige pas en réécrivant du code.
        // Le choix doit venir de la demande ou du manifeste de la version compilée.
        let bins = cargo::artifacts(&stage, &build_out.text)?;
        let mut selected = cargo::requested(&bins, &a.turn.input)?;
        if selected.is_none() && bins.len() > 1 {
            let metadata = step(a, &stage, &mut proof, cargo::METADATA, "Opérateur terminal", round)
                .await?
                .context("Impossible de vérifier la cible par défaut. Précise --bin suivi du nom de la cible.")?;
            selected = Some(cargo::declared(&bins, &metadata.text)?);
        }
        if let Some(name) = selected {
            let target = &bins[&name];
            gui |= cargo::graphical(src, &bins, &name);
            proof.start = format!("cargo run --offline --bin {name}");
            proof
                .checks
                .push(format!("Exécutable Cargo retenu · {name}.exe"));
            exe = Some((
                format!("target\\debug\\{name}.exe"),
                policy::bounded(&target.file, 32 * 1024 * 1024)?,
            ));
        } else {
            ensure!(
                !src.contains_key("src/main.rs") && !gui,
                "La compilation n’a pas identifié le binaire du projet."
            );
            proof.start = tests.into();
        }
    }
    if lang == Language::Python {
        policy::regular(&stage.dir)?;
        for extension in ["py", "json"] {
            let path = stage.dir.join(format!("{key}-compile.{extension}"));
            policy::regular(&path)?;
            fs::remove_file(path)?;
        }
        policy::write_new(&stage.dir.join(format!("{key}.py")), UNITTEST.as_bytes())?;
    }
    let Some(test) = step(a, &stage, &mut proof, tests, "Testeur", round).await? else {
        return Ok(proof);
    };
    if lang == Language::Node {
        policy::regular(&stage.dir)?;
        policy::regular(&stage.dir.join(&node_name))?;
        fs::remove_file(stage.dir.join(&node_name))?;
    }
    let count = match lang {
        Language::Python => python_count(&stage, &key),
        _ if test.text.contains("[… sortie tronquée à 64 Kio …]") => Err(anyhow::anyhow!(
            "Rapport de tests tronqué. Réduis le volume des journaux."
        )),
        Language::Cargo => cargo_count(&test.text),
        Language::Node => node_count(&test.text, src),
        Language::Other => unreachable!(),
    };
    proof.passed = match count {
        Ok(n) => n,
        Err(e) => {
            proof.issue = format!(
                "Vérification incomplète · {e:#}\n{}",
                diagnostic(&test.text, 1500)
            );
            return Ok(proof);
        }
    };
    if let Some((name, binary)) = &exe {
        cargo::unchanged(&stage, name, binary)?;
    }
    if gui {
        let result = super::gui::verify(
            a,
            &stage,
            src,
            exe.as_ref().map(|(name, _)| name.as_str()),
            round,
        )
        .await;
        match result {
            Ok(observation) => {
                proof.checks.push(observation);
                proof.gui = true;
            }
            Err(e) => {
                a.check()?;
                proof.issue = format!("Interface non vérifiée · {e:#}");
            }
        }
    } else if lang == Language::Python && src.contains_key("main.py")
        || lang == Language::Node && src.contains_key("index.js")
        || exe.is_some()
    {
        let cmd = exe.as_ref().map(|(name, _)| name.as_str()).unwrap_or(start);
        if let Some(out) = step(a, &stage, &mut proof, cmd, "Testeur", round).await? {
            proof
                .checks
                .push(format!("Sortie observée · {}", view(&out.text, 500)));
        }
    }
    if let Some((name, binary)) = exe {
        cargo::unchanged(&stage, &name, &binary)?;
        proof.binary = Some(binary);
    }
    for (path, body) in src {
        ensure!(
            policy::bounded(&policy::safe_join(&stage.dir, path)?, 1_048_576)? == body.as_bytes(),
            "Les sources ont changé pendant le test · {path}"
        );
    }
    Ok(proof)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prerequis_absent_ne_declenche_pas_de_correction_des_sources() {
        for (command, output, reason) in [
            (
                cargo::BUILD,
                "error: no matching package named \x60exemple\x60 found\nlocation searched: crates.io index\nAs a reminder, you're using offline mode (--offline)",
                "cache du profil",
            ),
            (
                "cargo test --offline",
                "error: failed to download \x60local v1.2.3\x60",
                "hors ligne",
            ),
            (
                "node tests.mjs",
                "Error [ERR_MODULE_NOT_FOUND]: Cannot find package 'local'",
                "node_modules",
            ),
            (
                "python main.py",
                "ModuleNotFoundError: No module named 'six'",
                "Module Python",
            ),
        ] {
            let mut proof = Proof::default();
            proof.command_failure(command, 1, output);
            assert!(proof.blocked && !proof.success() && proof.issue.contains(reason));
        }
        let mut bad = Proof::default();
        bad.command_failure("python tests.py", 1, "AssertionError: -1 != 9");
        assert!(!bad.blocked && !bad.success() && bad.issue.contains("-1 != 9"));
        bad.command_failure(
            cargo::BUILD,
            101,
            "error[E0433]: failed to resolve: use of undeclared type",
        );
        assert!(!bad.blocked && !bad.success() && bad.issue.contains("E0433"));
    }

    #[test]
    fn distinguer_tests_et_compilation() -> Result<()> {
        let suite = "     Running unittests src\\main.rs (target\\debug\\deps\\app.exe)\r\n\r\nrunning 1 test\r\ntest calcul::tests::zero ... ok\r\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\r\n";
        let docs = " Doc-tests app\nrunning 0 tests\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n";
        assert_eq!(cargo_count(&format!("{suite}{docs}{suite}"))?, 2);
        assert!(cargo_count(docs).is_err());
        assert!(cargo_count(r#"{"reason":"build-finished","success":true}"#).is_err());
        assert!(cargo_count(suite.lines().last().unwrap()).is_err());
        for bad in [
            suite.replace("0 ignored", "1 ignored"),
            suite.replace("0 filtered", "1 filtered"),
            suite.replace("running 1", "running 2"),
            suite.replace(" ... ok", " ... ignored"),
            suite.replace("test calcul::tests::zero ... ok", ""),
            suite.replace("1 passed", "2 passed"),
            "Running tests/absent.rs\nrunning 1 test".to_string(),
        ] {
            assert!(cargo_count(&format!("{suite}{bad}")).is_err(), "{bad}");
        }
        Ok(())
    }

    #[test]
    fn modules_node_explicites_sans_commande_de_projet() -> Result<()> {
        let mut sources = Sources::from([("index.js".into(), "".into())]);
        assert!(node_driver(&sources).is_err());
        for path in [
            "test/trois.mjs",
            "src/été & calcul.test.js",
            "test-bis.cjs",
            "f.spec.js",
        ] {
            sources.insert(path.to_owned(), String::new());
        }
        let driver = node_driver(&sources)?;
        assert!(!driver.contains("index.js"));
        assert!(driver.contains("été & calcul.test.js") && driver.contains("test/trois.mjs"));
        assert!(driver.contains("test-bis.cjs") && driver.contains("f.spec.js"));
        Ok(())
    }

    #[test]
    fn node_exige_tous_les_cas_et_compteurs() -> Result<()> {
        let src = Sources::from([(
            "tests/calcul.test.js".into(),
            "console.log('succès')".into(),
        )]);
        let tap = "TAP version 13\n# Subtest: suite\n    ok 1 - somme\n    1..1\nok 1 - suite\n1..1\n# tests 1\n# suites 1\n# pass 1\n# fail 0\n# cancelled 0\n# skipped 0\n# todo 0\n# duration_ms 12\n";
        assert_eq!(node_count(tap, &src)?, 1);
        assert!(node_count("# pass 3\n# fail 0", &src).is_err());
        let file_only = "TAP version 13\n# succès\n# Subtest: tests\\calcul.test.js\nok 1 - tests\\calcul.test.js\n1..1\n# tests 1\n# suites 0\n# pass 1\n# fail 0\n# cancelled 0\n# skipped 0\n# todo 0\n";
        assert!(node_count(file_only, &src).is_err());
        for key in ["cancelled", "skipped", "todo", "fail"] {
            assert!(
                node_count(&tap.replace(&format!("{key} 0"), &format!("{key} 1")), &src).is_err()
            );
        }
        for bad in [
            tap.replace("ok 1 - somme", "not ok 1 - somme"),
            tap.replace("    ok 1 - somme", ""),
            tap.replace("# tests 1", "# tests 4"),
            tap.replace("# pass 1", "# pass 1\n# pass 1"),
        ] {
            assert!(node_count(&bad, &src).is_err(), "{bad}");
        }
        Ok(())
    }

    #[test]
    fn unittest_exige_son_recu_et_toutes_les_reussites() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let stage = Stage {
            dir: dir.path().to_path_buf(),
        };
        let key = ".issou-unittest-essai";
        let script = stage.dir.join(format!("{key}.py"));
        let report = stage.dir.join(format!("{key}.out"));
        policy::write_new(&script, UNITTEST.as_bytes())?;
        assert!(python_count(&stage, key).is_err());
        fs::write(&report, "Ran 2 tests in 0.001s\nOK")?;
        assert!(python_count(&stage, key).is_err());
        let good =
            json!({"id":key,"ok":true,"passed":2,"expected":2,"run":2,"skipped":0,"xfail":0});
        for (field, value) in [
            ("id", json!("autre")),
            ("skipped", json!(1)),
            ("xfail", json!(1)),
            ("ok", json!(false)),
            ("expected", json!(3)),
            ("run", json!(1)),
            ("passed", json!(0)),
        ] {
            let mut bad = good.clone();
            bad[field] = value;
            fs::write(&report, bad.to_string())?;
            assert!(python_count(&stage, key).is_err(), "{bad}");
        }
        fs::write(&report, good.to_string())?;
        assert_eq!(python_count(&stage, key)?, 2);
        assert!(!script.exists() && !report.exists());
        Ok(())
    }

    #[test]
    fn reperer_les_fenetres_sans_drapeau_du_modele() {
        let py = |body: &str| {
            detects_gui(
                Language::Python,
                &Sources::from([
                    ("ui.py".into(), body.into()),
                    ("tests/test_main.py".into(), "import tkinter".into()),
                ]),
            )
        };
        assert!(py("from tkinter import Tk\nroot = Tk()"));
        assert!(py("import os, tkinter as tk\nroot = tk.Tk()"));
        assert!(!py("# import tkinter\nprint('import tkinter')"));
        let rust = |body: &str| {
            detects_gui(
                Language::Cargo,
                &Sources::from([
                    ("src/main.rs".into(), body.into()),
                    ("tests/gui.rs".into(), "CreateWindowExW()".into()),
                ]),
            )
        };
        assert!(rust(
            "#![cfg_attr(not(debug_assertions), windows_subsystem = \"windows\")]"
        ));
        assert!(rust("unsafe { CreateWindowExW (0, classe) }"));
        assert!(!rust(
            "// CreateWindowExA()\n#[cfg(windows)] fn main() { println!(\"CreateWindowW()\"); }"
        ));
    }

    #[test]
    fn conserver_erreur_centrale_et_fin_du_diagnostic() {
        let out = format!(
            "{}\nerror[E0308]: types incompatibles\n{}\nfin du journal",
            "avertissement\n".repeat(200),
            "trace\n".repeat(100)
        );
        let excerpt = diagnostic(&out, 200);
        assert!(excerpt.contains("E0308") && excerpt.contains("fin du journal"));
    }
}
