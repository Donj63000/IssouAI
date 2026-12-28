//! Je prépare les dépendances dans la seule copie d'essai. Le cache réutilise
//! des reçus d'acquisition du même projet et jamais une wheel déposée en vrac.
use super::{Sources, Stage};
use crate::{
    agent::{Agent, Brain},
    dev::packages,
    policy, search,
    storage::Artifact,
};
use anyhow::{Context, Result, ensure};
use regex::Regex;
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::Read,
    path::Path,
    sync::LazyLock,
};

type Version = [u32; 8];
fn version(text: &str) -> Result<Version> {
    let mut result = [0; 8];
    for (i, p) in text.split('.').enumerate() {
        ensure!(
            i < 8 && !p.is_empty() && p.bytes().all(|c| c.is_ascii_digit()),
            "Seules les versions numériques stables sont prises en charge."
        );
        result[i] = p.parse().context("Numéro de version invalide.")?;
    }
    Ok(result)
}

fn name(text: &str) -> Result<String> {
    static SEPARATOR: LazyLock<Regex> = LazyLock::new(|| Regex::new("[-_.]+").unwrap());
    ensure!(
        text.len() <= 50
            && text.starts_with(|c: char| c.is_ascii_alphanumeric())
            && text.ends_with(|c: char| c.is_ascii_alphanumeric()),
        "Nom de distribution Python non valide."
    );
    let normalized = SEPARATOR.replace_all(text, "-").to_ascii_lowercase();
    Ok(packages::names(&json!([normalized]))?.remove(0))
}

#[derive(Default, Debug)]
struct Requirement {
    pin: Option<String>,
    sha: Option<String>,
    constraints: Vec<(String, Version)>,
}
impl Requirement {
    fn accepts(&self, value: &str) -> bool {
        let Ok(value) = version(value) else {
            return false;
        };
        self.constraints
            .iter()
            .all(|(op, ref_v)| match op.as_str() {
                "==" => value == *ref_v,
                "!=" => value != *ref_v,
                ">" => value > *ref_v,
                ">=" => value >= *ref_v,
                "<" => value < *ref_v,
                "<=" => value <= *ref_v,
                _ => false,
            })
    }
    fn add(&mut self, raw: &str) -> Result<()> {
        if raw.is_empty() {
            return Ok(());
        }
        let raw = raw
            .strip_prefix('(')
            .and_then(|v| v.strip_suffix(')'))
            .unwrap_or(raw);
        for item in raw.split(',') {
            let item = item.trim();
            let op = ["==", "!=", "<=", ">=", "<", ">", "~="]
                .into_iter()
                .find(|op| item.starts_with(op))
                .context("Option ou contrainte Python non prise en charge.")?;
            let rhs = item[op.len()..].trim();
            let key = version(rhs)?;
            if op == "~=" {
                let i = rhs
                    .split('.')
                    .count()
                    .checked_sub(2)
                    .context("Version compatible incomplète.")?;
                let mut end = key;
                end[i] = end[i]
                    .checked_add(1)
                    .context("Version compatible trop élevée.")?;
                end[i + 1..].fill(0);
                self.constraints.push((">=".into(), key));
                self.constraints.push(("<".into(), end));
            } else {
                if op == "==" {
                    self.pin = Some(rhs.into())
                }
                self.constraints.push((op.to_string(), key));
            }
        }
        if let Some(pin) = &self.pin {
            ensure!(self.accepts(pin), "Versions Python imposées incompatibles.");
        }
        Ok(())
    }
}
type Requirements = BTreeMap<String, Requirement>;

fn register(list: &mut Requirements, line: &str) -> Result<()> {
    let pos = line
        .find(|c: char| !c.is_ascii_alphanumeric() && !"-_.".contains(c))
        .unwrap_or(line.len());
    let package = name(&line[..pos])?;
    let req = list.entry(package).or_default();
    let mut details = line[pos..].trim();
    if let Some((spec, sha)) = details.split_once("--hash=sha256:") {
        ensure!(
            sha.len() == 64
                && sha.bytes().all(|c| c.is_ascii_hexdigit())
                && req
                    .sha
                    .as_ref()
                    .is_none_or(|old| old.eq_ignore_ascii_case(sha)),
            "Empreinte SHA-256 invalide ou incompatible."
        );
        req.sha = Some(sha.to_lowercase());
        details = spec.trim();
    }
    req.add(details)?;
    ensure!(
        list.len() <= 6,
        "Plus de six distributions Python, dépendances incluses."
    );
    Ok(())
}

// La détection de Tk et l'acquisition des paquets doivent lire les mêmes
// imports, sans interpréter les exemples d'une docstring comme du code.
pub(super) fn modules(body: &str) -> impl Iterator<Item = &str> {
    let mut quoted = None;
    body.trim_start_matches('\u{feff}')
        .lines()
        .filter_map(move |line| {
            let line = line.trim();
            if let Some(end) = quoted {
                if line.contains(end) {
                    quoted = None
                }
                return None;
            }
            let line = line.split('#').next()?.trim();
            if let Some(end) = ["\"\"\"", "'''"]
                .into_iter()
                .find(|mark| line.contains(mark))
            {
                if line.matches(end).count() % 2 == 1 {
                    quoted = Some(end)
                }
                return None;
            }
            let line = line.split(';').next()?;
            let (op, items) = line.split_once(char::is_whitespace)?;
            match op {
                "import" => Some(items.trim()),
                "from" => {
                    let mut words = items.split_whitespace();
                    let module = words.next()?;
                    (words.next()? == "import").then_some(module)
                }
                _ => None,
            }
        })
        .flat_map(|items| items.split(','))
        .filter_map(|entry| entry.split_whitespace().next()?.split('.').next())
}

fn imports(src: &Sources) -> BTreeSet<&'static str> {
    let mut names = BTreeSet::new();
    for (file, body) in src {
        if !file.ends_with(".py") {
            continue;
        }
        for module in modules(body) {
            let dist = match module {
                "requests" => "requests",
                "charset_normalizer" => "charset-normalizer",
                "urllib3" => "urllib3",
                "certifi" => "certifi",
                "idna" => "idna",
                "packaging" => "packaging",
                "click" => "click",
                "tomli" => "tomli",
                "six" => "six",
                "dateutil" => "python-dateutil",
                "tabulate" => "tabulate",
                "colorama" => "colorama",
                "pytz" => "pytz",
                _ => continue,
            };
            if !src.contains_key(&format!("{module}.py"))
                && !src
                    .keys()
                    .any(|path| path.starts_with(&format!("{module}/")))
            {
                names.insert(dist);
            }
        }
    }
    names
}

fn requirements(src: &Sources) -> Result<Requirements> {
    let mut list = Requirements::new();
    for (file, body) in src {
        if !file.eq_ignore_ascii_case("requirements.txt") {
            continue;
        }
        ensure!(body.len() <= 64 * 1024, "requirements.txt dépasse 64 Kio.");
        for (i, text) in body.trim_start_matches('\u{feff}').lines().enumerate() {
            let line = text.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let spec = line.split_once(" #").map_or(line, |(s, _)| s.trim());
            register(&mut list, spec)
                .with_context(|| format!("requirements.txt, ligne {}", i + 1))?;
        }
    }
    for package in imports(src) {
        register(&mut list, package)?;
    }
    Ok(list)
}

fn active(marker: &str) -> Result<bool> {
    // Aucun extra n'est activé. Une expression composée non triviale doit
    // être indiquée à l'utilisateur au lieu d'être évaluée approximativement.
    static SINGLE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"^(extra|python_version|python_full_version|platform_system|sys_platform|os_name|platform_python_implementation)\s*(==|!=|>=|<=|>|<)\s*['"]([a-zA-Z0-9._ -]+)['"]$"#).unwrap()
    });
    if marker.contains(" and ") && !marker.contains(" or ") {
        let mut enabled = true;
        for item in marker.split(" and ") {
            enabled &= active(item)?;
        }
        return Ok(enabled);
    }
    let c = SINGLE
        .captures(marker.trim())
        .context("Condition de dépendance non prise en charge.")?;
    if matches!(&c[1], "python_version" | "python_full_version") {
        let mut r = Requirement::default();
        r.add(&format!("{}{}", &c[2], &c[3]))?;
        return Ok(r.accepts(if &c[1] == "python_version" {
            "3.14"
        } else {
            "3.14.11"
        }));
    }
    let actual = match &c[1] {
        "extra" => "",
        "platform_system" => "Windows",
        "sys_platform" => "win32",
        "os_name" => "nt",
        "platform_python_implementation" => "CPython",
        _ => unreachable!(),
    };
    ensure!(
        matches!(&c[2], "==" | "!="),
        "Comparaison de plateforme non prise en charge."
    );
    Ok((actual == &c[3]) == (&c[2] == "=="))
}

fn identity(f: &Artifact) -> Result<(String, String)> {
    ensure!(
        f.kind == "wheel" && f.name.ends_with("py3-none-any.whl") && f.size <= 8_000_000,
        "Distribution Python pure requise."
    );
    let mut parts = f.name.split('-');
    let n = name(parts.next().unwrap_or(""))?;
    let v = parts.next().context("Nom de wheel incomplet.")?;
    version(v)?;
    Ok((n, v.into()))
}

fn metadata(root: &Path, f: &Artifact, list: &mut Requirements) -> Result<()> {
    let (n, v) = identity(f)?;
    let path = policy::known_file(root, f)?;
    let mut zip = zip::ZipArchive::new(File::open(path)?)?;
    ensure!(zip.len() <= 10_000, "Archive Python trop vaste.");
    let names = zip
        .file_names()
        .filter(|s| s.ends_with(".dist-info/METADATA"))
        .collect::<Vec<_>>();
    ensure!(
        names.len() == 1 && names[0].matches('/').count() == 1,
        "Métadonnées de distribution absentes ou ambiguës."
    );
    let filename = names[0].to_owned();
    let mut body = String::new();
    zip.by_name(&filename)?
        .take(262_145)
        .read_to_string(&mut body)?;
    ensure!(
        body.len() <= 262_144,
        "Métadonnées Python trop volumineuses."
    );
    let mut headers = Vec::<String>::new();
    for line in body.lines().take_while(|line| !line.is_empty()) {
        if line.starts_with(char::is_whitespace) {
            // Les licences et certains en-têtes sont repliés sur plusieurs lignes.
            let last = headers
                .last_mut()
                .context("En-tête de distribution incomplet.")?;
            last.push(' ');
            last.push_str(line.trim());
        } else {
            headers.push(line.to_string());
        }
    }
    let mut package = None;
    let mut release = None;
    for line in &headers {
        let (key, value) = line
            .split_once(':')
            .context("En-tête de distribution Python invalide.")?;
        let value = value.trim();
        match key.to_ascii_lowercase().as_str() {
            "name" => ensure!(
                package.replace(name(value)?).is_none(),
                "Nom de paquet ambigu."
            ),
            "version" => ensure!(
                release.replace(value).is_none(),
                "Version de paquet ambiguë."
            ),
            "requires-python" => {
                let mut req = Requirement::default();
                req.add(value)?;
                ensure!(
                    req.accepts("3.14.11"),
                    "Cette version de {n} ne prend pas en charge le Python privé 3.14.11."
                );
            }
            "requires-dist" => {
                let spec = if let Some((s, marker)) = value.split_once(';') {
                    if !active(marker)? {
                        continue;
                    }
                    s.trim()
                } else {
                    value
                };
                register(list, spec).with_context(|| format!("Dépendance de {n} incompatible"))?;
            }
            _ => (),
        }
    }
    ensure!(
        package.as_ref() == Some(&n) && release == Some(v.as_str()),
        "L’identité ou la version interne de la distribution diffère de son nom."
    );
    Ok(())
}

fn matches(f: &Artifact, n: &str, req: &Requirement) -> bool {
    identity(f).is_ok_and(|(key, v)| key == n && req.accepts(&v))
        && req
            .sha
            .as_ref()
            .is_none_or(|sha| sha.eq_ignore_ascii_case(&f.sha))
}

fn cached<B: Brain>(a: &Agent<'_, B>) -> Result<Vec<Artifact>> {
    let mut found = Vec::new();
    let prior = a.db.history(&a.turn.thread, 32)?;
    let prefix = format!("Projets/{}/Bibliotheques/", a.turn.thread);
    for turn in prior
        .iter()
        .filter(|t| t.checkpoint.project == a.turn.checkpoint.project)
        .chain(std::iter::once(&*a.turn))
    {
        for data in [
            &turn.checkpoint.workspace["dependencies"]["verified"],
            &turn.extra["wheels"],
        ] {
            for item in data.as_array().into_iter().flatten() {
                let f: Artifact = serde_json::from_value(item.clone())?;
                if f.path == format!("{prefix}{}", f.name) && identity(&f).is_ok() {
                    found.push(f)
                }
            }
        }
    }
    found.sort_by_cached_key(|f| identity(f).ok().and_then(|(_, v)| version(&v).ok()));
    Ok(found)
}

pub(super) fn for_replay(turn: &crate::storage::Turn, revision: &str) -> Result<Vec<Artifact>> {
    let receipt = &turn.checkpoint.workspace["dependencies"];
    ensure!(
        receipt["revision"] == revision && receipt["verified"].is_array(),
        "Dépendances non confirmées pour cette révision. Vérifie le projet avant de le lancer."
    );
    Ok(serde_json::from_value(receipt["verified"].clone())?)
}

pub(super) async fn prepare<B: Brain>(
    a: &mut Agent<'_, B>,
    src: &Sources,
    stage: &Stage,
) -> Result<()> {
    a.check()?;
    if src.contains_key("Cargo.toml") || src.contains_key("package.json") {
        return Ok(());
    }
    let mut rules = requirements(src)?;
    ensure!(
        a.turn.checkpoint.workspace.is_null() || a.turn.checkpoint.workspace.is_object(),
        "État du projet Python illisible."
    );
    let revision = super::fingerprint(src);
    if rules.is_empty() {
        a.turn.checkpoint.workspace["dependencies"] = json!({"revision":revision,"verified":[]});
        return a.db.update(a.turn);
    }
    ensure!(
        !stage.dir.join("packages").try_exists()?,
        "Le projet contient déjà un dossier packages. Préparation isolée impossible."
    );
    let cache = cached(a)?;
    let mut selected = BTreeMap::<String, Artifact>::new();
    let mut run = 0;
    loop {
        a.check()?;
        run += 1;
        let mut needed = Vec::new();
        let mut pins = BTreeMap::new();
        let mut next = Vec::new();
        for (n, req) in &rules {
            if let Some(f) = selected.get(n) {
                ensure!(
                    matches(f, n, req),
                    "Les contraintes de versions de {n} sont incompatibles avec la distribution retenue."
                );
            } else if let Some(f) = cache.iter().rev().find(|f| matches(f, n, req)) {
                policy::known_file(a.root, f)
                    .with_context(|| format!("Cache de {n} altéré ou déplacé"))?;
                next.push(f.clone());
            } else {
                needed.push(n.clone());
                if let Some(v) = &req.pin {
                    pins.insert(n.clone(), v.clone());
                }
            }
        }
        if next.is_empty() && needed.is_empty() {
            break;
        }
        if !needed.is_empty() {
            ensure!(
                search::web_allowed(a.turn.web, &a.turn.input),
                "Mode hors ligne. Distributions Python manquantes ou incompatibles · {}",
                needed.join(", ")
            );
            let previous = &a.turn.checkpoint.workspace["dependencies"]["pending"];
            ensure!(
                !previous.is_array(),
                "La précédente acquisition de paquets a été interrompue ou refusée. Aucun renvoi automatique."
            );
            a.turn.checkpoint.workspace["dependencies"]["pending"] = json!(needed);
            a.activity(
                "Développeur",
                "work",
                run,
                "Recherche des distributions Python compatibles",
            )?;
            let acquired = packages::acquire_matching(a, &needed, &pins, |n, v| {
                rules.get(n).is_some_and(|rule| rule.accepts(v))
            })
            .await?;
            next.extend(acquired);
        }
        for f in next {
            a.check()?;
            let (n, v) = identity(&f)?;
            ensure!(
                rules.get(&n).is_some_and(|rule| matches(&f, &n, rule))
                    && !selected.contains_key(&n),
                "La version ou l’empreinte de {n} ne respecte pas le projet."
            );
            metadata(a.root, &f, &mut rules).with_context(|| format!("Contrôle de {n} {v}"))?;
            selected.insert(n, f);
        }
        let verified = selected.values().collect::<Vec<_>>();
        a.turn.checkpoint.workspace["dependencies"] = json!({"verified":verified});
        a.db.update(a.turn)?;
    }
    a.check()?;
    let packages = selected.into_values().collect::<Vec<_>>();
    let versions = packages
        .iter()
        .map(|f| identity(f).map(|(n, v)| format!("{n} {v}")))
        .collect::<Result<Vec<_>>>()?;
    a.activity(
        "Développeur",
        "work",
        run,
        format!("Bibliothèques isolées · {}", versions.join(", ")),
    )?;
    packages::extract(a.root, &stage.dir, &packages, a.cancel)?;
    a.check()?;
    // Une résolution interrompue peut alimenter le cache, mais seul un
    // ensemble extrait intégralement est réutilisable par « Essayer ».
    a.turn.checkpoint.workspace["dependencies"] = json!({"revision":revision,"verified":packages});
    a.db.update(a.turn)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        archive, bridge,
        model::Model,
        runtime::{Answer, Prompt},
        storage::{Mode, Storage, Turn},
    };
    use tokio_util::sync::CancellationToken;

    struct Offline;
    impl Brain for Offline {
        fn context(&self) -> u32 {
            4096
        }
        async fn generate(
            &self,
            _: &Prompt,
            _: &CancellationToken,
            _: impl FnMut(&str) + Send,
        ) -> Result<Answer> {
            panic!("Le contrôle local ne doit pas interroger le modèle.")
        }
    }

    #[test]
    fn lire_les_imports_utiles_sans_les_exemples() {
        let body = "\u{feff}from\ttkinter.ttk import Frame\n# import six\nimport os, requests as req\n'''exemple\nimport click\n'''\nprint('import colorama')\nimport datetime; print(1)";
        assert_eq!(
            modules(body).collect::<Vec<_>>(),
            ["tkinter", "os", "requests", "datetime"]
        );
    }

    #[test]
    fn exigences_strictes_imports_et_modules_locaux() -> Result<()> {
        let files=Sources::from([
            ("requirements.txt".into(),"\u{feff}# Versions\r\nColorama == 0.4.6 # atelier\r\npython-dateutil>=2.8,<3,!=2.8.1\n".into()),
            ("main.py".into(),"import requests, six as s\nfrom dateutil import parser\nimport colorama\n# import click\n\"\"\"\nimport click\n\"\"\"\n".into()),
            ("requests.py".into(),"# module interne".into()),
        ]);
        let rules = requirements(&files)?;
        assert_eq!(rules.len(), 3);
        assert_eq!(rules["colorama"].pin.as_deref(), Some("0.4.6"));
        let date = &rules["python-dateutil"];
        assert!(date.accepts("2.12") && !date.accepts("2.8.1") && !date.accepts("3.0"));
        assert!(!rules.contains_key("requests") && !rules.contains_key("click"));
        for bad in [
            "-r autres.txt",
            "--index-url https://local",
            "nom @ https://ailleurs",
            "git+https://site",
            "colorama>=0.5\nColorama==0.4.6",
            "six[extra]",
            "six==1.*",
            "pkg===2",
            "a;b",
            "x>=1,",
            "x==2 --hash=sha256:012",
        ] {
            let src = Sources::from([("requirements.txt".into(), bad.into())]);
            assert!(requirements(&src).is_err(), "Ligne acceptée · {bad}");
        }
        let mut compat = Requirement::default();
        compat.add("~=1.4.5")?;
        assert!(compat.accepts("1.4.12") && !compat.accepts("1.5"));
        assert!(active("sys_platform == 'win32'")?);
        assert!(!active("extra == 'docs' and python_version > '3.10'")?);
        assert!(active("condition_inconnue").is_err());
        Ok(())
    }

    fn wheel(root: &Path, thread: &str, n: &str, v: &str, deps: &str) -> Result<Artifact> {
        let folder = format!("Projets/{thread}/Bibliotheques");
        policy::checked_dir(root, &folder)?;
        let file = format!("{folder}/{n}-{v}-py3-none-any.whl");
        archive::create(&[
            (format!("{n}/__init__.py"),format!("__version__ = '{v}'\n").into_bytes()),
            (format!("{n}-{v}.dist-info/METADATA"),format!("Metadata-Version: 2.2\nName: {n}\nVersion: {v}\nLicense: exemple\n    suite de licence\n{deps}\n\nDocument de test").into_bytes())
        ],&root.join(&file))?;
        policy::record(root, &file, "wheel")
    }

    #[tokio::test]
    async fn cache_hors_ligne_epingle_transitif_et_alteration() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        let db = Storage::open(root)?;
        let b = bridge::mock();
        let cancel = CancellationToken::new();
        let mut earlier = Turn::new("".into(), "Projet de test".into(), Mode::Dev, Model::Small);
        earlier.checkpoint.project = "projet".into();
        let old = wheel(
            root,
            &earlier.thread,
            "fictif",
            "1.0",
            "Requires-Python: >=3.8\nRequires-Dist: six >= 1.1, <2\nRequires-Dist: doc; extra == 'doc'",
        )?;
        let new = wheel(root, &earlier.thread, "fictif", "1.2", "")?;
        let dep = wheel(root, &earlier.thread, "six", "1.17", "")?;
        earlier.checkpoint.workspace = json!({"dependencies":{"verified":[old,new,dep]}});
        earlier.status = "done".into();
        db.begin(&earlier, "")?;
        let mut t = Turn::new(
            earlier.thread.clone(),
            "Sans Internet".into(),
            Mode::Dev,
            Model::Small,
        );
        t.checkpoint.project = earlier.checkpoint.project.clone();
        db.begin(&t, &earlier.thread)?;
        let mut a = Agent::new(&Offline, &mut t, &cancel, &db, &b, root, String::new())?;
        let src = Sources::from([
            (
                "requirements.txt".into(),
                format!("fictif==1.0 --hash=sha256:{}", old.sha),
            ),
            ("main.py".into(), "import fictif".into()),
        ]);
        let stage = Stage::create(root, &src)?;
        prepare(&mut a, &src, &stage).await?;
        assert_eq!(
            std::fs::read_to_string(stage.dir.join("packages/fictif/__init__.py"))?,
            "__version__ = '1.0'\n"
        );
        assert!(stage.dir.join("packages/six/__init__.py").is_file());
        assert_eq!(
            a.turn.checkpoint.workspace["dependencies"]["verified"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert!(b.pending_test().is_none() && a.calls == 0);
        let revision = super::super::fingerprint(&src);
        assert_eq!(for_replay(a.turn, &revision)?.len(), 2);
        let simple = Sources::from([("main.py".into(), "print('sans paquet')".into())]);
        let next = super::super::fingerprint(&simple);
        assert!(for_replay(a.turn, &next).is_err());
        let empty = Stage::create(root, &simple)?;
        prepare(&mut a, &simple, &empty).await?;
        let reopened = db.turn(&a.turn.id)?;
        let list = for_replay(&reopened, &next)?;
        assert!(list.is_empty() && for_replay(&reopened, &revision).is_err());
        packages::extract(root, &empty.dir, &list, &cancel)?;
        assert!(!empty.dir.join("packages").exists());
        let changed = Stage::create(root, &src)?;
        std::fs::write(root.join(&old.path), "altéré")?;
        let error = prepare(&mut a, &src, &changed).await.unwrap_err();
        assert!(error.to_string().contains("altéré"));
        assert!(!changed.dir.join("packages").exists());
        Ok(())
    }

    #[tokio::test]
    #[ignore = "Python privé et vrai import de wheel dans le terminal Windows isolé"]
    async fn import_wheel_locale_sans_python_global() -> Result<()> {
        let tmp = tempfile::tempdir_in("target")?;
        let data = tmp.path().canonicalize()?;
        let db = Storage::open(&data)?;
        let token = CancellationToken::new();
        let b = bridge::mock();
        let mut t = Turn::new(
            String::new(),
            "Vérifie ce projet".into(),
            Mode::Dev,
            Model::Small,
        );
        t.web = false;
        t.checkpoint.project = "exemple".into();
        let package = wheel(&data, &t.thread, "fictif", "1.2", "")?;
        t.checkpoint.workspace = json!({"dependencies":{"verified":[package]}});
        db.begin(&t, "")?;
        let mut a = Agent::new(&Offline, &mut t, &token, &db, &b, &data, String::new())?;
        let src = Sources::from([
            ("requirements.txt".into(),"fictif==1.2".into()),
            ("main.py".into(),"import fictif\nprint('Bibliothèque', fictif.__version__)\n".into()),
            ("test_main.py".into(),"import fictif, unittest\nclass TestImport(unittest.TestCase):\n    def test_version(self):\n        self.assertEqual(fictif.__version__, '1.2')\n".into()),
        ]);
        let proof = crate::studio::verify::check(&mut a, &src, 1, false).await?;
        assert!(proof.success() && proof.passed == 1, "{}", proof.issue);
        assert!(proof.checks.iter().any(|s| s.contains("Bibliothèque 1.2")));
        assert!(b.pending_test().is_none() && a.calls == 0);
        Ok(())
    }

    #[tokio::test]
    async fn cache_incompatible_ou_indisponible_aucun_aspect_reseau() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        let db = Storage::open(root)?;
        let b = bridge::mock();
        let cancel = CancellationToken::new();
        let mut t = Turn::new(
            String::new(),
            "Sans Internet".into(),
            Mode::Dev,
            Model::Small,
        );
        t.checkpoint.project = "projet".into();
        let dep = wheel(
            root,
            &t.thread,
            "colorama",
            "0.4.6",
            "Requires-Python: <3.10",
        )?;
        t.checkpoint.workspace = json!({"dependencies":{"verified":[dep]}});
        db.begin(&t, "")?;
        let mut a = Agent::new(&Offline, &mut t, &cancel, &db, &b, root, String::new())?;
        for (requirement, motif) in [
            ("colorama==0.4.6", "3.14.11"),
            ("colorama==0.3.1", "hors ligne"),
            ("-r requirements-local.txt", "ligne 1"),
        ] {
            let mut src = Sources::from([("requirements.txt".into(), requirement.into())]);
            let stage = Stage::create(root, &src)?;
            let err = prepare(&mut a, &src, &stage).await.unwrap_err();
            assert!(format!("{err:#}").contains(motif), "{err:#}");
            assert!(!stage.dir.join("packages").exists());
            src.insert("Cargo.toml".into(), String::new());
            prepare(&mut a, &src, &stage).await?;
        }
        assert!(b.pending_test().is_none());
        Ok(())
    }
}
