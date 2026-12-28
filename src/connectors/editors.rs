//! Découverte locale et démarrage sur demande. Aucun chemin d’exécutable ne provient du modèle.
use super::{
    actions::{self, Action},
    channel::check_glb,
};
use crate::{desktop, model, platform, policy};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    fs,
    os::windows::{io::AsHandle, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Mutex,
    time::{Duration, Instant},
};
use tokio_util::sync::CancellationToken;
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

const FILES: [(&str, &[u8]); 3] = [
    (
        "commun/canal.py",
        include_bytes!("../../integrations/commun/canal.py"),
    ),
    (
        "blender/issou_blender.py",
        include_bytes!("../../integrations/blender/issou_blender.py"),
    ),
    (
        "unreal/issou_unreal.py",
        include_bytes!("../../integrations/unreal/issou_unreal.py"),
    ),
];

#[derive(Copy, Clone, PartialEq, Eq)]
pub enum Editor {
    Blender,
    Unreal,
}
impl Editor {
    pub fn from(s: &str) -> Result<Self> {
        match s {
            "Blender" => Ok(Self::Blender),
            "Unreal" => Ok(Self::Unreal),
            _ => bail!("Éditeur inconnu."),
        }
    }
    fn file(self) -> &'static str {
        match self {
            Self::Blender => "blender.exe",
            Self::Unreal => "UnrealEditor.exe",
        }
    }
    fn plugin(self) -> usize {
        if self == Self::Blender { 1 } else { 2 }
    }
    fn discover(self) -> Option<PathBuf> {
        let base = PathBuf::from(
            std::env::var_os("ProgramW6432").or_else(|| std::env::var_os("ProgramFiles"))?,
        );
        let (vendor, prefix, exe) = if self == Self::Blender {
            ("Blender Foundation", "Blender ", "blender.exe")
        } else {
            (
                "Epic Games",
                "UE_5.",
                "Engine/Binaries/Win64/UnrealEditor.exe",
            )
        };
        let mut items = fs::read_dir(base.join(vendor))
            .ok()?
            .flatten()
            .filter_map(|f| {
                let n = f.file_name().to_string_lossy().to_string();
                let version = n
                    .strip_prefix(prefix)?
                    .split('.')
                    .map(|s| s.parse::<u32>().ok())
                    .collect::<Option<Vec<_>>>()?;
                if self == Self::Blender && version.as_slice() < &[4, 2] {
                    return None;
                }
                let path = f.path().join(exe);
                path.is_file().then_some((version, path))
            })
            .collect::<Vec<_>>();
        items.sort();
        items.pop().map(|(_, p)| p)
    }
    fn checked(self, path: &Path) -> Result<()> {
        ensure!(
            path.is_absolute()
                && path.is_file()
                && path
                    .file_name()
                    .is_some_and(|s| s.eq_ignore_ascii_case(self.file())),
            "Choisis l’exécutable {}.",
            self.file()
        );
        ensure!(
            !path.as_os_str().to_string_lossy().starts_with(r"\\"),
            "Sélectionne un éditeur local."
        );
        policy::regular(path)
    }
}

pub struct Editors(Mutex<[Option<PathBuf>; 2]>);
impl Default for Editors {
    fn default() -> Self {
        Self(Mutex::new([
            Editor::Blender.discover(),
            Editor::Unreal.discover(),
        ]))
    }
}
impl Editors {
    pub fn get(&self, which: Editor) -> Result<PathBuf> {
        let path = self.0.lock().unwrap()[which as usize]
            .clone()
            .context("Éditeur absent. Utilise « Localiser » dans les connexions 3D.")?;
        which.checked(&path)?;
        Ok(path)
    }
    pub fn describe(&self) -> Value {
        let describe = |which: Editor| {
            let path = self.get(which).ok();
            let plugin = script(which).ok();
            json!({"exe":path,"script":plugin})
        };
        json!({"Blender":describe(Editor::Blender),"Unreal":describe(Editor::Unreal)})
    }
    pub fn locate(&self, which: Editor) -> Result<()> {
        if let Some(path) = rfd::FileDialog::new()
            .set_title(format!("Localiser {}", which.file()))
            .add_filter(which.file(), &["exe"])
            .pick_file()
        {
            which.checked(&path)?;
            if desktop::ask_native(
                "Utiliser cet éditeur pour cette session ?",
                &format!(
                    "Issou.AI pourra lancer cet exécutable local. Valide uniquement une installation de confiance.\n\n{}",
                    path.display()
                ),
            ) {
                self.0.lock().unwrap()[which as usize] = Some(path);
            }
        }
        Ok(())
    }
    pub fn start(&self, which: Editor, blank: bool) -> Result<bool> {
        let path = self.get(which)?;
        let integration = script(which)?;
        let mut cmd = Command::new(&path);
        cmd.current_dir(path.parent().unwrap())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if which == Editor::Blender {
            cmd.args(["--factory-startup", "--disable-autoexec"]);
            if !blank {
                let Some(file) = pick("blend")? else {
                    return Ok(false);
                };
                cmd.arg(file);
            }
            cmd.arg("--python").arg(integration);
        } else {
            let Some(file) = pick("uproject")? else {
                return Ok(false);
            };
            configure_unreal(&mut cmd, &file, &integration)?;
            if !desktop::ask_native(
                "Ouvrir ce projet Unreal de confiance ?",
                &format!(
                    "{}\n\n{}\n\nLes extensions Python, Editor Scripting, Interchange et glTF seront activées pour cette ouverture. Le projet peut contenir du code. Vérifie la version choisie et ferme toute autre instance de ce projet.",
                    file.display(),
                    path.display()
                ),
            ) {
                return Ok(false);
            }
        }
        // L’éditeur interactif reste la propriété de l’utilisateur, même si le chat se ferme.
        let mut child = cmd.spawn().context("Ouverture de l’éditeur")?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(true)
    }
}
pub(super) fn configure_unreal(cmd: &mut Command, file: &Path, integration: &Path) -> Result<()> {
    let s = integration.to_string_lossy().replace('\\', "/");
    ensure!(
        !s.contains([',', ';', '"', '\r', '\n', '\'']),
        "Ce chemin n’est pas compatible avec le démarrage automatique d’Unreal. Exécute le fichier du connecteur depuis l’éditeur."
    );
    cmd.arg(file).arg("-EnablePlugins=PythonScriptPlugin,EditorScriptingUtilities,GLTFExporter,InterchangeEditor").arg("-NoPythonPipInstall")
        .raw_arg(format!(r#"-ExecCmds="py {s}""#));
    Ok(())
}
pub fn pick(ext: &str) -> Result<Option<PathBuf>> {
    let Some(file) = rfd::FileDialog::new()
        .set_title(format!("Choisir un fichier .{ext} local"))
        .add_filter(ext, &[ext])
        .pick_file()
    else {
        return Ok(None);
    };
    ensure!(
        !file.to_string_lossy().starts_with(r"\\")
            && file
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case(ext))
            && file.is_file(),
        "Choisis un fichier local .{ext}."
    );
    policy::regular(&file)?;
    Ok(Some(file))
}
pub fn script(which: Editor) -> Result<PathBuf> {
    let exe = model::exe_dir()?;
    let base = if model::installed(&exe).is_some() {
        exe
    } else {
        exe.ancestors()
            .take(5)
            .find(|p| p.join("integrations/commun/canal.py").is_file())
            .context("Connecteurs absents. Répare l’installation.")?
            .to_owned()
    };
    let folder = policy::safe_join(&base, "integrations")?;
    for (name, data) in [FILES[0], FILES[which.plugin()]] {
        let actual = policy::bounded(&policy::safe_join(&folder, name)?, 256_000)?;
        ensure!(
            actual == data,
            "Le connecteur a changé. Répare l’installation avant de l’exécuter."
        );
    }
    policy::safe_join(&folder, FILES[which.plugin()].0)
}

pub async fn render(
    exe: &Path,
    path: &Path,
    actions: &[Action],
    preview: bool,
    cancel: &CancellationToken,
) -> Result<Value> {
    actions::validate(actions, &[], true)?;
    Editor::Blender.checked(exe)?;
    ensure!(!cancel.is_cancelled(), "Création annulée.");
    ensure!(
        platform::free_space(path)? > 180_000_000,
        "Espace libre insuffisant pour le rendu de la scène."
    );
    let input = path.join("commande.json");
    policy::atomic_new(
        &input,
        &serde_json::to_vec(&json!({"actions":actions,"preview_only":preview}))?,
    )?;
    let group = platform::job(Some(4 * 1024 * 1024 * 1024), None)?;
    let mut child = Command::new(exe)
        .current_dir(exe.parent().unwrap())
        .args([
            "--background",
            "--factory-startup",
            "--disable-autoexec",
            "--threads",
            "4",
            "--python-exit-code",
            "15",
            "--python",
        ])
        .arg(script(Editor::Blender)?)
        .arg("--")
        .arg(&input)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .context("Démarrage de l’atelier Blender")?;
    if let Err(e) = platform::attach(&group, child.as_handle()) {
        let _ = child.kill();
        let _ = child.wait();
        return Err(e);
    }
    let started = Instant::now();
    loop {
        if let Some(result) = child.try_wait()? {
            ensure!(
                result.success(),
                "Blender a interrompu le rendu ({result}). Vérifie sa version et la mémoire disponible."
            );
            break;
        }
        ensure!(
            started.elapsed() < Duration::from_secs(180),
            "Le rendu a dépassé trois minutes."
        );
        tokio::select! {
            _=cancel.cancelled()=>bail!("Rendu interrompu."),
            _=tokio::time::sleep(Duration::from_millis(120))=>{}
        }
    }
    drop(group);
    let response: Value =
        serde_json::from_slice(&policy::bounded(&path.join("resultat.json"), 128_000)?)?;
    ensure!(
        response["objects"]
            .as_array()
            .is_some_and(|o| o.len() == actions.len()),
        "Blender n’a pas confirmé le nombre d’objets."
    );
    let png = policy::bounded(&path.join("apercu.png"), 6_000_000)?;
    ensure!(
        png.starts_with(b"\x89PNG\r\n\x1a\n") && png.len() > 100,
        "Aperçu Blender incomplet."
    );
    if !preview {
        check_glb(&policy::bounded(&path.join("scene.glb"), 80_000_000)?)?;
        let file = path.join("scene.blend");
        policy::regular(&file)?;
        ensure!(fs::metadata(&file)?.len() > 4096, "Scène Blender absente.");
    }
    for f in ["commande.json", "resultat.json"] {
        let _ = fs::remove_file(path.join(f));
    }
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chemins_et_scripts() {
        for e in [Editor::Blender, Editor::Unreal] {
            assert!(script(e).unwrap().is_file());
            assert!(e.checked(Path::new("C:/Windows/System32/cmd.exe")).is_err());
        }
        assert!(Editor::from("PowerShell").is_err());
    }
}
