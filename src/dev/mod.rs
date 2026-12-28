//! Je prépare l'interpréteur privé au premier besoin, sans installation sur le système.
use crate::{archive, model, platform, policy};
use anyhow::{Context, Result, ensure};
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
};
use tokio_util::sync::CancellationToken;
pub mod sandbox;

pub const PYTHON: &str = "python-3.14.11-amd64.zip";
pub const PYTHON_SHA: &str = "3cc72b5a42e613a1927f9fcf8c595760164fb488ec86db37bda4d6c6f0e75d6e";
pub fn archive_path() -> Result<PathBuf> {
    let exe = model::exe_dir()?;
    let path = exe.join(PYTHON);
    if path.is_file() {
        return Ok(path);
    }
    for parent in exe.ancestors().take(5) {
        if parent.join("Cargo.toml").is_file() && parent.join("src/model.rs").is_file() {
            return Ok(parent.join("target").join(PYTHON));
        }
    }
    Ok(path)
}
pub fn prepare(root: &Path, cancel: &CancellationToken) -> Result<PathBuf> {
    prepare_from(root, cancel, &archive_path()?, false)
}

const REQUIRED: [&str; 5] = [
    "python.exe",
    "LICENSE.txt",
    "DLLs/_tkinter.pyd",
    "Lib/venv/__init__.py",
    "python314.dll",
];

/// Je relis les octets du paquet déjà authentifié, sans exécuter le Python
/// à réparer ni recopier une deuxième fois le cache s’il est intact.
pub(crate) fn same_runtime(
    dest: &Path,
    package: &Path,
    cancel: &CancellationToken,
) -> Result<bool> {
    use std::io::Read;
    let mut zip = zip::ZipArchive::new(File::open(package)?)?;
    let mut expected = [0u8; 8192];
    let mut actual = [0u8; 8192];
    for i in 0..zip.len() {
        ensure!(!cancel.is_cancelled(), "Contrôle Python interrompu.");
        let mut f = zip.by_index(i)?;
        if f.is_dir() {
            continue;
        }
        let path = policy::safe_join(dest, f.name())?;
        if !path.is_file() || path.metadata()?.len() != f.size() {
            return Ok(false);
        }
        let mut input = File::open(path)?;
        loop {
            let n = f.read(&mut expected)?;
            if n == 0 {
                break;
            }
            input.read_exact(&mut actual[..n])?;
            if actual[..n] != expected[..n] {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

pub(crate) fn prepare_from(
    root: &Path,
    cancel: &CancellationToken,
    package: &Path,
    inspect: bool,
) -> Result<PathBuf> {
    let dir = policy::checked_dir(root, "Python")?;
    let _guard = sandbox::runtime_guard(&dir, cancel)?;
    let dest = policy::safe_join(&dir, "3.14.11")?;
    let intact = dest.is_dir()
        && REQUIRED
            .iter()
            .all(|p| policy::safe_join(&dest, p).is_ok_and(|f| f.is_file()))
        && policy::bounded(&dest.join(".issuance"), 128).is_ok_and(|s| s == PYTHON_SHA.as_bytes());
    if intact && !inspect {
        return Ok(dest);
    }
    ensure!(
        model::digest(package, cancel, |_| {})
            .context("Archive Python manquante. Relancez l’installateur.")?
            == PYTHON_SHA,
        "L’archive Python a changé."
    );
    if intact && same_runtime(&dest, package, cancel)? {
        return Ok(dest);
    }
    ensure!(
        platform::free_space(&dir)? > 275_000_000,
        "Il faut au moins 275 Mo libres pour préparer Python."
    );
    let stage = policy::checked_dir(&dir, &format!("extraction-{}", platform::id()))?;
    let finish: Result<()> = (|| {
        archive::unpack(File::open(package)?, &stage, 150_000_000, cancel, |_| true)?;
        for required in REQUIRED {
            ensure!(
                stage.join(required).is_file(),
                "Python incomplet · {required}"
            );
        }
        policy::write_new(&stage.join(".issuance"), PYTHON_SHA.as_bytes())?;
        ensure!(!cancel.is_cancelled(), "Préparation de Python interrompue.");
        if !dest.exists() {
            return policy::publish(&stage, &dest);
        }
        // Je conserve l'ancien répertoire endommagé et ses fichiers inconnus
        // dans le seul profil privé, loin de l'interpréteur qui sera lancé.
        ensure!(dest.is_dir(), "Le dossier privé Python est inaccessible.");
        let prior = policy::safe_join(&dir, &format!("incomplet-{}", platform::id()))?;
        policy::publish(&dest, &prior)?;
        if let Err(e) = policy::publish(&stage, &dest) {
            policy::publish(&prior, &dest)?;
            return Err(e);
        }
        Ok(())
    })();
    if finish.is_err() {
        let _ = fs::remove_dir_all(&stage);
    }
    finish?;
    Ok(dest)
}

#[cfg(test)]
#[test]
fn cache_python_corrompu_meme_taille_detecte() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let archive = tmp.path().join("python.zip");
    archive::create(&[("python.exe".into(), b"essai".to_vec())], &archive)?;
    let file = tmp.path().join("python.exe");
    let cancel = CancellationToken::new();
    assert!(!same_runtime(tmp.path(), &archive, &cancel)?);
    fs::write(&file, b"essai")?;
    assert!(same_runtime(tmp.path(), &archive, &cancel)?);
    fs::write(&file, b"autre")?;
    assert!(!same_runtime(tmp.path(), &archive, &cancel)?);
    Ok(())
}

mod animation;
pub(crate) mod packages;
mod validation;
mod workflow;
use crate::{
    agent::{Agent, Brain, fields},
    storage::{Artifact, Mode, Turn, shorten, valid_id},
};
use sandbox::Entry;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::time::Duration;
#[cfg(test)]
use validation::check_project;

pub type Files = BTreeMap<String, String>;
fn source_name(name: &str) -> bool {
    name.len() <= 96
        && policy::relative(name).is_ok()
        && name.split('/').count() <= 3
        && name
            .split('/')
            .all(|s| !s.starts_with('.') && !s.eq_ignore_ascii_case("packages"))
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_-/.".contains(c))
        && ["py", "md", "json", "csv", "txt", "toml", "ini"]
            .contains(&name.rsplit('.').next().unwrap_or(""))
}
fn validate_program(files: &Files) -> Result<()> {
    ensure!(
        files.len() <= 18 && files.contains_key("main.py"),
        "Il manque main.py ou le projet est trop vaste."
    );
    let mut keys = std::collections::HashSet::new();
    for (name, text) in files {
        ensure!(
            source_name(name)
                && keys.insert(name.to_ascii_lowercase())
                && text.len() <= 90_000
                && !text.contains('\0'),
            "Fichier refusé · {}",
            shorten(name, 90)
        )
    }
    ensure!(
        files.values().map(String::len).sum::<usize>() <= 300_000,
        "Projet trop volumineux."
    );
    Ok(())
}
fn apply_changes(previous: &Files, update: &Value) -> Result<Files> {
    let mut files = previous.clone();
    let changes = update["fichiers"]
        .as_array()
        .context("Liste des sources manquante")?;
    ensure!(
        !changes.is_empty() && changes.len() <= 10,
        "Nombre de fichiers incorrect."
    );
    let mut seen = std::collections::HashSet::new();
    for f in changes {
        let name = f["nom"].as_str().context("Nom de fichier absent")?;
        let text = f["contenu"].as_str().context("Fichier illisible")?;
        ensure!(
            source_name(name) && !text.trim().is_empty() && seen.insert(name.to_ascii_lowercase()),
            "Nom ou contenu de source invalide."
        );
        files.insert(name.into(), text.into());
    }
    validate_program(&files)?;
    Ok(files)
}
fn entry_is_test(files: &Files) -> bool {
    let main = files.get("main.py").map(String::as_str).unwrap_or("");
    [
        "unittest.main(",
        "unittest.TestLoader(",
        "unittest.TextTestRunner(",
        "pytest.main(",
        "from test_",
        "import test_",
    ]
    .iter()
    .any(|token| main.contains(token))
}
fn program_schema() -> Value {
    fields(json!({
        "fichiers":{"type":"array","minItems":1,"maxItems":10,"items":fields(json!({"nom":{"type":"string"},"contenu":{"type":"string"}}))},
        "paquets":{"type":"array","items":{"type":"string"},"maxItems":6},
        "utilisation":{"type":"string"}
    }))
}
pub fn read_program(root: &Path, t: &Turn) -> Result<Files> {
    ensure!(
        t.mode == Mode::Dev && valid_id(&t.thread) && valid_id(&t.id),
        "Projet incorrect."
    );
    let edition = t.extra["edition"].as_str().unwrap_or(&t.id);
    ensure!(valid_id(edition), "Édition invalide.");
    let prefix = format!("Projets/{}/{}/", t.thread, edition);
    let mut files = Files::new();
    for item in t.files.iter().filter(|x| x.kind == "code") {
        let name = item
            .path
            .strip_prefix(&prefix)
            .context("Fichier extérieur au projet")?;
        files.insert(
            name.into(),
            String::from_utf8(policy::bounded(&policy::known_file(root, item)?, 90_000)?)?,
        );
    }
    validate_program(&files)?;
    Ok(files)
}
fn materialize(dir: &Path, files: &Files) -> Result<()> {
    validate_program(files)?;
    for (name, data) in files {
        if let Some((folder, _)) = name.rsplit_once('/') {
            policy::checked_dir(dir, folder)?;
        }
        let path = policy::safe_join(dir, name)?;
        policy::write_new(&path, data.as_bytes())?;
    }
    Ok(())
}
struct Trial(PathBuf);
impl Drop for Trial {
    fn drop(&mut self) {
        // Ce dossier au nom aléatoire contient uniquement une copie d'essai, jamais les sources du fil.
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[derive(Clone, Default, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RunInput {
    pub args: Vec<String>,
    pub stdin: String,
}
impl RunInput {
    fn write(&self, dir: &Path) -> Result<()> {
        ensure!(
            self.args.len() <= 48
                && self
                    .args
                    .iter()
                    .all(|s| s.len() <= 1024 && !s.contains('\0'))
                && self.stdin.len() <= 32_000
                && !self.stdin.contains('\0'),
            "Paramètres Python trop longs ou incorrects."
        );
        // Les données passent dans le dossier temporaire, sans interpolation dans une commande.
        policy::write_new(
            &dir.join(".issou-arguments.json"),
            &serde_json::to_vec(&self.args)?,
        )?;
        let mut text = self.stdin.clone();
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n')
        }
        policy::write_new(&dir.join(".issou-entrees"), text.as_bytes())
    }
}
async fn execute(
    root: &Path,
    files: &Files,
    wheels: &[Artifact],
    mode: Entry,
    input: RunInput,
    cancel: &CancellationToken,
) -> Result<sandbox::Run> {
    let root = root.to_owned();
    let files = files.clone();
    let wheels = wheels.to_vec();
    let token = cancel.clone();
    tokio::task::spawn_blocking(move || {
        let py = prepare(&root, &token)?;
        let scratch = Trial(policy::checked_dir(
            &root,
            &format!("Essais/{}", platform::id()),
        )?);
        materialize(&scratch.0, &files)?;
        if matches!(mode, Entry::Main | Entry::Probe) {
            input.write(&scratch.0)?;
        }
        packages::extract(&root, &scratch.0, &wheels, &token)?;
        let timeout = match mode {
            Entry::Main => Duration::from_secs(300),
            Entry::Probe => Duration::from_secs(10),
            _ => Duration::from_secs(25),
        };
        sandbox::run(&py, &scratch.0, mode, timeout, &token)
    })
    .await?
}
pub async fn rerun(
    root: &Path,
    t: &Turn,
    entry: Entry,
    input: RunInput,
    cancel: &CancellationToken,
) -> Result<String> {
    let files = read_program(root, t)?;
    let wheels: Vec<Artifact> = serde_json::from_value(t.extra["wheels"].clone())?;
    let result = execute(root, &files, &wheels, entry, input, cancel).await?;
    if matches!(entry, Entry::Tests) {
        let issue = match &result.report {
            Some(report) => report.issue(result.code, None, &files),
            None => Some("Bilan du lanceur absent.".into()),
        };
        if let Some(reason) = issue {
            return Ok(format!(
                "Tests non validés · {reason}\nCode de sortie {} · {:.2} s\n{}",
                result.code,
                result.elapsed.as_secs_f32(),
                validation::clip(&result.text, 10_000)
            ));
        }
    }
    Ok(format!(
        "Code de sortie {} · {:.2} s\n{}",
        result.code,
        result.elapsed.as_secs_f32(),
        validation::clip(&result.text, 10_000)
    ))
}
fn outline(files: &Files, n: usize) -> String {
    shorten(
        &files
            .iter()
            .map(|(name, data)| format!("--- {name}\n{data}"))
            .collect::<Vec<_>>()
            .join("\n\n"),
        n,
    )
}
// Je compare les lignes dans leur ordre, doublons compris. Le tableau est borné pour les très longs fichiers.
fn changes(prev: &Files, now: &Files) -> Vec<Value> {
    now.iter()
        .filter(|(k, s)| prev.get(*k) != Some(*s))
        .map(|(name, data)| {
            let old = prev.get(name).map(String::as_str).unwrap_or("");
            let before: Vec<_> = old.lines().collect();
            let after: Vec<_> = data.lines().collect();
            let same_prefix = before
                .iter()
                .zip(&after)
                .take_while(|(a, b)| a == b)
                .count();
            let common_end = before[same_prefix..]
                .iter()
                .rev()
                .zip(after[same_prefix..].iter().rev())
                .take_while(|(a, b)| a == b)
                .count();
            let a = &before[same_prefix..before.len() - common_end];
            let b = &after[same_prefix..after.len() - common_end];
            let w = b.len() + 1;
            let compare = (a.len() + 1) * w <= 1_000_000;
            let mut counts = vec![0u32; if compare { (a.len() + 1) * w } else { 0 }];
            if compare {
                for i in (0..a.len()).rev() {
                    for j in (0..b.len()).rev() {
                        counts[i * w + j] = if a[i] == b[j] {
                            1 + counts[(i + 1) * w + j + 1]
                        } else {
                            counts[(i + 1) * w + j].max(counts[i * w + j + 1])
                        };
                    }
                }
            }
            let (mut i, mut j, mut added, mut removed) = (0, 0, 0, 0);
            let mut patch = Vec::new();
            let mut budget = 8_000;
            while i < a.len() || j < b.len() {
                let (sign, n, line) = if i < a.len() && j < b.len() && a[i] == b[j] {
                    i += 1;
                    j += 1;
                    continue;
                } else if i < a.len()
                    && (j == b.len()
                        || !compare
                        || counts[(i + 1) * w + j] >= counts[i * w + j + 1])
                {
                    i += 1;
                    removed += 1;
                    ("-", i, a[i - 1])
                } else {
                    j += 1;
                    added += 1;
                    ("+", j, b[j - 1])
                };
                if budget > 0 && prev.contains_key(name) && patch.len() < 120 {
                    let s = shorten(line, 400.min(budget));
                    budget = budget.saturating_sub(s.len() + 10);
                    patch.push(format!("{sign} {:>4}   {s}", same_prefix + n))
                }
            }
            json!({"file":name,"added":added,"removed":removed,"new":!prev.contains_key(name),
            "partial":!compare||patch.len()<added+removed,"patch":patch})
        })
        .collect()
}
// Je prépare la version complète dans un répertoire privé avant une publication
// sans écrasement. Une panne de création du ZIP ne laisse pas un projet à moitié livré.
struct Edition {
    stage: Trial,
    dest: PathBuf,
    items: Vec<Artifact>,
}
impl Edition {
    fn prepare(root: &Path, turn: &Turn, files: &Files) -> Result<Self> {
        Self::prepare_with(root, turn, files, archive::create)
    }

    fn prepare_with(
        root: &Path,
        turn: &Turn,
        files: &Files,
        create_zip: impl FnOnce(&[(String, Vec<u8>)], &Path) -> Result<()>,
    ) -> Result<Self> {
        ensure!(
            valid_id(&turn.thread) && valid_id(&turn.id),
            "Nom de projet invalide."
        );
        validate_program(files)?;
        let folder = format!("Projets/{}/{}", turn.thread, turn.id);
        let parent = policy::checked_dir(root, &format!("Projets/{}", turn.thread))?;
        let dest = policy::safe_join(root, &folder)?;
        ensure!(!dest.exists(), "Une version de ce projet existe déjà.");
        let tmp = format!("Projets/{}/assemblage-{}", turn.thread, platform::id());
        let path = policy::safe_join(root, &tmp)?;
        fs::create_dir(&path)?;
        let stage = Trial(path);
        ensure!(
            platform::free_space(&parent)? > 2_000_000,
            "Espace insuffisant pour publier le projet Python."
        );
        materialize(&stage.0, files)?;
        let zipname = format!("Projet-Issou-{}.zip", &turn.id[..6]);
        create_zip(
            &files
                .iter()
                .map(|(n, s)| (n.clone(), s.as_bytes().to_vec()))
                .collect::<Vec<_>>(),
            &stage.0.join(&zipname),
        )?;
        let mut items = Vec::new();
        for (name, kind) in
            std::iter::once((&zipname, "zip")).chain(files.keys().map(|s| (s, "code")))
        {
            let mut item = policy::record(root, &format!("{tmp}/{name}"), kind)?;
            item.path = format!("{folder}/{name}");
            items.push(item);
        }
        Ok(Self { stage, dest, items })
    }

    fn publish(self, turn: &mut Turn) -> Result<()> {
        policy::publish(&self.stage.0, &self.dest)?;
        turn.files = self.items;
        Ok(())
    }
}

#[cfg(test)]
fn deliver(root: &Path, turn: &mut Turn, files: &Files) -> Result<()> {
    Edition::prepare(root, turn, files)?.publish(turn)
}

fn separate_project(input: &str) -> bool {
    use regex::Regex;
    use std::sync::LazyLock;
    static NEW: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:cr[ée][ée]r?|génère|générer|écris|développe|construis|fais|dessine|modélise|anime|programme)(?:[- ]moi)?\s+un(?:e)?\s+(?:(?:nouveau|nouvelle|petit|petite|autre|second|seconde)\s+)*(?:jeu|application|programme|script|animation|outil|logiciel|simulateur|calculatrice|appli|éditeur|convertisseur|vis|ressort|objet|scène)\b").unwrap()
    });
    static PREV: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:ce|cet|cette|mon|ton|le\s+même|la\s+même)\s+(?:programme|projet|script|animation|application|code|jeu|outil|exemple)|\b(?:précédent|existant|déjà\s+créé|à\s+partir\s+de|ci-dessus|dans\s+le\s+projet)\b").unwrap()
    });
    let s = input.trim().to_lowercase();
    s.contains("nouveau projet")
        || s.contains("de zéro")
        || (NEW.is_match(&s) && !PREV.is_match(&s))
}

async fn compact_plan<B: Brain>(agent: &mut Agent<'_, B>, request: &str) -> Result<Value> {
    let plan=agent.plan_json(
        "Donne une seule phrase en français, 120 caractères maximum, décrivant le programme Python 3.14 à livrer. Indique au plus trois cas de test de 45 caractères. Aucune explication, aucun code. Décris la fonction demandée et ses critères de réussite, sans répéter les noms des fichiers. Par défaut utilise la console. Prévois une fenêtre Tkinter seulement pour une animation ou si une interface graphique est demandée.",
        request,fields(json!({"plan":{"type":"string","maxLength":160},"cas":{"type":"array","items":{"type":"string","maxLength":65},"maxItems":3}})),540).await;
    match plan {
        Err(err) if err.is::<crate::agent::IncompleteJson>() => {
            agent.check()?;
            agent.step("Plan raccourci · je passe à l’écriture et aux tests")?;
            Ok(
                json!({"plan":"Créer un programme Python autonome, vérifier le cas normal et les limites, puis lancer les tests.","cas":[]}),
            )
        }
        other => other,
    }
}

async fn separate_files<B: Brain>(agent: &mut Agent<'_, B>, goal: &str) -> Result<Value> {
    let attempt = agent.turn.activity.last().map(|a| a.attempt).unwrap_or(1);
    agent.activity(
        "Développeur",
        "model",
        attempt,
        "Génération séparée de main.py",
    )?;
    let schema = fields(json!({"contenu":{"type":"string"}}));
    let main=agent.json("Rédige uniquement le contenu complet de main.py en Python 3.14 standard. Code court, autonome et exécutable. Aucun Markdown ni tests intégrés. Utilise if __name__ == '__main__' pour le lancement. N'invente pas de résultat ni de dépendance.",goal,schema.clone(),2450).await?;
    let source = main["contenu"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .context("Code principal absent")?;
    agent.activity(
        "Testeur",
        "model",
        attempt,
        "Création des tests isolés à partir des fonctions réelles",
    )?;
    let test=agent.json("Rédige test_main.py, deux à cinq tests unittest courts. Importe les vrais symboles de main.py. Teste les comportements et le calcul sans lancer de boucle graphique. Ne simule pas le constructeur par __new__. Pas de réseau ni d'autres imports de projet.",
        &format!("Demande : {}\nSource de main.py, donnée à examiner :\n{}",shorten(&agent.turn.input,1000),shorten(source,5300)),schema,1350).await?;
    Ok(
        json!({"fichiers":[{"nom":"main.py","contenu":source},{"nom":"test_main.py","contenu":test["contenu"]}],"paquets":[],"utilisation":"Clique sur **Lancer** pour essayer le programme."}),
    )
}

pub async fn develop<B: Brain>(agent: &mut Agent<'_, B>) -> Result<()> {
    if crate::studio::read_only(&agent.turn.input)
        || agent.documentary_request() && agent.turn.checkpoint.dev.is_null()
    {
        return agent.chat().await;
    }
    let autonome = agent.turn.multi_agent();
    workflow::run(agent, autonome).await
}
#[cfg(test)]
mod tests;
