use super::*;
use tempfile::{TempDir, tempdir};

struct Sample {
    _tmp: TempDir,
    data: PathBuf,
    root: PathBuf,
    other: PathBuf,
    project: Project,
}
fn sample() -> Result<Sample> {
    let tmp = tempdir()?;
    let data = tmp.path().join("Profil");
    let root = tmp.path().join("Premier essai é");
    let other = tmp.path().join("Autre projet");
    for path in [&data, &root, &other] {
        fs::create_dir(path)?
    }
    let project = Project::open(&data, &root)?;
    Ok(Sample {
        _tmp: tmp,
        data,
        root,
        other,
        project,
    })
}

fn change(path: &str, old: Option<&str>, new: Option<&str>) -> Change {
    Change {
        path: path.into(),
        revision: old.map(|s| digest(s.as_bytes())).unwrap_or_default(),
        content: new.map(str::to_owned),
    }
}

#[test]
fn droits_par_projet_et_revocation() -> Result<()> {
    let mut t = sample()?;
    fs::write(t.other.join("a.md"), "contenu")?;
    let a = &mut t.project;
    assert_eq!(a.level, "project");
    assert!(a.set_level(&t.data, "full").is_err());
    a.grant(&t.data, &t.other)?;
    let link = format!("@{}/a.md", a.grants[0].id);
    assert_eq!(a.read(&link)?["content"], "contenu");
    assert_eq!(Project::open(&t.data, &t.root)?, *a);
    let b = Project::open(&t.data, &t.other)?;
    assert_eq!(b.level, "project");
    assert!(b.read(&link).is_err());
    let outdated = a.clone();
    a.set_level(&t.data, "project")?;
    assert!(outdated.read(&link).is_err());
    assert!(a.read(&link).is_err());
    a.set_level(&t.data, "extended")?;
    a.apply(
        &t.data,
        vec![change(&link, Some("contenu"), Some("édition"))],
    )?;
    assert_eq!(fs::read_to_string(t.other.join("a.md"))?, "édition");
    let id = a.grants[0].id.clone();
    a.revoke(&t.data, &id)?;
    assert!(a.read(&link).is_err());
    assert!(
        outdated
            .apply(&t.data, vec![change(&link, Some("édition"), Some("non"))])
            .is_err()
    );
    assert!(a.last_patch(&t.data)?.is_empty());
    assert!(Project::load(&t.data, &a.id)?.grants.is_empty());
    Ok(())
}

#[test]
fn profil_identite_et_alteration() -> Result<()> {
    let mut t = sample()?;
    assert!(Project::open(&t.data, t.data.parent().unwrap()).is_err());
    assert!(t.project.grant(&t.data, &t.data).is_err());
    assert!(Project::load(&t.data, "../..").is_err());
    let id = t.project.id.clone();
    fs::rename(&t.root, t.root.with_file_name("Ancien"))?;
    fs::create_dir(&t.root)?;
    assert!(Project::load(&t.data, &id).is_err());
    assert_ne!(Project::open(&t.data, &t.root)?.id, id);
    let b = Project::open(&t.data, &t.other)?;
    let meta = t.data.join("Espaces").join(&b.id).join("droits.bin");
    let mut data = fs::read(&meta)?;
    let n = data.len() / 2;
    data[n] ^= 1;
    fs::write(&meta, data)?;
    assert!(Project::load(&t.data, &b.id).is_err());
    assert!(b.list("", 0).is_err());
    Ok(())
}

#[test]
fn patch_complet_et_conflit_manuel() -> Result<()> {
    let t = sample()?;
    let p = &t.project;
    let original = "début\r\nvaleur = 1\r\nsans saut";
    let edited = "début\r\nvaleur = 2\r\nsans saut";
    fs::write(t.root.join("a.txt"), original)?;
    fs::write(t.root.join("retirer.txt"), "obsolète")?;
    let read = p.read("a.txt")?;
    assert_eq!(read["revision"], digest(original.as_bytes()));
    let patch = p.apply(
        &t.data,
        vec![
            change("a.txt", Some(original), Some(edited)),
            change("src/été/main.rs", None, Some("fn main() {}\n")),
            change("retirer.txt", Some("obsolète"), None),
        ],
    )?;
    assert!(patch.contains("-valeur = 1\r\n+valeur = 2\r\n"));
    assert!(patch.contains("+++ b/src/été/main.rs") && patch.contains("+++ /dev/null"));
    assert!(patch.contains("\\ No newline at end of file"));
    assert_eq!(fs::read_to_string(t.root.join("a.txt"))?, edited);
    assert!(!t.root.join("retirer.txt").exists());
    fs::write(t.root.join("a.txt"), "ajout manuel")?;
    assert!(
        p.apply(
            &t.data,
            vec![
                change("src/été/main.rs", Some("fn main() {}\n"), Some("erreur")),
                change("a.txt", Some(edited), Some(original))
            ]
        )
        .is_err()
    );
    assert_eq!(p.read("a.txt")?["content"], "ajout manuel");
    assert_eq!(p.read("src/été/main.rs")?["content"], "fn main() {}\n");
    assert_eq!(Project::load(&t.data, &p.id)?.last_patch(&t.data)?, patch);
    assert!(
        p.apply(&t.data, vec![change("a.txt", None, Some("non"))])
            .is_err()
    );
    Ok(())
}

#[test]
fn refus_secrets_binaires_liens_et_alias() -> Result<()> {
    let t = sample()?;
    let p = &t.project;
    fs::write(t.root.join(".env"), "SECRET=dummy")?;
    fs::write(t.root.join("brut.dat"), [0, 255, 1])?;
    fs::write(t.other.join("a.txt"), "privé")?;
    fs::hard_link(t.other.join("a.txt"), t.root.join("copie.txt"))?;
    for path in [
        ".env",
        ".ENV.local",
        "secrets.json",
        "cle.pem",
        "private.key",
        ".git/config",
        "f:flux",
        "NUL.rs",
        "AUX",
        "..",
        "../test",
        "C:/temp/a",
        "a\\b",
        "@perdu/a",
        "brut.dat",
        "copie.txt",
        "mal./f",
        "TILDE~1/secret",
    ] {
        assert!(p.read(path).is_err(), "{path}");
        assert!(
            p.apply(&t.data, vec![change(path, None, Some("nouveau"))])
                .is_err(),
            "{path}"
        );
    }
    assert!(
        p.apply(
            &t.data,
            vec![change("a", None, Some("a")), change("A", None, Some("b"))]
        )
        .is_err()
    );
    assert!(
        p.apply(&t.data, vec![change("a", None, Some("x\0y"))])
            .is_err()
    );
    assert!(
        p.apply(
            &t.data,
            vec![change("a", None, Some("-----BEGIN PRIVATE KEY-----"))]
        )
        .is_err()
    );
    assert_eq!(fs::read_to_string(t.other.join("a.txt"))?, "privé");
    Ok(())
}

#[test]
fn pages_et_patch_non_tronque() -> Result<()> {
    let t = sample()?;
    for n in 0..103 {
        fs::write(t.root.join(format!("{n:03}.txt")), "")?
    }
    let first = t.project.list("", 0)?;
    assert_eq!(first["entries"].as_array().unwrap().len(), 100);
    assert_eq!(first["more"], true);
    let last = t.project.list("", 100)?;
    assert_eq!(last["entries"][0]["name"], "100.txt");
    assert_eq!(last["more"], false);
    let new = "abc\n".repeat(3000) + "fin";
    let patch = t
        .project
        .apply(&t.data, vec![change("000.txt", Some(""), Some(&new))])?;
    assert!(patch.len() > 15000 && patch.contains("+fin"));
    assert_eq!(t.project.read("000.txt")?["content"], new);
    Ok(())
}

fn git_local(root: &Path, args: &[&str]) -> Result<()> {
    // Ces commandes ne doivent en aucun cas viser le dépôt qui contient les essais.
    let output = std::process::Command::new("git")
        .current_dir(root)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_COMMON_DIR")
        .env("GIT_CEILING_DIRECTORIES", root.parent().unwrap())
        .args([
            "-c",
            "core.autocrlf=false",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.hooksPath=NUL",
        ])
        .args(args)
        .output()?;
    ensure!(
        output.status.success(),
        "git {args:?} · {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}

#[test]
fn reouverture_depot_profond_index_et_retouche_conserves() -> Result<()> {
    let t = sample()?;
    let sub = "src/atelier/pièces/à contrôler/édition";
    let dir = t.root.join(sub);
    fs::create_dir_all(&dir)?;
    fs::write(
        t.root.join("Cargo.toml"),
        "[package]\nname=\"atelier\"\nversion=\"0.1.0\"\n",
    )?;
    for n in 0..24 {
        fs::write(
            dir.join(format!("module{n}.rs")),
            format!("// mesuré {n}\r\n"),
        )?;
    }
    git_local(&t.root, &["init", "--quiet"])?;
    git_local(&t.root, &["add", "--", "Cargo.toml", "src"])?;
    let index = t.root.join(".git/index");
    let avant = fs::read(&index)?;
    let modified = "// retouche manuelle non indexée\r\n";
    fs::write(dir.join("module11.rs"), modified)?;
    let p = Project::open(&t.data, &t.root)?;
    let saved = Project::load(&t.data, &p.id)?;
    assert_eq!(saved.id, t.project.id);
    assert_eq!(saved.list(sub, 0)?["entries"].as_array().unwrap().len(), 24);
    for n in 0..24 {
        let name = format!("module{n}.rs");
        let body = if n == 11 {
            modified.to_owned()
        } else {
            format!("// mesuré {n}\r\n")
        };
        assert_eq!(saved.read(&format!("{sub}/{name}"))?["content"], body);
        assert_eq!(fs::read(dir.join(name))?, body.as_bytes());
    }
    assert_eq!(fs::read(index)?, avant);
    Ok(())
}

#[test]
fn patch_complet_rejoue_par_git_et_renommage() -> Result<()> {
    let t = sample()?;
    // Le dossier témoin conserve les octets d'avant le patch, indépendamment
    // du moteur de remplacement. Le renommage est une création et un retrait.
    let old = "titre\r\nprécédent\r\nfin sans saut";
    let new = "titre\r\ncorrigé\r\nfin sans saut";
    let texte = "détail ajouté\r\n".repeat(900) + "dernière ligne";
    for root in [&t.root, &t.other] {
        fs::write(root.join("rapport.txt"), old)?;
        fs::write(root.join("ancien.rs"), "// code\n")?;
        fs::write(root.join("retirer.txt"), "obsolète")?;
    }
    let patch = t.project.apply(
        &t.data,
        vec![
            change("rapport.txt", Some(old), Some(new)),
            change("ancien.rs", Some("// code\n"), None),
            change("atelier/été.rs", None, Some("// code\n")),
            change("retirer.txt", Some("obsolète"), None),
            change("fiches/mesures.txt", None, Some(&texte)),
        ],
    )?;
    assert!(patch.len() > 15000);
    assert_eq!(t.project.last_patch(&t.data)?, patch);
    let diff = t.other.join("lot.patch");
    fs::write(&diff, patch.as_bytes())?;
    git_local(&t.other, &["init", "--quiet"])?;
    git_local(
        &t.other,
        &["apply", "--check", "--whitespace=nowarn", "lot.patch"],
    )?;
    assert_eq!(fs::read_to_string(t.other.join("rapport.txt"))?, old);
    git_local(&t.other, &["apply", "--whitespace=nowarn", "lot.patch"])?;
    for (name, expected) in [
        ("rapport.txt", new),
        ("atelier/été.rs", "// code\n"),
        ("fiches/mesures.txt", texte.as_str()),
    ] {
        assert_eq!(fs::read(t.root.join(name))?, expected.as_bytes());
        assert_eq!(fs::read(t.other.join(name))?, expected.as_bytes());
    }
    for root in [&t.root, &t.other] {
        assert!(!root.join("ancien.rs").exists() && !root.join("retirer.txt").exists());
    }
    Ok(())
}

#[tokio::test]
#[ignore = "Vraie jonction NTFS temporaire et processus fils AppContainer"]
async fn jonction_ntfs_refusee_et_processus_fils() -> Result<()> {
    let tmp = tempfile::tempdir_in(std::env::current_dir()?.join("target"))?;
    let data = tmp.path().join("profil");
    let root = tmp.path().join("zone");
    let outside = tmp.path().join("externe");
    for folder in [&data, &root, &outside] {
        fs::create_dir(folder)?;
    }
    fs::write(outside.join("temoin.txt"), "intact")?;
    // Les deux chemins sont constants et ne ciblent que ce répertoire temporaire.
    let result = std::process::Command::new("cmd.exe")
        .current_dir(tmp.path())
        .args(["/d", "/c", "mklink", "/J", r"zone\lien", "externe"])
        .output()?;
    ensure!(
        result.status.success(),
        "Création de la jonction : {}",
        String::from_utf8_lossy(&result.stderr)
    );
    let link = root.join("lien");
    assert_eq!(link.canonicalize()?, outside.canonicalize()?);
    let p = Project::open(&data, &root)?;
    assert!(p.list("", 0)?["entries"].as_array().unwrap().is_empty());
    assert!(p.read("lien/temoin.txt").is_err());
    assert!(p.list("lien", 0).is_err());
    assert!(
        p.apply(
            &data,
            vec![change("lien/temoin.txt", Some("intact"), Some("écriture"))]
        )
        .is_err()
    );
    fs::write(
        root.join("controle.py"),
        r#"from pathlib import Path
assert Path('controle.py').is_file()
target = Path('lien/temoin.txt')
assert not target.exists()
try:
    target.write_text('modification')
except (FileNotFoundError, PermissionError):
    print('JONCTION_REFUSEE')
else:
    raise AssertionError("Ecriture inattendue")
assert not target.exists()
"#,
    )?;
    let (tx, rx) = std::sync::mpsc::channel();
    drop(tx);
    let log = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let capture = log.clone();
    let code = crate::studio::manual(
        &data,
        &p,
        false,
        "python -I -S -B controle.py",
        &crate::bridge::mock(),
        &platform::id(),
        &tokio_util::sync::CancellationToken::new(),
        rx,
        std::sync::Arc::new(move |text| capture.lock().unwrap().push_str(&text)),
        None,
    )
    .await?;
    let output = log.lock().unwrap();
    assert!(
        code == 0 && output.contains("JONCTION_REFUSEE"),
        "Sortie {code} · {output}"
    );
    assert_eq!(fs::read_to_string(outside.join("temoin.txt"))?, "intact");
    fs::remove_dir(&link)?;
    assert!(outside.join("temoin.txt").is_file());
    Ok(())
}
