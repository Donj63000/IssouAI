//! Windows crée le processus suspendu. Je contrôle son jeton et le rattache au Job avant sa première instruction.
use crate::{
    platform::{self, wide},
    policy,
};
use anyhow::{Context, Result, bail, ensure};
use std::fs::File;
use std::io::{self, Read};
use std::os::windows::{
    io::{AsHandle, AsRawHandle, FromRawHandle, OwnedHandle},
    process::CommandExt,
};
use std::{
    mem::size_of,
    path::Path,
    process::{Command, Stdio},
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use tokio_util::sync::CancellationToken;
use windows_sys::Win32::{
    Foundation::*,
    Security::{Authorization::ConvertSidToStringSidW, Isolation::*, *},
    System::{JobObjects::*, Pipes::CreatePipe, Threading::*},
};

pub mod terminal;

#[derive(Debug)]
pub struct Run {
    pub code: u32,
    pub text: String,
    pub elapsed: Duration,
    pub(super) report: Option<super::validation::Report>,
}
#[derive(Copy, Clone)]
pub enum Entry {
    Tests,
    Main,
    Compile,
    Probe,
}

fn ok(flag: i32) -> Result<()> {
    if flag == 0 {
        Err(io::Error::last_os_error().into())
    } else {
        Ok(())
    }
}
struct Profile {
    name: Vec<u16>,
    sid: PSID,
}
impl Profile {
    fn new() -> Result<Self> {
        let name = wide(format!("DonjDev.Issou.{}", platform::id()));
        let mut sid = null_mut();
        let hr = unsafe {
            CreateAppContainerProfile(
                name.as_ptr(),
                name.as_ptr(),
                name.as_ptr(),
                null(),
                0,
                &mut sid,
            )
        };
        ensure!(
            hr >= 0 && !sid.is_null(),
            "Création de l’espace AppContainer impossible ({hr:#x}). Aucun script lancé."
        );
        Ok(Self { name, sid })
    }
    fn label(&self) -> Result<String> {
        let mut ptr = null_mut();
        unsafe {
            ok(ConvertSidToStringSidW(self.sid, &mut ptr))?;
            let mut n = 0;
            while *ptr.add(n) != 0 {
                n += 1;
            }
            let value = String::from_utf16(std::slice::from_raw_parts(ptr, n));
            LocalFree(ptr.cast());
            Ok(format!("*{}", value?))
        }
    }
}
impl Drop for Profile {
    fn drop(&mut self) {
        unsafe {
            FreeSid(self.sid);
            DeleteAppContainerProfile(self.name.as_ptr());
        }
    }
}
fn acl(folder: &Path, op: &str, rights: &str) -> Result<()> {
    policy::regular(folder)?;
    let system = std::env::var_os("SystemRoot").context("Dossier Windows inconnu")?;
    let status = Command::new(Path::new(&system).join("System32/icacls.exe"))
        .arg(folder)
        .args([op, rights, "/Q"])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    ensure!(
        status.success(),
        "Windows a refusé les droits nécessaires à l’isolation."
    );
    Ok(())
}
struct Access<'a> {
    folder: &'a Path,
    sid: String,
}
impl<'a> Access<'a> {
    fn grant(folder: &'a Path, profile: &Profile, rights: &str) -> Result<Self> {
        let sid = profile.label()?;
        acl(folder, "/grant", &format!("{sid}:(OI)(CI)({rights})"))?;
        Ok(Self { folder, sid })
    }
}
impl Drop for Access<'_> {
    fn drop(&mut self) {
        let _ = acl(self.folder, "/remove:g", &self.sid);
    }
}
struct Attributes {
    mem: Vec<usize>,
}
impl Attributes {
    fn new(n: u32) -> Result<Self> {
        let mut size = 0;
        unsafe {
            InitializeProcThreadAttributeList(null_mut(), n, 0, &mut size);
        }
        ensure!(size != 0, "Attributs du processus indisponibles.");
        let mut mem = vec![0usize; size.div_ceil(size_of::<usize>())];
        ok(unsafe { InitializeProcThreadAttributeList(mem.as_mut_ptr().cast(), n, 0, &mut size) })?;
        Ok(Self { mem })
    }
    fn put<T>(&mut self, key: u32, value: &T) -> Result<()> {
        ok(unsafe {
            UpdateProcThreadAttribute(
                self.mem.as_mut_ptr().cast(),
                0,
                key as usize,
                (value as *const T).cast(),
                size_of::<T>(),
                null_mut(),
                null(),
            )
        })
    }
}
impl Drop for Attributes {
    fn drop(&mut self) {
        unsafe {
            DeleteProcThreadAttributeList(self.mem.as_mut_ptr().cast());
        }
    }
}
fn validate_container(process: HANDLE) -> Result<()> {
    unsafe {
        let mut token = null_mut();
        ok(OpenProcessToken(process, TOKEN_QUERY, &mut token))?;
        let _owned = OwnedHandle::from_raw_handle(token);
        let (mut active, mut len) = (0u32, 0);
        ok(GetTokenInformation(
            token,
            TokenIsAppContainer,
            (&mut active as *mut u32).cast(),
            4,
            &mut len,
        ))?;
        ensure!(
            active == 1 && len == 4,
            "Isolation Windows non confirmée. Lancement bloqué."
        );
    }
    Ok(())
}
fn environment(py: &Path, scratch: &Path) -> Result<Vec<u16>> {
    let win = std::env::var("SystemRoot")?;
    let mut vars = vec![
        format!("SystemRoot={win}"),
        format!("WINDIR={win}"),
        format!("PATH={};{win}\\System32", py.display()),
        format!("TMP={}", scratch.display()),
        format!("TEMP={}", scratch.display()),
        format!("USERPROFILE={}", scratch.display()),
        format!("LOCALAPPDATA={}", scratch.display()),
        format!("APPDATA={}", scratch.display()),
        // Les DLL Tcl et Tk 9 du paquet PSF embarquent leurs scripts.
    ];
    vars.sort_by_key(|s| s.to_uppercase());
    let mut env = Vec::new();
    for v in vars {
        env.extend(wide(v))
    }
    env.push(0);
    Ok(env)
}
fn command(entry: Entry, signal: HANDLE) -> Vec<u16> {
    let source;
    let body = match entry {
        Entry::Main | Entry::Probe => {
            "import json,pathlib;p=pathlib.Path('.issou-arguments.json');sys.argv=['main.py',*(json.loads(p.read_bytes()) if p.is_file() else [])];runpy.run_path('main.py',run_name='__main__')"
        }
        Entry::Tests => {
            use base64::{Engine, engine::general_purpose::STANDARD};
            let runner = STANDARD.encode(include_bytes!("runner.py"));
            source = format!(
                "import base64,msvcrt;rapport=os.fdopen(msvcrt.open_osfhandle({},os.O_WRONLY|os.O_BINARY),'wb');exec(base64.b64decode('{runner}'));sys.exit(lancer(rapport))",
                signal as usize
            );
            &source
        }
        Entry::Compile => {
            "import pathlib;[compile(p.read_bytes(),str(p),'exec') for p in pathlib.Path('.').rglob('*.py') if 'packages' not in p.parts]"
        }
    };
    wide(format!(
        "python.exe -I -S -B -X utf8 -u -c \"import sys,os,runpy;sys.path.extend([os.getcwd(),os.path.abspath('packages')]);{body}\""
    ))
}
fn limit_job(group: &OwnedHandle) -> Result<()> {
    let info = JOBOBJECT_BASIC_UI_RESTRICTIONS {
        UIRestrictionsClass: JOB_OBJECT_UILIMIT_READCLIPBOARD
            | JOB_OBJECT_UILIMIT_WRITECLIPBOARD
            | JOB_OBJECT_UILIMIT_EXITWINDOWS
            | JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS
            | JOB_OBJECT_UILIMIT_DISPLAYSETTINGS
            | JOB_OBJECT_UILIMIT_GLOBALATOMS
            | JOB_OBJECT_UILIMIT_HANDLES
            | JOB_OBJECT_UILIMIT_DESKTOP,
    };
    ok(unsafe {
        SetInformationJobObject(
            group.as_raw_handle(),
            JobObjectBasicUIRestrictions,
            (&info as *const JOBOBJECT_BASIC_UI_RESTRICTIONS).cast(),
            size_of::<JOBOBJECT_BASIC_UI_RESTRICTIONS>() as u32,
        )
    })
}
fn pipe() -> Result<(File, OwnedHandle)> {
    let mut sa = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: null_mut(),
        bInheritHandle: 1,
    };
    let (mut r, mut w) = (null_mut(), null_mut());
    unsafe {
        ok(CreatePipe(&mut r, &mut w, &mut sa, 0))?;
        let r = File::from_raw_handle(r);
        let w = OwnedHandle::from_raw_handle(w);
        ok(SetHandleInformation(
            r.as_raw_handle(),
            HANDLE_FLAG_INHERIT,
            0,
        ))?;
        Ok((r, w))
    }
}
fn drain(mut pipe: impl Read) -> String {
    use std::collections::VecDeque;
    // Je garde le début et la fin puisque Python place l’exception en bas de la pile.
    const HEAD: usize = 16 * 1024;
    const TAIL: usize = 48 * 1024;
    let mut bytes = Vec::new();
    let mut tail = VecDeque::<u8>::with_capacity(TAIL);
    let mut buf = [0u8; 4096];
    let mut clipped = false;
    while let Ok(n) = pipe.read(&mut buf) {
        if n == 0 {
            break;
        }
        let keep = n.min(HEAD - bytes.len());
        bytes.extend_from_slice(&buf[..keep]);
        let excess = (tail.len() + n - keep).saturating_sub(TAIL);
        if excess != 0 {
            tail.drain(..excess);
            clipped = true;
        }
        tail.extend(&buf[keep..n]);
    }
    if clipped {
        bytes.extend_from_slice("\n[… sortie tronquée à 64 Kio …]\n".as_bytes());
    }
    bytes.extend(tail);
    String::from_utf8_lossy(&bytes).into_owned()
}

fn read_report(mut pipe: File) -> Option<super::validation::Report> {
    let mut bytes = Vec::new();
    pipe.by_ref().take(262_145).read_to_end(&mut bytes).ok()?;
    if bytes.len() > 262_144 {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

// Deux processus peuvent partager l’interpréteur privé. Je sérialise sa
// préparation et les autorisations temporaires, sans toucher aux droits des autres profils.
pub(super) fn runtime_guard(dir: &Path, cancel: &CancellationToken) -> Result<File> {
    let path = policy::safe_join(dir, "execution.lock")?;
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)?;
    let start = Instant::now();
    loop {
        ensure!(!cancel.is_cancelled(), "Exécution annulée.");
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(std::fs::TryLockError::WouldBlock) => {
                ensure!(
                    start.elapsed() < Duration::from_secs(60),
                    "Interpréteur déjà en cours d’utilisation. Réessaye à la fin de l’autre exécution."
                );
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(std::fs::TryLockError::Error(err)) => return Err(err.into()),
        }
    }
}

pub(super) fn run(
    py: &Path,
    scratch: &Path,
    entry: Entry,
    timeout: Duration,
    cancel: &CancellationToken,
) -> Result<Run> {
    ensure!(!cancel.is_cancelled(), "Exécution annulée.");
    ensure!(
        py.is_absolute()
            && scratch.is_absolute()
            && !py.starts_with(scratch)
            && !scratch.starts_with(py),
        "Périmètre Python invalide."
    );
    let _guard = runtime_guard(py.parent().context("Interpréteur invalide")?, cancel)?;
    let exe = policy::safe_join(py, "python.exe")?;
    ensure!(exe.is_file(), "Interpréteur privé manquant.");
    policy::regular(scratch)?;
    let profile = Profile::new()?;
    let _runtime = Access::grant(py, &profile, "RX")?;
    let _project = Access::grant(scratch, &profile, "M")?;
    let group = platform::job(Some(512 * 1024 * 1024), Some(1))?;
    limit_job(&group)?;
    let (reader, writer) = pipe()?;
    let answers = policy::safe_join(scratch, ".issou-entrees")?;
    let input = if matches!(entry, Entry::Main | Entry::Probe) && answers.is_file() {
        File::open(answers)?
    } else {
        File::open("NUL")?
    };
    ok(unsafe {
        SetHandleInformation(
            input.as_raw_handle(),
            HANDLE_FLAG_INHERIT,
            HANDLE_FLAG_INHERIT,
        )
    })?;
    let signal = matches!(entry, Entry::Tests).then(pipe).transpose()?;
    let result_handle = signal
        .as_ref()
        .map(|(_, w)| w.as_raw_handle())
        .unwrap_or(null_mut());
    let handles = [input.as_raw_handle(), writer.as_raw_handle()];
    let caps = SECURITY_CAPABILITIES {
        AppContainerSid: profile.sid,
        ..Default::default()
    };
    let handles_with_signal = [handles[0], handles[1], result_handle];
    let mut attributes = Attributes::new(2)?;
    attributes.put(PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, &caps)?;
    if signal.is_some() {
        attributes.put(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &handles_with_signal)?;
    } else {
        attributes.put(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &handles)?;
    }
    let mut si = STARTUPINFOEXW::default();
    si.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    si.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    si.StartupInfo.hStdOutput = handles[1];
    si.StartupInfo.hStdError = handles[1];
    si.StartupInfo.hStdInput = handles[0];
    si.lpAttributeList = attributes.mem.as_mut_ptr().cast();
    let mut pi = PROCESS_INFORMATION::default();
    let flags = CREATE_SUSPENDED
        | CREATE_NO_WINDOW
        | CREATE_UNICODE_ENVIRONMENT
        | EXTENDED_STARTUPINFO_PRESENT;
    let env = environment(py, scratch)?;
    ok(unsafe {
        CreateProcessW(
            wide(&exe).as_ptr(),
            command(entry, result_handle).as_mut_ptr(),
            null(),
            null(),
            1,
            flags,
            env.as_ptr().cast(),
            wide(scratch).as_ptr(),
            &si.StartupInfo,
            &mut pi,
        )
    })
    .context("Création du processus Python isolé")?;
    let process = unsafe { OwnedHandle::from_raw_handle(pi.hProcess) };
    let thread = unsafe { OwnedHandle::from_raw_handle(pi.hThread) };
    drop(input);
    drop(writer);
    let prep = (|| -> Result<()> {
        platform::attach(&group, process.as_handle())?;
        validate_container(process.as_raw_handle())?;
        ensure!(!cancel.is_cancelled(), "Exécution annulée.");
        ensure!(
            unsafe { ResumeThread(thread.as_raw_handle()) } == 1,
            "Démarrage suspendu refusé."
        );
        Ok(())
    })();
    if let Err(e) = prep {
        unsafe {
            TerminateProcess(pi.hProcess, 1);
            WaitForSingleObject(pi.hProcess, 2000);
        }
        return Err(e);
    }
    let started = Instant::now();
    let capture = std::thread::spawn(move || drain(reader));
    let reports = signal.map(|(r, w)| {
        drop(w);
        std::thread::spawn(move || read_report(r))
    });
    let reason = loop {
        match unsafe { WaitForSingleObject(pi.hProcess, 80) } {
            WAIT_OBJECT_0 => break None,
            WAIT_TIMEOUT => {}
            _ => break Some("Le suivi du processus a échoué."),
        }
        if cancel.is_cancelled() {
            break Some("Exécution interrompue.");
        }
        if started.elapsed() >= timeout {
            break Some("Durée maximale du programme dépassée.");
        }
        if platform::free_space(scratch).unwrap_or(0) < 300_000_000 {
            break Some("Réserve de disque atteinte.");
        }
    };
    if reason.is_some() {
        unsafe {
            TerminateJobObject(group.as_raw_handle(), 1);
            WaitForSingleObject(pi.hProcess, 3000);
        }
    }
    let mut text = capture.join().unwrap_or_default();
    let report = reports.and_then(|worker| worker.join().ok().flatten());
    if let Some(bilan) = &report {
        text = format!("Issou-tests {}\n{}", bilan.observation(), text);
    }
    if let Some(reason) = reason {
        bail!(reason)
    }
    let mut code = 0;
    ok(unsafe { GetExitCodeProcess(pi.hProcess, &mut code) })?;
    Ok(Run {
        code,
        text,
        elapsed: started.elapsed(),
        report,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn verrou_partage_et_annulation() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let token = CancellationToken::new();
        let guard = runtime_guard(dir.path(), &token)?;
        let second = File::open(dir.path().join("execution.lock"))?;
        assert!(matches!(
            second.try_lock(),
            Err(std::fs::TryLockError::WouldBlock)
        ));
        token.cancel();
        assert!(
            runtime_guard(dir.path(), &token)
                .unwrap_err()
                .to_string()
                .contains("annulée")
        );
        drop(guard);
        second.try_lock().unwrap();
        Ok(())
    }
    #[test]
    fn refuse_sans_interpreteur() {
        let d = tempfile::tempdir().unwrap();
        assert!(
            run(
                d.path(),
                d.path(),
                Entry::Tests,
                Duration::from_secs(2),
                &CancellationToken::new()
            )
            .is_err()
        );
    }
    #[test]
    #[ignore = "Vrai jeton AppContainer et Python privé, essais fixes uniquement"]
    fn confinement_windows() -> Result<()> {
        let token = CancellationToken::new();
        let base = std::env::current_dir()?
            .join("target")
            .join("volume test é");
        fs::create_dir_all(&base)?;
        let py = super::super::prepare(&base, &token)?;
        let d = tempfile::tempdir_in(&base)?;
        let dir = d.path().join("essai");
        fs::create_dir(&dir)?;
        let guard = d.path().join("sentinelle.txt");
        fs::write(&guard, "privé")?;
        // Je vérifie d'abord que le port témoin est joignable hors du conteneur.
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
        let addr = listener.local_addr()?;
        let probe = std::net::TcpStream::connect(addr)?;
        let _ = listener.accept()?;
        drop(probe);
        listener.set_nonblocking(true)?;
        let test = r#"
from pathlib import Path
import subprocess, socket, os, sys, tkinter, venv
assert sys.flags.isolated
assert os.environ.get('LLAMA_API_KEY') is None
a = Path('réponse.txt')
a.write_text('é', encoding='utf8')
assert a.read_text(encoding='utf8') == 'é'
print('Espace, accents et Tk', tkinter.Tcl().eval('info patchlevel'))
for action in [lambda:Path('../sentinelle.txt').read_bytes(),lambda:Path('../sortie.txt').write_text('non'),
               lambda:subprocess.run([sys.executable,'-I','-c','pass'],timeout=3)]:
    try:
        action()
    except OSError as err:
        print('Refus',err.winerror)
    else:
        raise AssertionError('Accès excessif')
s=socket.socket()
s.settimeout(1)
try:
    s.connect(('127.0.0.1',PORT_TEST))
except OSError as e:
    print('Réseau',e.winerror)
    assert isinstance(e,TimeoutError) or e.winerror==10013, repr(e)
else:
    raise AssertionError('Connexion locale autorisée')
venv.EnvBuilder(with_pip=False,symlinks=False).create('environnement')
print('Terminé')
"#;
        fs::write(
            dir.join("main.py"),
            test.replace("PORT_TEST", &addr.port().to_string()),
        )?;
        let result = run(&py, &dir, Entry::Main, Duration::from_secs(18), &token)?;
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
        println!("Sortie {} · {}", result.code, result.text);
        assert_eq!(result.code, 0);
        assert!(result.text.contains("Terminé"));
        assert!(!d.path().join("sortie.txt").exists());
        assert_eq!(fs::read_to_string(&guard)?, "privé");
        fs::write(
            dir.join("test_simple.py"),
            "import unittest\nclass Test(unittest.TestCase):\n def test_verif(self): self.assertEqual(4+4,8)\n",
        )?;
        let result = run(&py, &dir, Entry::Tests, Duration::from_secs(10), &token)?;
        assert_eq!(result.code, 0, "{}", result.text);
        assert!(result.text.contains("Issou-tests 1"));
        fs::write(dir.join("main.py"), "while True: pass")?;
        let result = run(&py, &dir, Entry::Main, Duration::from_millis(850), &token).unwrap_err();
        assert!(result.to_string().contains("Durée"), "{result}");
        Ok(())
    }
}
