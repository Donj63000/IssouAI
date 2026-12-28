//! J’identifie l’exécutable de la copie d’essai, puis chaque contrôle dans sa
//! propre fenêtre. Aucune frappe, souris ou activation sur le bureau global.
use super::{Sources, Stage};
use crate::{
    agent::{Agent, Brain},
    dev::sandbox::terminal::{self, Invocation},
    platform, policy,
};
use anyhow::{Context, Result, bail, ensure};
use std::{
    fs,
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant},
};
use tokio_util::sync::CancellationToken;
use windows_sys::Win32::{
    Foundation::{HWND, INVALID_HANDLE_VALUE, WAIT_OBJECT_0, WAIT_TIMEOUT},
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
        Threading::{
            GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
            PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW, WaitForSingleObject,
        },
    },
    UI::WindowsAndMessaging::*,
};

fn target(root: &Path, exe: &str) -> Result<(String, PathBuf)> {
    let exe = Path::new(exe);
    let rel = if exe.is_absolute() {
        exe.strip_prefix(root)
            .context("Exécutable extérieur au projet d’essai.")?
    } else {
        exe
    };
    let relative = rel
        .to_str()
        .context("Nom d’exécutable illisible.")?
        .replace('\\', "/");
    ensure!(
        relative.starts_with("target/debug/")
            && relative.ends_with(".exe")
            && relative.split('/').count() == 3
            && relative
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "/-._".contains(c)),
        "Chemin du binaire de test refusé."
    );
    let path = policy::safe_join(root, &relative)?;
    ensure!(path.is_file(), "Binaire de l’essai introuvable.");
    Ok((relative.replace('/', "\\"), path.canonicalize()?))
}

fn process(pid: u32) -> Result<OwnedHandle> {
    let raw = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            pid,
        )
    };
    ensure!(
        !raw.is_null(),
        "Le processus de test n’est plus accessible."
    );
    Ok(unsafe { OwnedHandle::from_raw_handle(raw) })
}

fn alive(proc: &OwnedHandle) -> bool {
    unsafe { WaitForSingleObject(proc.as_raw_handle(), 0) == WAIT_TIMEOUT }
}

fn image(proc: &OwnedHandle) -> Result<PathBuf> {
    let mut buffer = vec![0u16; 32768];
    let mut size = buffer.len() as u32;
    ensure!(
        unsafe {
            QueryFullProcessImageNameW(proc.as_raw_handle(), 0, buffer.as_mut_ptr(), &mut size)
        } != 0,
        "Chemin du processus non vérifiable."
    );
    Ok(PathBuf::from(String::from_utf16(&buffer[..size as usize])?).canonicalize()?)
}

// Le shell lance directement target\debug\nom.exe sans passer par Cargo.
// Je n’accepte que ses enfants immédiats, même si un autre programme a le même nom.
fn children(shell: u32) -> Result<Vec<u32>> {
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    ensure!(
        snapshot != INVALID_HANDLE_VALUE,
        "Arbre des processus indisponible."
    );
    let _guard = unsafe { OwnedHandle::from_raw_handle(snapshot) };
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut ok = unsafe { Process32FirstW(snapshot, &mut entry) };
    let mut found = Vec::new();
    while ok != 0 {
        if entry.th32ParentProcessID == shell {
            found.push(entry.th32ProcessID)
        }
        ok = unsafe { Process32NextW(snapshot, &mut entry) };
    }
    Ok(found)
}

fn owner(window: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, &mut pid) };
    pid
}

fn visible(pid: u32, parent: Option<HWND>) -> Vec<HWND> {
    struct List(u32, Vec<HWND>);
    unsafe extern "system" fn collect(window: HWND, data: isize) -> i32 {
        // EnumWindows et EnumChildWindows appellent ce rappel de façon synchrone.
        let list = unsafe { &mut *(data as *mut List) };
        if owner(window) == list.0 && unsafe { IsWindowVisible(window) } != 0 {
            list.1.push(window)
        }
        i32::from(list.1.len() < 128)
    }
    let mut list = List(pid, Vec::new());
    let data = &mut list as *mut List as isize;
    unsafe {
        if let Some(h) = parent {
            EnumChildWindows(h, Some(collect), data);
        } else {
            EnumWindows(Some(collect), data);
        }
    }
    list.1
}

fn class(window: HWND) -> String {
    let mut buffer = [0; 160];
    let count = unsafe { GetClassNameW(window, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..count as usize]).to_ascii_lowercase()
}

struct Window<'a> {
    shell: OwnedHandle,
    process: OwnedHandle,
    pid: u32,
    root: HWND,
    path: &'a Path,
    stop: &'a CancellationToken,
}

impl<'a> Window<'a> {
    fn find(shell_id: u32, path: &'a Path, stop: &'a CancellationToken) -> Result<Self> {
        let shell = process(shell_id)?;
        let start = Instant::now();
        loop {
            ensure!(!stop.is_cancelled(), "Vérification arrêtée.");
            ensure!(
                alive(&shell),
                "L’application s’est fermée avant le contrôle."
            );
            for pid in children(shell_id)? {
                let Ok(process) = process(pid) else { continue };
                if !image(&process).is_ok_and(|p| p == path) {
                    continue;
                }
                let windows = visible(pid, None);
                ensure!(
                    windows.len() <= 1,
                    "Plusieurs fenêtres principales. Cible ambiguë."
                );
                if let Some(&root) = windows.first() {
                    let result = Self {
                        shell,
                        process,
                        pid,
                        root,
                        path,
                        stop,
                    };
                    result.send(root, WM_NULL, 0, 0)?;
                    return Ok(result);
                }
            }
            ensure!(
                start.elapsed() < Duration::from_secs(10),
                "Aucune fenêtre visible rattachée au binaire compilé."
            );
            thread::sleep(Duration::from_millis(70));
        }
    }
    fn validate(&self, w: HWND) -> Result<()> {
        ensure!(!self.stop.is_cancelled(), "Vérification arrêtée.");
        ensure!(
            alive(&self.shell) && alive(&self.process) && image(&self.process)? == self.path,
            "Le processus de l’essai a changé ou s’est fermé."
        );
        ensure!(
            !w.is_null()
                && owner(self.root) == self.pid
                && owner(w) == self.pid
                && unsafe { IsWindowVisible(w) } != 0
                && unsafe { GetAncestor(w, GA_ROOT) } == self.root
                && (w == self.root || unsafe { IsChild(self.root, w) } != 0),
            "Contrôle disparu ou hors de la fenêtre visée."
        );
        Ok(())
    }
    fn send(&self, w: HWND, msg: u32, param: usize, data: isize) -> Result<usize> {
        self.validate(w)?;
        let mut result = 0;
        // Tous les messages utilisés sont des messages natifs inférieurs à
        // WM_USER. Windows assure la copie des buffers Unicode entre processus.
        ensure!(
            unsafe {
                SendMessageTimeoutW(
                    w,
                    msg,
                    param,
                    data,
                    SMTO_BLOCK | SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT,
                    1000,
                    &mut result,
                )
            } != 0,
            "La fenêtre ne répond plus ou refuse le contrôle."
        );
        Ok(result)
    }
    fn read(&self, w: HWND) -> Result<String> {
        let mut text = [0u16; 256];
        let count = self.send(w, WM_GETTEXT, text.len(), text.as_mut_ptr() as isize)?;
        ensure!(
            count < text.len() - 1,
            "Résultat de la fenêtre trop long ou incomplet."
        );
        Ok(String::from_utf16(&text[..count])?)
    }
    fn write(&self, w: HWND, value: &str) -> Result<()> {
        let text = platform::wide(value);
        ensure!(
            self.send(w, WM_SETTEXT, 0, text.as_ptr() as isize)? != 0 && self.read(w)? == value,
            "La saisie n’est pas apparue dans le champ."
        );
        Ok(())
    }
    fn child(&self, id: i32, kind: &str) -> Result<HWND> {
        self.validate(self.root)?;
        let w = unsafe { GetDlgItem(self.root, id) };
        self.validate(w)?;
        ensure!(class(w) == kind, "Type inattendu pour le contrôle {id}.");
        Ok(w)
    }
    fn close(&self) -> Result<()> {
        self.validate(self.root)?;
        ensure!(
            unsafe { PostMessageW(self.root, WM_CLOSE, 0, 0) } != 0,
            "Fermeture de la fenêtre refusée."
        );
        let mut code = 0;
        ensure!(
            unsafe { WaitForSingleObject(self.process.as_raw_handle(), 2500) } == WAIT_OBJECT_0
                && unsafe { GetExitCodeProcess(self.process.as_raw_handle(), &mut code) } != 0
                && code == 0,
            "La fenêtre ne s’est pas fermée correctement."
        );
        Ok(())
    }
}

fn converted(text: &str, expected: Option<(f64, &str)>) -> bool {
    let Some((number, unit)) = expected else {
        return text.trim().eq_ignore_ascii_case("Valeur invalide");
    };
    text.trim()
        .strip_suffix(unit)
        .and_then(|v| v.trim().replace(',', ".").parse::<f64>().ok())
        .is_some_and(|actual| actual.is_finite() && (actual - number).abs() < 0.00001)
}

fn temperatures(window: &Window<'_>) -> Result<String> {
    ensure!(
        class(window.root) == "atelierconversion",
        "La fenêtre du convertisseur attendu n’a pas été conservée."
    );
    let input = window.child(1001, "edit")?;
    let sense = window.child(1002, "combobox")?;
    let button = window.child(1003, "button")?;
    let output = window.child(1004, "static")?;
    ensure!(
        window.read(button)? == "Convertir",
        "Le bouton de conversion n’est pas identifiable."
    );
    let mut observations = Vec::new();
    for (value, direction, expected) in [
        ("0", 0, Some((32.0, "°F"))),
        ("212", 1, Some((100.0, "°C"))),
        ("-40", 0, Some((-40.0, "°F"))),
        ("-40", 1, Some((-40.0, "°C"))),
        ("37,777", 0, Some((100.0, "°F"))),
        ("invalide", 0, None),
    ] {
        window.write(input, value)?;
        ensure!(
            window.send(sense, CB_SETCURSEL, direction, 0)? == direction
                && window.send(sense, CB_GETCURSEL, 0, 0)? == direction,
            "Le choix de l’unité a échoué."
        );
        let before = window.read(output)?;
        window.send(button, BM_CLICK, 0, 0)?;
        let found = window.read(output)?;
        ensure!(
            before != found && converted(&found, expected),
            "Saisie {value}, sens {direction} · le résultat lu dans la fenêtre est « {} ».",
            crate::storage::shorten(&found, 80)
        );
        observations.push(format!("{value} → {found}"));
    }
    Ok(observations.join(" · "))
}

#[derive(Debug)]
enum Scenario {
    Temperature,
    Form {
        input: String,
        button: String,
        expected: String,
    },
}
fn scenario(src: &Sources, task: &str) -> Result<Scenario> {
    if src
        .get("src/main.rs")
        .is_some_and(|s| s.contains("AtelierConversion"))
        || src.contains_key("src/calcul.rs") && task.to_lowercase().contains("fahrenheit")
    {
        return Ok(Scenario::Temperature);
    }
    // Pour une interface inconnue, seules des valeurs de test explicitement
    // demandées peuvent servir de référence indépendante du programme produit.
    let phrase = regex::Regex::new(
        r#"(?iu)(?:saisi\w*|entre\w*)\s*[«"]([^»"]{1,60})[»"].*?(?:cliqu\w*|bouton)\s*(?:sur\s*)?[«"]([^»"]{1,60})[»"].*?(?:affich\w*|attendu|résultat)\s*[:=]?\s*[«"]([^»"]{1,60})[»"]"#,
    )?;
    let c=phrase.captures(task).context("Indique la saisie, le bouton et le résultat attendu entre guillemets pour contrôler cette interface Win32.")?;
    for s in [&c[1], &c[2], &c[3]] {
        ensure!(
            !s.trim().is_empty()
                && s.chars()
                    .all(|ch| ch.is_alphanumeric() || " +,.-°%()’'".contains(ch)),
            "Texte d’essai non autorisé."
        );
    }
    Ok(Scenario::Form {
        input: c[1].trim().to_owned(),
        button: c[2].trim().to_owned(),
        expected: c[3].trim().to_owned(),
    })
}
fn form(window: &Window<'_>, input: &str, label: &str, expected: &str) -> Result<String> {
    let mut fields = Vec::new();
    let mut buttons = Vec::new();
    let mut outputs = Vec::new();
    for handle in visible(window.pid, Some(window.root)) {
        window.validate(handle)?;
        match class(handle).as_str() {
            "edit" if unsafe { GetWindowLongW(handle, GWL_STYLE) } & (0x20 | 0x800) == 0 => {
                fields.push(handle)
            }
            "button" if window.read(handle)?.eq_ignore_ascii_case(label) => buttons.push(handle),
            "static" => outputs.push(handle),
            _ => (),
        }
    }
    ensure!(
        fields.len() == 1 && buttons.len() == 1 && !outputs.is_empty(),
        "Champ, bouton ou résultat Win32 ambigu ou absent."
    );
    window.write(fields[0], input)?;
    let before = outputs
        .iter()
        .map(|&h| window.read(h))
        .collect::<Result<Vec<_>>>()?;
    window.send(buttons[0], BM_CLICK, 0, 0)?;
    for (h, old) in outputs.into_iter().zip(before) {
        let new = window.read(h)?;
        if old != new && new.trim() == expected {
            return Ok(format!(
                "Saisie « {input} », bouton « {label} », résultat lu « {new} »"
            ));
        }
    }
    bail!("Le résultat prévu n’est pas apparu après le clic.")
}

fn run(dir: PathBuf, exe: String, case: Scenario, stop: CancellationToken) -> Result<String> {
    let (command, path) = target(&dir, &exe)?;
    // Le fichier reste en lecture partagée sans droit de remplacement tant
    // que sa fenêtre est observée. Le moteur compare aussi les octets après essai.
    let _lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&path)?;
    let (sender, receiver) = mpsc::channel();
    let call = Invocation {
        command,
        directory: dir,
        python: None,
        timeout: Duration::from_secs(25),
        elevated_scope: false,
        input: None,
        stream: Arc::new(|_| {}),
        started: Some(Arc::new(move |pid| {
            let _ = sender.send(pid);
        })),
    };
    thread::scope(|scope| {
        let job = scope.spawn(|| terminal::run(call, &stop));
        let _guard = stop.clone().drop_guard();
        let observed = (|| {
            let shell = receiver
                .recv_timeout(Duration::from_secs(10))
                .context("Le shell de test n’a pas démarré.")?;
            let window = Window::find(shell, &path, &stop)?;
            let evidence = match case {
                Scenario::Temperature => temperatures(&window)?,
                Scenario::Form {
                    input,
                    button,
                    expected,
                } => form(&window, &input, &button, &expected)?,
            };
            window.send(window.root, WM_NULL, 0, 0)?;
            window.close()?;
            Ok::<_, anyhow::Error>(evidence)
        })();
        if observed.is_err() {
            stop.cancel()
        }
        let status = job
            .join()
            .map_err(|_| anyhow::anyhow!("Le terminal de l’essai a été interrompu."))?;
        let result = observed?;
        ensure!(status?.code == 0, "Échec à la fermeture de l’application.");
        Ok(format!(
            "Fenêtre Win32 contrôlée · {result} · fermeture vérifiée"
        ))
    })
}

pub(super) async fn verify<B: Brain>(
    a: &mut Agent<'_, B>,
    stage: &Stage,
    src: &Sources,
    exe: &str,
    round: usize,
) -> Result<String> {
    let case = scenario(src, &a.turn.input)?;
    a.activity(
        "Testeur",
        "testing",
        round,
        "Contrôle des champs et du résultat dans la fenêtre du binaire compilé",
    )?;
    let stop = a.cancel.child_token();
    let _guard = stop.clone().drop_guard();
    let directory = stage.dir.clone();
    let name = exe.to_owned();
    let result = tokio::task::spawn_blocking(move || run(directory, name, case, stop)).await??;
    a.check()?;
    Ok(result)
}

#[cfg(test)]
pub(crate) fn reopened_binary(data: &Path, file: &crate::storage::Artifact) -> Result<String> {
    use sha2::{Digest, Sha256};
    let exe = policy::bounded(&policy::known_file(data, file)?, 32 * 1024 * 1024)?;
    ensure!(
        file.kind == "exe" && format!("{:x}", Sha256::digest(&exe)) == file.sha,
        "Exécutable de reprise altéré."
    );
    // Nouvelle copie vide, sans les sorties Cargo ni les sources d’origine.
    let stage = Stage::create(data, &Sources::new())?;
    let dir = policy::checked_dir(&stage.dir, "target/debug")?;
    policy::write_new(&dir.join("reouverture.exe"), &exe)?;
    run(
        stage.dir.clone(),
        "target/debug/reouverture.exe".into(),
        Scenario::Temperature,
        CancellationToken::new(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chemins_de_processus_et_preuves_stricts() -> Result<()> {
        let d = tempfile::tempdir()?;
        fs::create_dir_all(d.path().join("target/debug"))?;
        let exe = d.path().join("target/debug/app.exe");
        fs::write(&exe, "essai")?;
        let (cmd, path) = target(d.path(), "target/debug/app.exe")?;
        assert_eq!(cmd, r"target\debug\app.exe");
        assert_eq!(path, exe.canonicalize()?);
        for bad in [
            "app.exe",
            "target/debug/../app.exe",
            "target/debug/app.exe & code.exe",
            "target/debug/app.exe -x",
            "D:/autre/app.exe",
        ] {
            assert!(target(d.path(), bad).is_err());
        }
        assert!(converted("32,00 °F", Some((32.0, "°F"))));
        for wrong in ["32 °C", "132 °F", "32 °F faux", "NaN °F", "32"] {
            assert!(!converted(wrong, Some((32.0, "°F"))));
        }
        assert!(converted("Valeur invalide", None));
        assert!(!converted("Conversion inverse indisponible", None));
        Ok(())
    }

    #[test]
    fn une_interface_generique_exige_un_resultat_independant() -> Result<()> {
        let s = Sources::new();
        let request = "Saisis « 16 », clique sur « Calculer », résultat « 256 »";
        assert!(matches!(scenario(&s, request)?, Scenario::Form { .. }));
        assert!(scenario(&s, "Clique sur « Calculer »").is_err());
        assert!(
            scenario(
                &s,
                "Saisis « C:\\secret », clique sur « Calculer », résultat « ok »"
            )
            .is_err()
        );
        Ok(())
    }

    fn convertisseur() -> Result<Sources> {
        let mut src = Sources::new();
        for name in ["Cargo.toml", "src/main.rs", "src/calcul.rs"] {
            src.insert(
                name.into(),
                fs::read_to_string(Path::new("tests/fixtures/convertisseur").join(name))?,
            );
        }
        Ok(src)
    }

    #[tokio::test]
    #[ignore = "Deux fenêtres Win32 homonymes dans des jobs isolés. Aucune saisie sur le bureau"]
    async fn fenetres_homonymes_et_cible_fermee() -> Result<()> {
        let tmp = tempfile::tempdir_in(std::env::current_dir()?.join("target"))?;
        let stage = Stage::create(tmp.path(), &convertisseur()?)?;
        let stop = CancellationToken::new();
        let build = super::super::command(
            &stage.dir,
            tmp.path(),
            "cargo build --offline -j 1",
            false,
            &stop,
            None,
            Arc::new(|_| {}),
        )
        .await?;
        ensure!(build.code == 0, "{}", build.text);
        let (command, path) = target(&stage.dir, "target/debug/convertisseur.exe")?;
        thread::scope(|scope| {
            let _guard = stop.clone().drop_guard();
            let mut jobs = Vec::new();
            let mut windows = Vec::new();
            // J'ouvre deux fois le même binaire. Les titres, chemins et identifiants
            // des widgets sont identiques, seuls les processus les distinguent.
            for _ in 0..2 {
                let (tx, rx) = mpsc::channel();
                let call = Invocation {
                    command: command.clone(),
                    directory: stage.dir.clone(),
                    python: None,
                    timeout: Duration::from_secs(30),
                    elevated_scope: false,
                    input: None,
                    stream: Arc::new(|_| {}),
                    started: Some(Arc::new(move |pid| {
                        let _ = tx.send(pid);
                    })),
                };
                let token = stop.child_token();
                jobs.push(scope.spawn(move || terminal::run(call, &token)));
                let shell = rx.recv_timeout(Duration::from_secs(10))?;
                windows.push(Window::find(shell, &path, &stop)?);
            }
            let first = &windows[0];
            let other = &windows[1];
            assert_ne!(first.pid, other.pid);
            assert_eq!(first.read(first.root)?, other.read(other.root)?);
            let field = first.child(1001, "edit")?;
            let witness = other.child(1001, "edit")?;
            other.write(witness, "123")?;
            first.write(field, "37")?;
            assert!(first.write(witness, "77").is_err());
            assert!(first.send(other.root, WM_NULL, 0, 0).is_err());
            assert_eq!(other.read(witness)?, "123");
            first.close()?;
            assert!(first.write(field, "0").is_err());
            assert!(first.write(witness, "0").is_err());
            assert_eq!(other.read(witness)?, "123");
            other.write(witness, "456")?;
            other.close()?;
            for job in jobs {
                let result = job
                    .join()
                    .map_err(|_| anyhow::anyhow!("Arrêt brutal du terminal"))??;
                ensure!(result.code == 0, "{}", result.text);
            }
            Ok(())
        })
    }

    #[tokio::test]
    #[ignore = "Fenêtre Win32 réelle sur une copie de la fixture, sans modèle"]
    async fn preuve_win32_isolee() -> Result<()> {
        let tmp = tempfile::tempdir_in(std::env::current_dir()?.join("target"))?;
        let src = convertisseur()?;
        let stage = Stage::create(tmp.path(), &src)?;
        let stop = CancellationToken::new();
        for fixed in [false, true] {
            if fixed {
                // La correction témoin ne vit que dans la copie temporaire. Le test
                // du modèle démarre toujours depuis la fixture en panne.
                let corrected = src["src/calcul.rs"].replace("+ 30.0", "+ 32.0").replace(
                    "return Err(\"Conversion inverse indisponible\");",
                    "(valeur - 32.0) * 5.0 / 9.0",
                );
                fs::write(stage.dir.join("src/calcul.rs"), corrected)?;
            }
            for command in ["cargo test --offline -j 1", "cargo build --offline -j 1"] {
                let result = super::super::command(
                    &stage.dir,
                    tmp.path(),
                    command,
                    false,
                    &stop,
                    None,
                    Arc::new(|_| {}),
                )
                .await?;
                let expected = fixed || command.contains("build");
                ensure!(
                    (result.code == 0) == expected,
                    "{command} · {}",
                    result.text
                );
                if command.contains("test") {
                    ensure!(
                        result
                            .text
                            .contains(if fixed { "5 passed" } else { "4 failed" }),
                        "{}",
                        result.text
                    );
                }
            }
            let result = run(
                stage.dir.clone(),
                "target/debug/convertisseur.exe".into(),
                scenario(&src, "")?,
                stop.child_token(),
            );
            if fixed {
                let evidence = result?;
                println!("{evidence}");
                assert!(
                    evidence.contains("212 → 100.00 °C") && evidence.contains("Valeur invalide")
                );
            } else {
                let issue = result.unwrap_err().to_string();
                ensure!(issue.contains("30.00 °F"), "{issue}");
            }
        }
        Ok(())
    }
}
