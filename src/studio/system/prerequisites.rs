//! J'observe l'environnement réellement accessible au terminal du projet.
//! Un nom de paquet ne provient jamais d'un journal de compilation ni du modèle.
use super::*;
use crate::studio::{
    Sources, Stage, command,
    verify::{Language, profile},
};
use std::path::Path;

#[derive(Debug)]
pub(super) enum State {
    Missing(Vec<&'static str>, String),
    Ready(String),
}

pub(super) trait Probe: Sync {
    fn inspect(
        &self,
        lang: Language,
        root: &Path,
        cancel: &CancellationToken,
    ) -> impl Future<Output = Result<State>> + Send;
}

struct Local;

fn rust_missing(chain: bool, linker: bool, sdk: bool) -> Option<State> {
    let mut ids = Vec::new();
    let mut names = Vec::new();
    if !chain {
        ids.push(RUST);
        names.push("Cargo et rustc x64 MSVC");
    }
    if !linker || !sdk {
        ids.push(BUILD_TOOLS);
        if !linker {
            names.push("éditeur de liens MSVC x64 (link.exe et libcmt.lib)");
        }
        if !sdk {
            names.push("SDK Windows x64 (kernel32.lib et ucrt.lib)");
        }
    }
    (!ids.is_empty()).then(|| State::Missing(ids, names.join(", ")))
}

impl Probe for Local {
    async fn inspect(
        &self,
        lang: Language,
        root: &Path,
        cancel: &CancellationToken,
    ) -> Result<State> {
        ensure!(!cancel.is_cancelled(), "Préparation interrompue.");
        let cmd = match lang {
            Language::Cargo => {
                let chain = terminal::rust_dir().is_some_and(|p| p.join("bin/rustc.exe").is_file());
                let (paths, libs) = terminal::tool_paths();
                let library = |file: &str| libs.iter().any(|p| p.join(file).is_file());
                let linker =
                    paths.iter().any(|p| p.join("link.exe").is_file()) && library("libcmt.lib");
                if let Some(state) = rust_missing(
                    chain,
                    linker,
                    library("kernel32.lib") && library("ucrt.lib"),
                ) {
                    return Ok(state);
                }
                "cargo --version && rustc -Vv"
            }
            Language::Node => {
                if terminal::tools_node().is_none() {
                    return Ok(State::Missing(vec![NODE], "Node.js LTS".into()));
                }
                "node --version"
            }
            // command prépare l'archive privée contrôlée d'Issou. Une installation
            // globale de Python ne réparerait ni une archive manquante ni son empreinte.
            Language::Python => "python -I -S -B --version",
            Language::Other => bail!("Aucune sonde pour ce langage."),
        };
        // Aucune source du projet ne peut influencer les commandes de détection.
        let stage = Stage::create(root, &Sources::new())?;
        let out = command(&stage.dir, root, cmd, false, cancel, None, Arc::new(|_| {})).await?;
        ensure!(out.code == 0, "Sonde {cmd} en échec · code {}.", out.code);
        Ok(State::Ready(out.text.trim().to_owned()))
    }
}

fn version(raw: &str) -> Result<[u32; 3]> {
    let mut parts = raw.split('.');
    let mut numbers = [0; 3];
    for (i, n) in numbers.iter_mut().enumerate() {
        let Some(part) = parts.next() else {
            ensure!(i > 0, "Version vide.");
            break;
        };
        *n = part.parse().context("Version de l'outil illisible.")?;
    }
    ensure!(parts.next().is_none(), "Version de l'outil ambiguë.");
    Ok(numbers)
}

fn validate(
    lang: Language,
    src: &Sources,
    observed: &str,
    expected_node: Option<&str>,
) -> Result<String> {
    match lang {
        Language::Cargo => {
            let value = |key: &str| {
                observed
                    .lines()
                    .find_map(|line| line.strip_prefix(key)?.split_whitespace().next())
            };
            let cargo = value("cargo ").context("Version Cargo absente.")?;
            let rust = value("rustc ").context("Version rustc absente.")?;
            let host = value("host: ");
            ensure!(
                host == Some("x86_64-pc-windows-msvc"),
                "La chaîne Rust active ne cible pas Windows x64 MSVC."
            );
            let compiler = version(rust.split('-').next().unwrap_or(""))?;
            ensure!(
                compiler[..2] == version(cargo.split('-').next().unwrap_or(""))?[..2],
                "Versions Cargo {cargo} et rustc {rust} incompatibles."
            );
            let rule =
                regex::Regex::new(r#"(?m)^[ \t]*(rust-version|edition)\s*=\s*["']([0-9.]+)["']"#)?;
            for entry in rule.captures_iter(&src["Cargo.toml"]) {
                let minimum = match (&entry[1], &entry[2]) {
                    ("rust-version", v) => version(v)?,
                    ("edition", "2024") => [1, 85, 0],
                    ("edition", "2021") => [1, 56, 0],
                    _ => continue,
                };
                ensure!(
                    compiler >= minimum,
                    "rustc {rust} est incompatible avec {} {}. Aucune mise à jour automatique.",
                    &entry[1],
                    &entry[2]
                );
            }
            Ok(format!(
                "Cargo {cargo}, rustc {rust}, éditeur de liens MSVC et SDK Windows x64 détectés"
            ))
        }
        Language::Node => {
            let found = observed
                .strip_prefix('v')
                .context("Version Node.js absente.")?;
            let installed = version(found)?;
            ensure!(
                installed >= [18, 15, 0],
                "Node.js {found} ne prend pas en charge les contrôles TAP requis."
            );
            if let Some(expected) = expected_node {
                ensure!(
                    installed == version(expected)?,
                    "Node.js {found} est actif au lieu de {expected}."
                );
            }
            if let Some(package) = src.get("package.json")
                && let Ok(json) = serde_json::from_str::<Value>(package)
                && let Some(spec) = json["engines"]["node"].as_str()
            {
                ensure!(
                    node_compatible(installed, spec)?,
                    "Node.js {found} est incompatible avec la contrainte {spec}. Aucune mise à jour automatique."
                );
            }
            Ok(format!("Node.js {found} dans le terminal isolé"))
        }
        Language::Python => {
            ensure!(
                observed == "Python 3.14.11",
                "Le Python privé attendu est 3.14.11. Répare l’installation d’Issou.AI."
            );
            Ok("Python privé 3.14.11 préparé et vérifié".into())
        }
        Language::Other => bail!("Langage non reconnu."),
    }
}

// Je n'interprète que les comparaisons simples de engines.node. Je ne transforme
// jamais une contrainte non prise en charge en demande d'installation système.
fn node_compatible(installed: [u32; 3], spec: &str) -> Result<bool> {
    if spec.trim() == "*" {
        return Ok(true);
    }
    for range in spec.split("||") {
        let mut ok = true;
        let range = range.trim();
        ensure!(!range.is_empty(), "Contrainte Node.js vide.");
        for rule in range.split_whitespace() {
            let raw = rule.trim_start_matches(['>', '<', '=', '^', '~']);
            let op = &rule[..rule.len() - raw.len()];
            let number = raw.trim_end_matches(".x").trim_end_matches(".*");
            let parts = number.split('.').count();
            let target = version(number).context("Contrainte engines.node non prise en charge.")?;
            ok &= match op {
                "" | "=" => installed[..parts] == target[..parts],
                ">=" => installed >= target,
                ">" => installed[..parts] > target[..parts],
                "<" => installed < target,
                "<=" => installed[..parts] <= target[..parts],
                "^" if target[0] > 0 => installed >= target && installed[0] == target[0],
                "~" => installed >= target && installed[..parts.min(2)] == target[..parts.min(2)],
                _ => bail!("Contrainte engines.node non prise en charge."),
            };
        }
        if ok {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) fn node_offer(src: &Sources, version: &str) -> Result<()> {
    // Pour Node la version WinGet est celle de l'interpréteur, contrairement
    // à Rustup dont la version ne donne pas celle de rustc.
    if let Some(manifest) = src.get("package.json") {
        serde_json::from_str::<Value>(manifest)
            .context("package.json invalide. Installation suspendue.")?;
    }
    validate(Language::Node, src, &format!("v{version}"), None).map(|_| ())
}

pub(in crate::studio) async fn prepare<B: Brain>(
    a: &mut Agent<'_, B>,
    p: &Project,
    full: bool,
    src: &Sources,
    round: usize,
) -> Result<Vec<String>> {
    prepare_with(a, p, full, src, round, &Windows, &Local).await
}

pub(super) async fn prepare_with<B: Brain>(
    a: &mut Agent<'_, B>,
    p: &Project,
    full: bool,
    src: &Sources,
    round: usize,
    machine: &impl Machine,
    probe: &impl Probe,
) -> Result<Vec<String>> {
    let lang = profile(src);
    if lang == Language::Other {
        return Ok(vec![]);
    }
    a.activity(
        "Opérateur terminal",
        "work",
        round,
        "Contrôle des prérequis locaux du projet",
    )?;
    let mut state = probe.inspect(lang, a.root, a.cancel).await?;
    let mut report = Vec::new();
    let mut requested = BTreeSet::new();
    let mut reason = String::new();
    if let State::Missing(ids, names) = &state {
        reason = format!("Prérequis manquants · {names}.");
        for &id in ids {
            let previous = &a.turn.checkpoint.workspace["system"][id];
            ensure!(
                previous.is_null()
                    || matches!(previous["state"].as_str(), Some("pending" | "unconfirmed")),
                "{reason} Refus ou tentative déjà enregistré pour {id}. Aucun nouvel envoi. Vérifie l'installation puis reprends le projet."
            );
            requested.insert(id);
        }
    }
    // Une coupure peut survenir après le lancement de WinGet. Le nouvel
    // inventaire confirme la version sans rejouer une installation incertaine.
    for &id in match lang {
        Language::Cargo => &[RUST, BUILD_TOOLS][..],
        Language::Node => &[NODE][..],
        _ => &[],
    } {
        if matches!(
            a.turn.checkpoint.workspace["system"][id]["state"].as_str(),
            Some("pending" | "unconfirmed")
        ) {
            requested.insert(id);
        }
    }
    if !requested.is_empty() {
        a.check()?;
        ensure!(
            full,
            "{reason} L'accès Complet temporaire est nécessaire pour WinGet. Autorise-le puis reprends la mission."
        );
        ensure!(
            search::web_allowed(a.turn.web, &a.turn.input),
            "{reason} Mode hors ligne. Aucun accès à WinGet."
        );
        let detail = requested.iter().copied().collect::<Vec<_>>().join(",");
        check_scope(a, p, full, &detail)?;
        let result = tools(a, p, machine, &detail, Some(src))
            .await
            .with_context(|| format!("{reason} WinGet indisponible ou interrompu"))?;
        a.check()?;
        ensure!(
            requested.iter().all(|id| matches!(
                a.turn.checkpoint.workspace["system"][*id]["state"].as_str(),
                Some("verified" | "present")
            )),
            "{reason} {result}"
        );
        state = probe.inspect(lang, a.root, a.cancel).await?;
        report.push(result);
    }
    a.check()?;
    let observed = match state {
        State::Ready(found) => found,
        State::Missing(_, names) => bail!(
            "Outils toujours indisponibles dans le terminal isolé · {names}. Vérifie les composants et la chaîne active. Aucun nouvel envoi automatique."
        ),
    };
    let expected = a.turn.checkpoint.workspace["system"][NODE]["package"]["version"].as_str();
    let summary = validate(lang, src, &observed, expected)?;
    a.turn.checkpoint.workspace["environment"] =
        json!({"summary":summary,"revision":a.turn.checkpoint.workspace["revision"]});
    a.activity("Opérateur terminal", "work", round, &summary)?;
    report.push(summary);
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaine_windows_manquante_sans_doublon() {
        assert!(rust_missing(true, true, true).is_none());
        for (compiler, linker, sdk, expected) in [
            (false, true, true, vec![RUST]),
            (true, false, true, vec![BUILD_TOOLS]),
            (true, true, false, vec![BUILD_TOOLS]),
            (false, false, false, vec![RUST, BUILD_TOOLS]),
        ] {
            let Some(State::Missing(ids, message)) = rust_missing(compiler, linker, sdk) else {
                panic!()
            };
            assert_eq!(ids, expected);
            assert_eq!(message.contains("link.exe"), !linker);
            assert_eq!(message.contains("SDK"), !sdk);
        }
    }

    #[test]
    fn controle_versions_et_compatibilite() -> Result<()> {
        let src = Sources::from([(
            "Cargo.toml".into(),
            "[package]\nedition = \"2024\"\nrust-version = \"1.86\"".into(),
        )]);
        let tools = "cargo 1.86.0 (abc)\nrustc 1.86.0 (abc)\nhost: x86_64-pc-windows-msvc";
        validate(Language::Cargo, &src, tools, None)?;
        for bad in [
            tools.replace("1.86.0", "1.85.0"),
            tools.replace("msvc", "gnu"),
            tools.replace("cargo 1.86", "cargo 1.77"),
        ] {
            assert!(validate(Language::Cargo, &src, &bad, None).is_err());
        }
        let src = Sources::from([(
            "package.json".into(),
            r#"{"engines":{"node":"^20.0.0 || >=22 <25"}}"#.into(),
        )]);
        validate(Language::Node, &src, "v24.5.0", Some("24.5.0"))?;
        node_offer(&src, "24.5.0")?;
        assert!(node_offer(&src, "21.0.0").is_err());
        assert!(validate(Language::Node, &src, "v24.5.0", Some("24.4.0")).is_err());
        assert!(validate(Language::Node, &src, "v21.0.0", None).is_err());
        assert!(validate(Language::Node, &src, "v25.0.0", None).is_err());
        assert!(validate(Language::Python, &src, "Python 3.14.10", None).is_err());
        Ok(())
    }
}
