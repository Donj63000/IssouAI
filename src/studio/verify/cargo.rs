//! La liste des exécutables vient des événements de cette compilation, jamais
//! d'un parcours de target/debug où peuvent subsister des fichiers périmés.
use super::*;

pub(super) const BUILD: &str =
    "cargo build --offline -j 1 --message-format=json-render-diagnostics";
pub(super) const METADATA: &str = "cargo metadata --offline --no-deps --format-version 1";

pub(super) struct Target {
    package: String,
    entry: Option<String>,
    pub file: PathBuf,
}
type Targets = BTreeMap<String, Target>;

fn local_path(path: &Path) -> &Path {
    // Rust peut avoir ajouté le préfixe verbatim à la racine, alors que
    // Cargo utilise les chemins DOS du répertoire courant de son terminal.
    path.to_str()
        .and_then(|s| s.strip_prefix(r"\\?\"))
        .map(Path::new)
        .unwrap_or(path)
}

pub(super) fn artifacts(stage: &Stage, log: &str) -> Result<Targets> {
    let mut bins = Targets::new();
    let mut names = BTreeSet::new();
    let mut finished = false;
    ensure!(
        !log.contains("[… sortie tronquée à 64 Kio …]"),
        "Journal de compilation tronqué. Impossible de recenser les exécutables."
    );
    for line in log.lines() {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if value["reason"] == "build-finished" {
            ensure!(
                !finished && value["success"] == true,
                "Bilan de compilation ambigu ou en échec."
            );
            finished = true;
            continue;
        }
        let target = &value["target"];
        if value["reason"] != "compiler-artifact" || target["kind"][0] != "bin" {
            continue;
        }
        ensure!(!finished, "Binaire annoncé après la fin de la compilation.");
        let name = target["name"].as_str().context("Nom de cible manquant.")?;
        ensure!(
            policy::leaf(name)
                && !name.starts_with('-')
                && name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
                && names.insert(name.to_ascii_lowercase()),
            "Nom de cible Cargo ambigu ou non pris en charge."
        );
        let package = value["package_id"]
            .as_str()
            .context("Paquet du binaire absent.")?
            .to_owned();
        let announced = Path::new(
            value["executable"]
                .as_str()
                .context("Chemin de l’exécutable Cargo absent.")?,
        );
        let file = policy::safe_join(&stage.dir, &format!("target/debug/{name}.exe"))?;
        // Je ne résous jamais un chemin arbitraire transmis par le processus.
        ensure!(
            local_path(announced) == local_path(&file) && file.is_file(),
            "Exécutable Cargo absent ou extérieur à la compilation · {name}"
        );
        let entry = target["src_path"]
            .as_str()
            .and_then(|path| {
                local_path(Path::new(path))
                    .strip_prefix(local_path(&stage.dir))
                    .ok()
            })
            .and_then(Path::to_str)
            .map(|p| p.replace('\\', "/"));
        bins.insert(
            name.into(),
            Target {
                package,
                entry,
                file,
            },
        );
    }
    ensure!(finished, "Bilan de la compilation Cargo absent.");
    Ok(bins)
}

fn choices(bins: &Targets) -> String {
    bins.keys().cloned().collect::<Vec<_>>().join(", ")
}

pub(super) fn requested(bins: &Targets, input: &str) -> Result<Option<String>> {
    let words = input
        .split_whitespace()
        .map(|s| {
            s.trim_matches(['\'', '"', '`', '«', '»', '(', ')', ',', ';', ':', '!', '?'])
                .trim_end_matches('.')
        })
        .collect::<Vec<_>>();
    // Un sélecteur explicite prime sur les autres noms présents dans le texte.
    // Une faute de frappe ne doit pas faire lancer la cible par défaut.
    let mut explicit = BTreeSet::new();
    let mut mentions = BTreeSet::new();
    for (i, &word) in words.iter().enumerate() {
        let flag = if word == "--bin" {
            Some(*words.get(i + 1).context("Précise un nom après --bin.")?)
        } else {
            word.strip_prefix("--bin=")
        };
        if let Some(name) = flag {
            ensure!(
                bins.contains_key(name),
                "La cible demandée n’a pas été compilée. Cibles disponibles · {}",
                choices(bins)
            );
            explicit.insert(name);
        } else {
            let name = word.strip_suffix(".exe").unwrap_or(word);
            if bins.contains_key(name) {
                mentions.insert(name);
            }
        }
    }
    let selected = if !explicit.is_empty() || bins.len() < 2 {
        explicit
    } else {
        mentions
    };
    ensure!(
        selected.len() < 2,
        "Plusieurs cibles mentionnées. Indique une seule cible avec --bin parmi {}.",
        choices(bins)
    );
    if let Some(name) = selected.first() {
        return Ok(Some((*name).to_owned()));
    }
    Ok(if bins.len() == 1 {
        bins.keys().next().cloned()
    } else {
        None
    })
}

pub(super) fn declared(bins: &Targets, log: &str) -> Result<String> {
    // Cargo interprète lui-même default-run et les tables du manifeste.
    let mut reports = log
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|v| v["packages"].is_array());
    let report = reports
        .next()
        .context("Métadonnées Cargo absentes ou tronquées.")?;
    ensure!(reports.next().is_none(), "Métadonnées Cargo ambiguës.");
    let packages = report["packages"].as_array().unwrap();
    let mut defaults = packages.iter().filter_map(|p| {
        let name = p["default_run"].as_str()?;
        (p["id"].as_str()? == bins.get(name)?.package).then_some(name)
    });
    let first = defaults.next();
    ensure!(
        first.is_some() && defaults.next().is_none(),
        "Plusieurs exécutables, sans cible par défaut unique. Précise --bin suivi d’un nom parmi {}.",
        choices(bins)
    );
    Ok(first.unwrap().to_owned())
}

pub(super) fn graphical(src: &Sources, bins: &Targets, selected: &str) -> bool {
    if bins.len() == 1 {
        return detects_gui(Language::Cargo, src);
    }
    let others = bins
        .iter()
        .filter(|(k, _)| k.as_str() != selected)
        .filter_map(|(_, target)| target.entry.as_deref())
        .collect::<BTreeSet<_>>();
    let relevant = src
        .iter()
        .filter(|(k, _)| k.ends_with(".rs") && !others.contains(k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    detects_gui(Language::Cargo, &relevant)
}

pub(super) fn unchanged(stage: &Stage, name: &str, binary: &[u8]) -> Result<()> {
    let current = policy::bounded(
        &policy::safe_join(&stage.dir, &name.replace('\\', "/"))?,
        32 * 1024 * 1024,
    )?;
    ensure!(current == binary, "Le binaire a changé pendant les tests.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example() -> Targets {
        ["service", "console"]
            .into_iter()
            .map(|name| {
                (
                    name.to_owned(),
                    Target {
                        package: "atelier".into(),
                        entry: Some(format!("src/bin/{name}.rs")),
                        file: PathBuf::new(),
                    },
                )
            })
            .collect()
    }

    #[test]
    fn choix_par_nom_et_priorite_de_bin() -> Result<()> {
        let mut bins = example();
        for request in [
            "Lance le service.",
            "Teste « service.exe »",
            "cargo run --bin service",
            "console puis --bin=service",
            "--bin `service`",
        ] {
            assert_eq!(
                requested(&bins, request)?.as_deref(),
                Some("service"),
                "{request}"
            );
        }
        assert!(requested(&bins, "service et console").is_err());
        assert!(requested(&bins, "Lance les microservice et consolettes")?.is_none());
        for request in [
            "--bin serveur",
            "--bin",
            "--bin=../console",
            "--bin service --bin console",
        ] {
            assert!(requested(&bins, request).is_err(), "{request}");
        }
        let src = Sources::from([
            ("src/bin/service.rs".into(), "fn main() {}".into()),
            (
                "src/bin/console.rs".into(),
                "fn main() { CreateWindowW(); }".into(),
            ),
        ]);
        assert!(!graphical(&src, &bins, "service"));
        assert!(graphical(&src, &bins, "console"));
        bins.remove("console");
        assert_eq!(
            requested(&bins, "Vérifie tout")?.as_deref(),
            Some("service")
        );
        assert!(requested(&bins, "--bin console").is_err());
        Ok(())
    }

    #[test]
    fn defaut_uniquement_du_bon_paquet() -> Result<()> {
        let bins = example();
        let good = r#"{"packages":[{"id":"atelier","default_run":"service"}]}"#;
        assert_eq!(declared(&bins, good)?, "service");
        for bad in [good.replace("atelier","autre"),good.replace("service","absent"),
            format!("{good}\n{good}"),r#"{"packages":[]}"#.into(),
            r#"{"packages":[{"id":"atelier","default_run":"service"},{"id":"atelier","default_run":"console"}]}"#.into()]{
            assert!(declared(&bins,&bad).is_err());
        }
        Ok(())
    }

    #[test]
    fn artefacts_incomplets_perimes_et_etrangers() -> Result<()> {
        assert_eq!(
            local_path(Path::new(r"\\?\C:\Dossier é")),
            Path::new(r"C:\Dossier é")
        );
        let tmp = tempfile::tempdir()?;
        let stage = Stage {
            dir: tmp.path().to_owned(),
        };
        let folder = policy::checked_dir(&stage.dir, "target/debug")?;
        let file = folder.join("atelier.exe");
        fs::write(&file, b"initial")?;
        fs::write(folder.join("ancien.exe"), b"perime")?;
        let line=json!({"reason":"compiler-artifact","target":{"name":"atelier","kind":["bin"]},"executable":file,"package_id":"atelier"}).to_string();
        let end = r#"{"reason":"build-finished","success":true}"#;
        let report = format!("{line}\n{end}");
        let bins = artifacts(&stage, &report)?;
        assert_eq!(bins.len(), 1);
        assert_eq!(bins["atelier"].file, file);
        assert!(artifacts(&stage, &line).is_err());
        assert!(artifacts(&stage, &report.replace("atelier.exe", "ancien.exe")).is_err());
        assert!(artifacts(&stage, &format!("{line}\n{report}")).is_err());
        assert!(artifacts(&stage, &format!("[… sortie tronquée à 64 Kio …]\n{report}")).is_err());
        fs::write(&file, b"remplace")?;
        assert!(unchanged(&stage, "target/debug/atelier.exe", b"initial").is_err());
        Ok(())
    }

    #[test]
    fn echec_de_compilation_ne_recycle_pas_un_ancien_executable() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let stage = Stage {
            dir: tmp.path().to_owned(),
        };
        let folder = policy::checked_dir(&stage.dir, "target/debug")?;
        let file = folder.join("service.exe");
        fs::write(&file, b"ancienne revision")?;
        let previous = json!({
            "reason":"compiler-artifact","target":{"name":"service","kind":["bin"]},
            "package_id":"atelier","executable":file
        });
        let done = json!({"reason":"build-finished","success":true});
        let failed = json!({"reason":"build-finished","success":false});
        let baseline = artifacts(&stage, &format!("{previous}\n{done}"))?;
        assert_eq!(
            requested(&baseline, "--bin service")?.as_deref(),
            Some("service")
        );
        // Même si une autre cible a déjà été annoncée avant l'erreur,
        // aucun des exécutables du dossier ne vaut preuve de réussite.
        for log in [failed.to_string(), format!("{previous}\n{failed}")] {
            assert!(artifacts(&stage, &log).is_err());
        }
        assert_eq!(fs::read(file)?, b"ancienne revision");
        Ok(())
    }

    #[tokio::test]
    #[ignore = "Compilation Cargo de deux exécutables réels dans AppContainer"]
    async fn cargo_deux_cibles_reelles() -> Result<()> {
        let tmp = tempfile::tempdir_in(std::env::current_dir()?.join("target"))?;
        let sources=Sources::from([
            ("Cargo.toml".into(),"[package]\nname='atelier'\nversion='0.1.0'\nedition='2021'\ndefault-run='service'\n".into()),
            ("src/bin/service.rs".into(),r#"fn main(){println!("SERVICE-127");} #[test] fn positif(){assert!(2>0);}"#.into()),
            ("src/bin/console.rs".into(),r#"fn main(){println!("CONSOLE-258");} #[test] fn somme(){assert_eq!(2+3,5);}"#.into())
        ]);
        let stage = Stage::create(tmp.path(), &sources)?;
        let token = CancellationToken::new();
        let run = async |cmd: &str| -> Result<String> {
            let result = command(
                &stage.dir,
                tmp.path(),
                cmd,
                false,
                &token,
                None,
                Arc::new(|_| {}),
            )
            .await?;
            ensure!(result.code == 0, "{cmd} · {}", result.text);
            Ok(result.text)
        };
        let bins = artifacts(&stage, &run(BUILD).await?)?;
        assert_eq!(bins.len(), 2);
        assert_eq!(declared(&bins, &run(METADATA).await?)?, "service");
        assert_eq!(cargo_count(&run("cargo test --offline -j 1").await?)?, 2);
        for (name, expected) in [("service", "SERVICE-127"), ("console", "CONSOLE-258")] {
            let selected = requested(&bins, &format!("--bin {name}"))?.unwrap();
            let observed = run(&format!("target\\debug\\{selected}.exe")).await?;
            assert!(observed.contains(expected), "{observed}");
            println!("{name} · {}", observed.trim());
        }
        // La deuxième construction échoue dans le même répertoire. Je garde
        // exprès le premier exécutable pour éprouver l'invalidation du bilan.
        let old = fs::read(&bins["service"].file)?;
        fs::write(
            stage.dir.join("src/bin/console.rs"),
            "compile_error!(\"echec_temoin\"); fn main() {}",
        )?;
        let failed = command(
            &stage.dir,
            tmp.path(),
            BUILD,
            false,
            &token,
            None,
            Arc::new(|_| {}),
        )
        .await?;
        ensure!(
            failed.code != 0 && failed.text.contains("echec_temoin"),
            "Échec non reproduit · {}",
            failed.text
        );
        assert_eq!(fs::read(&bins["service"].file)?, old);
        assert!(artifacts(&stage, &failed.text).is_err());
        Ok(())
    }
}
