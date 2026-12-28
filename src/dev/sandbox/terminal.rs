//! Terminal de projet. Le programme et ses descendants entrent dans le même Job
//! avant la première instruction. Les entrées et sorties restent distinctes du canal de décision.
use super::*;
mod conpty;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{
    Arc,
    mpsc::{self, Receiver},
};
pub type Stream = Arc<dyn Fn(String) + Send + Sync>;
pub struct Invocation {
    pub command: String,
    pub directory: PathBuf,
    pub python: Option<PathBuf>,
    pub timeout: Duration,
    pub elevated_scope: bool,
    pub input: Option<Receiver<String>>,
    pub stream: Stream,
    pub started: Option<Arc<dyn Fn(u32) + Send + Sync>>,
}
pub struct Outcome {
    pub code: u32,
    pub text: String,
    pub elapsed: Duration,
}

fn newest(root: &Path, file: &str) -> Option<PathBuf> {
    let mut list = std::fs::read_dir(root)
        .ok()?
        .flatten()
        .map(|x| x.path())
        .filter(|p| p.join(file).is_file())
        .collect::<Vec<_>>();
    list.sort();
    list.pop()
}
pub(crate) fn rust_dir() -> Option<PathBuf> {
    let user = std::env::var_os("USERPROFILE")?;
    let rust = std::env::var_os("RUSTUP_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(user).join(".rustup"))
        .join("toolchains");
    let stable = rust.join("stable-x86_64-pc-windows-msvc");
    if stable.join("bin/cargo.exe").is_file() {
        Some(stable)
    } else {
        newest(&rust, "bin/cargo.exe")
    }
}
pub(crate) fn tool_paths() -> (Vec<PathBuf>, Vec<PathBuf>) {
    let mut paths = Vec::new();
    let mut libs = Vec::new();
    for var in ["ProgramFiles", "ProgramFiles(x86)"] {
        let Some(p) = std::env::var_os(var).map(PathBuf::from) else {
            continue;
        };
        if p.join("nodejs/node.exe").is_file() {
            paths.push(p.join("nodejs"));
        }
        let vs = p.join("Microsoft Visual Studio");
        for version in ["18", "2022", "2019"] {
            for edition in ["Community", "BuildTools", "Professional", "Enterprise"] {
                let base = vs.join(version).join(edition).join("VC/Tools/MSVC");
                if let Some(vc) = newest(&base, "bin/Hostx64/x64/link.exe") {
                    paths.push(vc.join("bin/Hostx64/x64"));
                    libs.push(vc.join("lib/x64"));
                }
            }
        }
        if let Some(sdk) = newest(&p.join("Windows Kits/10/Lib"), "um/x64/kernel32.lib") {
            libs.extend([sdk.join("um/x64"), sdk.join("ucrt/x64")]);
        }
    }
    (paths, libs)
}
pub(crate) fn tools_node() -> Option<PathBuf> {
    tool_paths()
        .0
        .into_iter()
        .map(|dir| dir.join("node.exe"))
        .find(|file| file.is_file())
}
fn config(call: &Invocation, win: &str, rust: Option<&Path>) -> Result<Vec<u16>> {
    let (tools, libs) = tool_paths();
    let mut paths = vec![
        Path::new(win).join("System32"),
        Path::new(win).join("System32/WindowsPowerShell/v1.0"),
    ];
    if let Some(p) = &call.python {
        paths.push(p.clone())
    }
    if let Some(p) = rust {
        paths.push(p.join("bin"));
    }
    paths.extend(tools);
    let mut vars = vec![
        format!("SystemRoot={win}"),
        format!("WINDIR={win}"),
        format!("ComSpec={win}\\System32\\cmd.exe"),
        "PATHEXT=.COM;.EXE;.BAT;.CMD".into(),
        "NoDefaultCurrentDirectoryInExePath=1".into(),
        format!("PYTHONPATH={}", call.directory.join("packages").display()),
        "PYTHONUTF8=1".into(),
        "PYTHONDONTWRITEBYTECODE=1".into(),
        "CARGO_BUILD_JOBS=1".into(),
        "CARGO_INCREMENTAL=0".into(),
        "CARGO_PROFILE_DEV_DEBUG=0".into(),
        "CARGO_PROFILE_TEST_DEBUG=0".into(),
        format!("LIB={}", std::env::join_paths(libs)?.to_string_lossy()),
    ];
    if !call.elevated_scope {
        let home = policy::checked_dir(&call.directory, ".issou-temp")?;
        if call
            .command
            .split(|c: char| !c.is_alphanumeric())
            .any(|s| s.eq_ignore_ascii_case("node"))
        {
            // Le binaire installé dans Program Files n'est pas forcément lisible par
            // AppContainer. Je ne touche pas à ses ACL. La copie disparaît avec l'essai.
            let node = tools_node().context("Node.js est absent.")?;
            let dir = policy::checked_dir(&home, &platform::id())?;
            let dest = dir.join("node.exe");
            ensure!(
                platform::free_space(&dir)? > node.metadata()?.len() + 350_000_000,
                "Espace insuffisant pour tester Node."
            );
            std::fs::copy(&node, &dest)?;
            paths.insert(0, dir);
            // Le projet d'essai ne contient que des fichiers ordinaires.
            // Node tente sinon un lstat de la racine du volume, inaccessible
            // au conteneur, avant même de lire le module principal.
            vars.push("NODE_OPTIONS=--preserve-symlinks --preserve-symlinks-main".into());
        }
        for key in [
            "USERPROFILE",
            "LOCALAPPDATA",
            "APPDATA",
            "TEMP",
            "TMP",
            "CARGO_HOME",
            "HOME",
            "NPM_CONFIG_CACHE",
        ] {
            vars.push(format!("{key}={}", home.display()));
        }
        vars.push("CARGO_NET_OFFLINE=true".into());
    } else {
        for key in [
            "USERPROFILE",
            "LOCALAPPDATA",
            "APPDATA",
            "TEMP",
            "TMP",
            "ProgramData",
            "ProgramFiles",
            "ProgramFiles(x86)",
        ] {
            if let Ok(val) = std::env::var(key) {
                vars.push(format!("{key}={val}"));
            }
        }
        if let Some(path) = std::env::var_os("PATH") {
            paths.extend(std::env::split_paths(&path).filter(|p| p.is_absolute()));
        }
    }
    vars.push(format!(
        "PATH={}",
        std::env::join_paths(paths)?.to_string_lossy()
    ));
    vars.sort_by_key(|s| s.to_uppercase());
    let mut env = Vec::new();
    for v in vars {
        env.extend(wide(v))
    }
    env.push(0);
    Ok(env)
}

// Je ferme la lecture avant la pseudo-console si la création échoue, avant
// même qu'un thread de sortie ait pu démarrer.
struct Channels {
    reader: File,
    sink: OwnedHandle,
    console: Option<conpty::Console>,
}

fn suspended(
    exe: &Path,
    cmd: &str,
    env: &[u16],
    directory: &Path,
    profile: Option<&Profile>,
    interactive: bool,
) -> Result<(Channels, PROCESS_INFORMATION)> {
    let (reader, writer) = pipe()?;
    let (input, sink) = pipe()?;
    let handles = [input.as_raw_handle(), writer.as_raw_handle()];
    unsafe {
        ok(SetHandleInformation(
            sink.as_raw_handle(),
            HANDLE_FLAG_INHERIT,
            0,
        ))?;
        if interactive {
            ok(SetHandleInformation(
                writer.as_raw_handle(),
                HANDLE_FLAG_INHERIT,
                0,
            ))?;
        } else {
            ok(SetHandleInformation(
                input.as_raw_handle(),
                HANDLE_FLAG_INHERIT,
                HANDLE_FLAG_INHERIT,
            ))?;
        }
    }
    let channels = Channels {
        reader,
        sink,
        console: if interactive {
            Some(conpty::Console::open(&input, &writer)?)
        } else {
            None
        },
    };
    let caps = SECURITY_CAPABILITIES {
        AppContainerSid: profile.map(|p| p.sid).unwrap_or(null_mut()),
        ..Default::default()
    };
    let mut attributes = Attributes::new(if profile.is_some() { 2 } else { 1 })?;
    if profile.is_some() {
        attributes.put(PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, &caps)?;
    }
    let mut si = STARTUPINFOEXW::default();
    si.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    let mut flags = CREATE_SUSPENDED | CREATE_UNICODE_ENVIRONMENT | EXTENDED_STARTUPINFO_PRESENT;
    if let Some(console) = &channels.console {
        console.attach(&mut attributes)?;
    } else {
        // La voie non interactive reste identique pour les diagnostics et
        // l'agent. Le processus n'hérite que des deux extrémités nécessaires.
        attributes.put(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &handles)?;
        si.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        si.StartupInfo.hStdOutput = handles[1];
        si.StartupInfo.hStdError = handles[1];
        si.StartupInfo.hStdInput = handles[0];
        flags |= CREATE_NO_WINDOW;
    }
    si.lpAttributeList = attributes.mem.as_mut_ptr().cast();
    let mut line = wide(format!("cmd.exe /d /s /c \"chcp 65001 >nul & {cmd}\""));
    let mut pi = PROCESS_INFORMATION::default();
    ok(unsafe {
        CreateProcessW(
            wide(exe).as_ptr(),
            line.as_mut_ptr(),
            null(),
            null(),
            if interactive { 0 } else { 1 },
            flags,
            env.as_ptr().cast(),
            wide(directory).as_ptr(),
            &si.StartupInfo,
            &mut pi,
        )
    })
    .context("Ouverture du terminal Windows")?;
    // Les extrémités confiées au client ne doivent pas rester ouvertes dans l'hôte.
    drop(input);
    drop(writer);
    Ok((channels, pi))
}

fn redirected_host() -> bool {
    use windows_sys::Win32::{
        Storage::FileSystem::{FILE_TYPE_DISK, FILE_TYPE_PIPE, GetFileType},
        System::Console::{GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE},
    };
    // Dans un hôte redirigé, cmd peut hériter directement des tubes du
    // parent au lieu de sa pseudo-console. Les tubes privés restent fiables.
    [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE]
        .iter()
        .any(|id| unsafe {
            let handle = GetStdHandle(*id);
            !handle.is_null()
                && handle != INVALID_HANDLE_VALUE
                && matches!(GetFileType(handle), FILE_TYPE_DISK | FILE_TYPE_PIPE)
        })
}

fn shell_directory(dir: &Path) -> Result<PathBuf> {
    // cmd traite un préfixe verbatim comme un chemin réseau et peut démarrer
    // dans Windows. Je vérifie que le chemin DOS désigne le même dossier.
    let path = dir.to_str().context("Nom de dossier illisible.")?;
    let local = path.strip_prefix(r"\\?\").unwrap_or(path);
    ensure!(
        local.as_bytes().get(1) == Some(&b':')
            && local.starts_with(|c: char| c.is_ascii_alphabetic())
            && local.encode_utf16().count() < 248,
        "Le terminal nécessite un chemin local court sur un lecteur Windows."
    );
    let plain = PathBuf::from(local);
    ensure!(
        plain.is_absolute() && plain.canonicalize()? == dir.canonicalize()?,
        "Le dossier du terminal a changé."
    );
    Ok(plain)
}

pub fn run(mut call: Invocation, cancel: &CancellationToken) -> Result<Outcome> {
    call.directory = shell_directory(&call.directory)?;
    let cmd = call.command.trim();
    ensure!(
        !cmd.is_empty() && cmd.len() <= 8000 && !cmd.contains(['\r', '\n', '\0']),
        "Commande vide, trop longue ou multiligne."
    );
    ensure!(!cancel.is_cancelled(), "Terminal annulé.");
    policy::regular(&call.directory)?;
    ensure!(
        call.directory.is_absolute() && call.directory.is_dir(),
        "Répertoire du terminal invalide."
    );
    ensure!(
        platform::free_space(&call.directory)? > 350_000_000,
        "Espace libre insuffisant pour ouvrir le terminal."
    );
    let win = std::env::var("SystemRoot")?;
    let rust = cmd
        .to_ascii_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .any(|s| matches!(s, "cargo" | "rustc" | "rustdoc" | "rustfmt"))
        .then(rust_dir)
        .flatten();
    let rust_bins = rust
        .as_ref()
        .map(|root| [root.join("bin"), root.join("lib")]);
    let env = config(&call, &win, rust.as_deref())?;
    let exe = Path::new(&win).join("System32/cmd.exe");
    let profile = (!call.elevated_scope).then(Profile::new).transpose()?;
    if let Some(p) = &profile {
        // Windows redirige TEMP vers le profil de l’application, même si les
        // variables d’environnement ont été fournies explicitement au processus.
        let name = String::from_utf16(&p.name[..p.name.len() - 1])?.to_ascii_lowercase();
        policy::checked_dir(
            &call.directory,
            &format!(".issou-temp/Packages/{name}/AC/Temp"),
        )?;
    }
    let mut grants = Vec::new();
    if let Some(p) = &profile {
        grants.push(Access::grant(&call.directory, p, "M")?);
        if let Some(py) = &call.python {
            grants.push(Access::grant(py, p, "RX")?);
        }
        if let Some(paths) = &rust_bins {
            for folder in paths {
                grants.push(Access::grant(folder, p, "RX")?);
            }
        }
    }
    let job = platform::job(Some(3 * 1024 * 1024 * 1024), Some(36))?;
    if profile.is_some() {
        limit_job(&job)?;
    }
    let create = |interactive| {
        suspended(
            &exe,
            cmd,
            &env,
            &call.directory,
            profile.as_ref(),
            interactive,
        )
    };
    let (channels, pi) = if call.input.is_some() && !redirected_host() {
        match create(true) {
            Ok(child) => child,
            Err(e) => {
                // Aucun processus n'a démarré. Je ne répète jamais une commande
                // après une erreur de rattachement, de jeton ou d'exécution.
                ensure!(!cancel.is_cancelled(), "Terminal annulé.");
                (call.stream)(format!(
                    "ConPTY indisponible ({e:#}). Saisie par lignes dans le même périmètre.\n"
                ));
                create(false)?
            }
        }
    } else {
        create(false)?
    };
    let process = unsafe { OwnedHandle::from_raw_handle(pi.hProcess) };
    let thread = unsafe { OwnedHandle::from_raw_handle(pi.hThread) };
    let launch = (|| -> Result<()> {
        platform::attach(&job, process.as_handle())?;
        if profile.is_some() {
            validate_container(process.as_raw_handle())?;
        }
        ensure!(
            !cancel.is_cancelled() && unsafe { ResumeThread(thread.as_raw_handle()) } == 1,
            "Ouverture annulée."
        );
        Ok(())
    })();
    if let Err(e) = launch {
        unsafe {
            TerminateProcess(pi.hProcess, 1);
            WaitForSingleObject(pi.hProcess, 2000);
        }
        return Err(e);
    }
    let start = Instant::now();
    if let Some(started) = call.started.take() {
        started(pi.dwProcessId);
    }
    let Channels {
        reader,
        sink,
        console,
    } = channels;
    let interactive = console.is_some();
    let mut sink = File::from(sink);
    let done = CancellationToken::new();
    let input_stop = done.clone();
    let write = std::thread::spawn(move || {
        if let Some(rx) = call.input {
            while !input_stop.is_cancelled() {
                match rx.recv_timeout(Duration::from_millis(100)) {
                    Ok(line) => {
                        // Dans ConPTY une pression d'Entrée correspond à CR.
                        // Les tubes classiques reçoivent toujours une ligne CRLF.
                        let ending = if interactive { "\r" } else { "\r\n" };
                        if write!(sink, "{line}{ending}").is_err() {
                            break;
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => {
                        // Une fermeture immédiate de l'entrée ConPTY pourrait
                        // interrompre le client avant qu'il lise la dernière ligne.
                        while interactive && !input_stop.is_cancelled() {
                            std::thread::sleep(Duration::from_millis(50));
                        }
                        break;
                    }
                    _ => {}
                }
            }
        }
    });
    let capture = std::thread::spawn(move || {
        struct Mirror<R>(R, Stream, usize, Vec<u8>);
        impl<R: Read> Read for Mirror<R> {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                let n = self.0.read(buf)?;
                if self.2 < 262144 && (n != 0 || !self.3.is_empty()) {
                    // La fin d'un caractère UTF-8 peut arriver à la lecture
                    // suivante, y compris après le décodage de la page OEM.
                    self.3.extend_from_slice(&buf[..n.min(262144 - self.2)]);
                    self.2 += n;
                    let end = match std::str::from_utf8(&self.3) {
                        Err(e) if e.error_len().is_none() && n != 0 => e.valid_up_to(),
                        _ => self.3.len(),
                    };
                    if end != 0 {
                        (self.1)(String::from_utf8_lossy(&self.3[..end]).into_owned());
                        self.3.drain(..end);
                    }
                    if self.2 >= 262144 {
                        (self.1)("\n[… limite d’affichage atteinte …]\n".into());
                    }
                }
                Ok(n)
            }
        }
        if interactive {
            drain(Mirror(
                conpty::Text::new(reader),
                call.stream,
                0,
                Vec::new(),
            ))
        } else {
            drain(Mirror(
                conpty::Decoder::new(reader),
                call.stream,
                0,
                Vec::new(),
            ))
        }
    });
    let reason = loop {
        match unsafe { WaitForSingleObject(pi.hProcess, 75) } {
            WAIT_OBJECT_0 => break None,
            WAIT_TIMEOUT => {}
            _ => break Some("Suivi du terminal interrompu."),
        }
        if cancel.is_cancelled() {
            break Some("Commande annulée.");
        }
        if start.elapsed() >= call.timeout {
            break Some("Délai du terminal dépassé.");
        }
        if platform::free_space(&call.directory).unwrap_or(0) < 300_000_000 {
            break Some("Réserve de disque atteinte.");
        }
    };
    done.cancel();
    // Fermer aussi les enfants qui garderaient le tube ouvert après la fin du shell.
    unsafe {
        TerminateJobObject(job.as_raw_handle(), 1);
        WaitForSingleObject(pi.hProcess, 3000);
    }
    // ClosePseudoConsole peut émettre une dernière trame. La lecture
    // parallèle reste donc active pendant toute la fermeture.
    drop(console);
    let _ = write.join();
    let text = capture
        .join()
        .map_err(|_| anyhow::anyhow!("Lecture du terminal interrompue."))?;
    if let Some(reason) = reason {
        bail!("{reason}\n{text}");
    }
    let mut code = 0;
    ok(unsafe { GetExitCodeProcess(pi.hProcess, &mut code) })?;
    Ok(Outcome {
        code,
        text,
        elapsed: start.elapsed(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn invocation(dir: &Path, cmd: &str) -> Invocation {
        Invocation {
            command: cmd.into(),
            directory: dir.to_owned(),
            python: None,
            timeout: Duration::from_secs(90),
            elevated_scope: false,
            input: None,
            stream: Arc::new(|_| {}),
            started: None,
        }
    }
    #[test]
    fn commandes_invalides() {
        let dir = tempfile::tempdir().unwrap();
        for cmd in ["", "echo ok\nfoo", "a\0b"] {
            assert!(run(invocation(dir.path(), cmd), &CancellationToken::new()).is_err());
        }
    }
    #[test]
    fn dossier_terminal_local_et_verbatim() -> Result<()> {
        let parent = std::env::current_dir()?;
        let tmp = tempfile::tempdir_in(&parent)?;
        assert_eq!(shell_directory(&tmp.path().canonicalize()?)?, tmp.path());
        assert!(shell_directory(Path::new("relatif")).is_err());
        assert!(shell_directory(Path::new(r"\\serveur\chemin")).is_err());
        Ok(())
    }

    #[test]
    #[ignore = "Vraie console ConPTY dans AppContainer, saisie après invite et annulation pendant la lecture"]
    fn terminal_manuel_interactif_et_annulation() -> Result<()> {
        let d = tempfile::tempdir_in(std::env::current_dir()?.join("target"))?;
        let root = d.path().join("Terminal isolé");
        std::fs::create_dir(&root)?;
        let py = crate::dev::prepare(d.path(), &CancellationToken::new())?;
        std::fs::write(
            root.join("dialogue.py"),
            r#"import sys
print("MODE_%d_%d" % (sys.stdin.isatty(), sys.stdout.isatty()), flush=True)
print("RESULTAT_%d" % (2 * int(input("VALEUR> "))), flush=True)
"#,
        )?;
        for cancel_on_prompt in [false, true] {
            let token = CancellationToken::new();
            let stop = token.clone();
            let (tx, rx) = mpsc::channel();
            let mut call = invocation(&root, "python -I -S -B dialogue.py");
            call.input = Some(rx);
            call.python = Some(py.clone());
            call.timeout = Duration::from_secs(16);
            let log = Arc::new(std::sync::Mutex::new(String::new()));
            let capture = log.clone();
            call.stream = Arc::new(move |text| {
                let mut out = capture.lock().unwrap();
                let answered = out.contains("VALEUR>");
                out.push_str(&text);
                if !answered && out.contains("VALEUR>") {
                    if cancel_on_prompt {
                        stop.cancel()
                    } else {
                        let _ = tx.send("21".to_owned());
                    }
                }
            });
            let result = run(call, &token);
            let out = log.lock().unwrap();
            println!("{out}");
            ensure!(
                out.contains("MODE_1_1") && out.contains("VALEUR>"),
                "La console interactive n'a pas été confirmée. {out}"
            );
            if cancel_on_prompt {
                ensure!(
                    matches!(result,Err(ref e) if e.to_string().contains("annulée")),
                    "L'annulation de la commande en attente n'a pas été confirmée."
                );
                ensure!(!out.contains("RESULTAT_"), "Réponse après annulation.");
            } else {
                let proof = result?;
                ensure!(
                    proof.code == 0
                        && proof.text.contains("RESULTAT_42")
                        && out.contains("RESULTAT_42"),
                    "Réponse interactive absente. {out}"
                );
            }
        }
        Ok(())
    }

    #[test]
    #[ignore = "Processus enfant réel dans le terminal Windows et sortie volumineuse"]
    fn terminal_enfant_confine_et_annule() -> Result<()> {
        let d = tempfile::tempdir_in(std::env::current_dir()?.join("target"))?;
        let root = d.path().join("Terminal isolé");
        std::fs::create_dir(&root)?;
        let other = d.path().join("interdit.txt");
        std::fs::write(&other, "intact")?;
        let token = CancellationToken::new();
        let py = crate::dev::prepare(d.path(), &token)?;
        // L'enfant essaie d'écrire chez le voisin. Son fichier témoin local
        // ne doit plus évoluer une fois le groupe de processus interrompu.
        std::fs::write(
            root.join("enfant.py"),
            r#"from pathlib import Path
import time, sys
try:
    Path('../interdit.txt').write_text('écrasé')
except PermissionError:
    print('REFUS',flush=True)
print('électricité ↔ été '*18000, flush=True)
with open('activite.txt','w') as f:
    for i in range(250):
        f.write('x')
        f.flush()
        time.sleep(0.04)
"#,
        )?;
        let mut call = invocation(&root, "python -I -S -B -X utf8 enfant.py");
        call.python = Some(py);
        call.timeout = Duration::from_secs(12);
        let log = Arc::new(std::sync::Mutex::new(String::new()));
        let capture = log.clone();
        call.stream = Arc::new(move |text| capture.lock().unwrap().push_str(&text));
        let stop = token.clone();
        let witness = root.join("activite.txt");
        let file = witness.clone();
        let job = std::thread::spawn(move || {
            for _ in 0..200 {
                if file.metadata().is_ok_and(|s| s.len() >= 2) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            stop.cancel();
        });
        let error = run(call, &token).err().context("Annulation absente")?;
        job.join().unwrap();
        assert!(error.to_string().contains("annulée"));
        let out = log.lock().unwrap().clone();
        assert!(out.contains("REFUS") && out.contains("limite d’affichage"));
        assert!(out.contains("électricité ↔ été") && !out.contains('�'));
        let n = witness.metadata()?.len();
        assert!((2..250).contains(&n));
        std::thread::sleep(Duration::from_millis(250));
        assert_eq!(n, witness.metadata()?.len());
        assert_eq!(&out, &*log.lock().unwrap());
        assert_eq!(std::fs::read_to_string(other)?, "intact");
        Ok(())
    }

    #[test]
    #[ignore = "Vrais programmes locaux et jeton AppContainer"]
    fn terminal_windows() -> Result<()> {
        let d = tempfile::tempdir_in(std::env::current_dir()?.join("target"))?;
        let root = d.path().join("Essai Rust");
        std::fs::create_dir(&root)?;
        let token = CancellationToken::new();
        let other = d.path().join("interdit.txt");
        std::fs::write(&other, "intact")?;
        let o = run(
            invocation(
                &root,
                "echo essai > local.txt & echo non > ..\\interdit.txt",
            ),
            &token,
        )?;
        println!("témoin {} {}", o.code, o.text);
        assert!(root.join("local.txt").is_file());
        assert_eq!(std::fs::read_to_string(other)?, "intact");
        let (tx, rx) = mpsc::channel();
        tx.send("Essai".into())?;
        drop(tx);
        let mut i = invocation(&root, "set /p X= & call echo %%X%%");
        i.input = Some(rx);
        let o = run(i, &token)?;
        ensure!(o.text.contains("Essai"), "Entrée : {}", o.text);
        std::fs::write(
            root.join("Cargo.toml"),
            "[package]\nname=\"essai\"\nversion=\"0.1.0\"\nedition=\"2021\"\n",
        )?;
        std::fs::create_dir(root.join("src"))?;
        std::fs::write(
            root.join("src/main.rs"),
            "fn main(){println!(\"essai-reussi\");} #[test] fn preuve(){assert_eq!(3+4,7);}",
        )?;
        for cmd in [
            "cargo test --offline",
            "cargo run --offline",
            "node -e \"console.log(6*7)\"",
        ] {
            let o = run(invocation(&root, cmd), &token)?;
            println!("{cmd} {} {}", o.code, o.text);
            ensure!(
                o.code == 0
                    && o.text.contains(if cmd.contains("test") {
                        "1 passed"
                    } else if cmd.starts_with("node") {
                        "42"
                    } else {
                        "essai-reussi"
                    }),
                "Échec {cmd}"
            );
        }
        let mut py = invocation(
            &root,
            "python -c \"import sqlite3,tkinter;print(sqlite3.sqlite_version)\"",
        );
        py.python = Some(crate::dev::prepare(d.path(), &token)?);
        let o = run(py, &token)?;
        ensure!(o.code == 0 && o.text.contains("3."), "Python : {}", o.text);
        let mut i = invocation(&root, "node -e \"setInterval(()=>{},1000)\"");
        i.timeout = Duration::from_millis(450);
        assert!(run(i, &token).is_err());
        Ok(())
    }
}
