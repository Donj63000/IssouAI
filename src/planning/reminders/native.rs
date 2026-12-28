//! L'application Win32 n'est pas empaquetée en MSIX. Je programme un réveil
//! ponctuel dans la session Windows et j'affiche le rappel sans charger Qwen.
use super::*;
use crate::{model, owned, platform, policy, storage};
use std::path::PathBuf;
use windows::{
    Data::Xml::Dom::XmlDocument,
    UI::Notifications::{NotificationSetting, ToastNotification, ToastNotificationManager},
    Win32::{
        Foundation::{PROPERTYKEY, RPC_E_CHANGED_MODE, VARIANT_FALSE, VARIANT_TRUE},
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READWRITE,
                StructuredStorage::{
                    InitPropVariantFromCLSID, PROPVARIANT, PVCHF_DEFAULT, PropVariantChangeType,
                },
            },
            TaskScheduler::{
                IExecAction, ITaskService, TASK_ACTION_EXEC, TASK_CREATE,
                TASK_INSTANCES_IGNORE_NEW, TASK_LOGON_INTERACTIVE_TOKEN, TASK_RUNLEVEL_LUA,
                TASK_TRIGGER_TIME, TASK_UPDATE, TaskScheduler,
            },
            Variant::{VARIANT, VT_LPWSTR},
            WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
        },
        UI::Shell::{IShellLinkW, PropertiesSystem::IPropertyStore, ShellLink},
    },
    core::{BSTR, GUID, HSTRING, Interface, PCWSTR},
};
use winreg::{RegKey, enums::HKEY_CURRENT_USER};

const ID: &str = "DonjDev.IssouAI.Planning";
const WORKER: &str = "--planning-rappels";
const OPEN: &str = "--planning-ouvrir";
const SCHEME: &str = "issou-planning://reminder/";
const REG: &str = r"Software\Classes\issou-planning";
const GROUP: &str = "planning";

// Je n'équilibre que les appels à RoInitialize qui ont réussi sur ce fil.
struct Apartment(bool);
impl Apartment {
    fn enter() -> Result<Self> {
        match unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
            Ok(()) => Ok(Self(true)),
            Err(e) if e.code() == RPC_E_CHANGED_MODE => Ok(Self(false)),
            Err(e) => Err(e.into()),
        }
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { RoUninitialize() }
        }
    }
}

pub(crate) fn identify_shortcut(path: &Path) -> Result<()> {
    let _com = Apartment::enter()?;
    let p = platform::wide(path);
    // PKEY_AppUserModel_ID et PKEY_AppUserModel_ToastActivatorCLSID.
    // L'activation se fait uniquement par le protocole local ci-dessous.
    let property = |pid| PROPERTYKEY {
        fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
        pid,
    };
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let file: IPersistFile = link.cast()?;
        file.Load(PCWSTR(p.as_ptr()), STGM_READWRITE)?;
        let props: IPropertyStore = link.cast()?;
        let mut name = PROPVARIANT::default();
        PropVariantChangeType(&mut name, &PROPVARIANT::from(ID), PVCHF_DEFAULT, VT_LPWSTR)?;
        props.SetValue(&property(5), &name)?;
        let clsid =
            InitPropVariantFromCLSID(&GUID::from_u128(0x63c37112_d12b_456a_9f73_98bbad44ccb2))?;
        props.SetValue(&property(26), &clsid)?;
        props.Commit()?;
        file.Save(PCWSTR(p.as_ptr()), true)?;
    }
    Ok(())
}

fn installed() -> Result<(PathBuf, String)> {
    let root =
        owned::registered().context("Installe Issou.AI pour programmer les alertes Windows.")?;
    let program = policy::safe_join(&root, owned::APP)?;
    let manifest = owned::inventory(&program)?;
    let exe = policy::safe_join(&program, manifest.application()?)?;
    ensure!(
        exe == std::env::current_exe()? && exe.ends_with(owned::APPLICATION),
        "Seule l’application installée peut programmer les rappels."
    );
    Ok((exe, owned::owner(&root)?.id))
}

fn is_same_program(path: &Path, exe: &Path) -> bool {
    path.parent() == exe.parent()
        && path
            .file_name()
            .and_then(|v| v.to_str())
            .is_some_and(|name| {
                name == "IssouAI.exe"
                    || name
                        .strip_prefix("IssouAIV")
                        .and_then(|v| v.strip_suffix("[BETA].exe"))
                        .and_then(owned::version_numbers)
                        .is_some()
            })
}

fn owns_command(command: &str, exe: &Path) -> bool {
    command
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix(&format!(r#"" {OPEN} "%1""#)))
        .is_some_and(|s| is_same_program(Path::new(s), exe))
}

fn owns_worker(path: &str, arguments: &str, exe: &Path) -> bool {
    arguments == WORKER && is_same_program(Path::new(path), exe)
}

fn protocol(exe: &Path, owner: &str, add: bool) -> Result<()> {
    let hk = RegKey::predef(HKEY_CURRENT_USER);
    let name = exe
        .to_str()
        .context("Chemin de l’installation non pris en charge.")?;
    ensure!(
        (!add || !name.contains(['"', '%'])) && exe.is_absolute(),
        "Chemin du programme incompatible avec l’ouverture depuis une alerte."
    );
    let command = format!(r#""{name}" {OPEN} "%1""#);
    match hk.open_subkey(REG) {
        Ok(existing) => {
            if existing
                .get_value::<String, _>("IssouOwner")
                .ok()
                .as_deref()
                != Some(owner)
            {
                ensure!(
                    !add,
                    "L’association de notification est déjà utilisée par un autre programme."
                );
                return Ok(());
            }
            if let Ok(sub) = existing.open_subkey(r"shell\open\command") {
                let old: String = sub.get_value("")?;
                if !owns_command(&old, exe) {
                    ensure!(!add, "L’association de notification a changé.");
                    return Ok(());
                }
                if add && old == command {
                    return Ok(());
                }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if !add {
                return Ok(());
            }
        }
        Err(e) => return Err(e.into()),
    }
    if add {
        let (key, _) = hk.create_subkey(REG)?;
        key.set_value("IssouOwner", &owner)?;
        key.set_value("", &"URL:Issou.AI Planning")?;
        key.set_value("URL Protocol", &"")?;
        key.create_subkey(r"shell\open\command")?
            .0
            .set_value("", &command)?;
    } else {
        // Ne pas effacer d'éventuelles sous-clés étrangères ajoutées après coup.
        for suffix in [r"\shell\open\command", r"\shell\open", r"\shell", ""] {
            if let Err(e) = hk.delete_subkey(format!("{REG}{suffix}"))
                && e.kind() != std::io::ErrorKind::NotFound
            {
                return Err(e.into());
            }
        }
    }
    Ok(())
}

fn task(exe: &Path, owner: &str, when: Option<Moment>) -> Result<()> {
    ensure!(
        storage::valid_id(owner),
        "Identifiant de l’installation invalide."
    );
    let name = BSTR::from(format!("Issou.AI-Planning-{owner}").as_str());
    let source = format!("{ID}/{owner}");
    let empty = VARIANT::default();
    unsafe {
        let scheduler: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        scheduler.Connect(&empty, &empty, &empty, &empty)?;
        let folder = scheduler.GetFolder(&BSTR::from("\\"))?;
        let existing = match folder.GetTask(&name) {
            Ok(registered) => {
                let def = registered.Definition()?;
                let mut marker = BSTR::default();
                def.RegistrationInfo()?.Source(&mut marker)?;
                let acts = def.Actions()?;
                let mut count = 0;
                acts.Count(&mut count)?;
                if marker.to_string() != source || count != 1 {
                    ensure!(
                        when.is_none(),
                        "Le réveil Windows appartient à une autre application."
                    );
                    return Ok(());
                }
                let mut path = BSTR::default();
                let mut args = BSTR::default();
                let Ok(exec) = acts.get_Item(1)?.cast::<IExecAction>() else {
                    ensure!(when.is_none(), "Le type de réveil Windows a changé.");
                    return Ok(());
                };
                exec.Path(&mut path)?;
                exec.Arguments(&mut args)?;
                if !owns_worker(&path.to_string(), &args.to_string(), exe) {
                    ensure!(when.is_none(), "L’action du réveil Windows a changé.");
                    return Ok(());
                }
                true
            }
            Err(e) if e.code() == windows::core::HRESULT::from_win32(2) => false,
            Err(e) => return Err(e.into()),
        };
        let Some(at) = when else {
            if existing {
                folder.DeleteTask(&name, 0)?;
            }
            return Ok(());
        };
        let def = scheduler.NewTask(0)?;
        let info = def.RegistrationInfo()?;
        info.SetAuthor(&BSTR::from("Donj Dev"))?;
        info.SetSource(&BSTR::from(source.as_str()))?;
        info.SetDescription(&BSTR::from(
            "Rappels locaux du Planning Issou.AI. Désactivables dans les réglages de l’agenda.",
        ))?;
        let user = def.Principal()?;
        user.SetLogonType(TASK_LOGON_INTERACTIVE_TOKEN)?;
        user.SetRunLevel(TASK_RUNLEVEL_LUA)?;
        let settings = def.Settings()?;
        settings.SetDisallowStartIfOnBatteries(VARIANT_FALSE)?;
        settings.SetStopIfGoingOnBatteries(VARIANT_FALSE)?;
        settings.SetStartWhenAvailable(VARIANT_TRUE)?;
        settings.SetExecutionTimeLimit(&BSTR::from("PT2M"))?;
        settings.SetMultipleInstances(TASK_INSTANCES_IGNORE_NEW)?;
        let trigger = def.Triggers()?.Create(TASK_TRIGGER_TIME)?;
        trigger.SetStartBoundary(&BSTR::from(precise(at).as_str()))?;
        // Un réveil de rattrapage reste disponible si la session a été coupée
        // juste avant que le processus puisse reprogrammer l'échéance suivante.
        trigger.Repetition()?.SetInterval(&BSTR::from("PT12H"))?;
        let exec: IExecAction = def.Actions()?.Create(TASK_ACTION_EXEC)?.cast()?;
        exec.SetPath(&BSTR::from(
            exe.to_str().context("Chemin de réveil invalide.")?,
        ))?;
        exec.SetArguments(&BSTR::from(WORKER))?;
        let flags = if existing { TASK_UPDATE } else { TASK_CREATE };
        folder.RegisterTaskDefinition(
            &name,
            &def,
            flags.0,
            &empty,
            &empty,
            TASK_LOGON_INTERACTIVE_TOKEN,
            &empty,
        )?;
    }
    Ok(())
}

pub(super) fn schedule(
    db: &Connection,
    s: &Value,
    now: Moment,
    next: Option<Moment>,
) -> Result<()> {
    let use_windows = enabled(s, "windows");
    let previous = get(db, "wake")?;
    if !use_windows && previous.is_empty() {
        return Ok(());
    }
    let (exe, owner) = installed()?;
    let at = if use_windows {
        // Les séries n'ont pas toujours de fin. Même en cas de longue absence
        // je recalcule la fenêtre de dates sans garder un modèle en mémoire.
        let tomorrow = (now.date() + Duration::days(1))
            .and_hms_opt(0, 1, 0)
            .unwrap();
        Some(next.map_or(tomorrow, |at| at.min(tomorrow)))
    } else {
        None
    };
    let signature = at
        .map(|t| format!("{}|{}|{}", owner, exe.display(), precise(t)))
        .unwrap_or_default();
    let hour = now.format("%Y-%m-%dT%H").to_string();
    let privacy = if enabled(s, "private") {
        "private"
    } else {
        "public"
    };
    let was_public = get(db, "privacy")? == "public";
    let current = previous == signature && get(db, "checked")? == hour;
    if current && was_public == (privacy == "public") && get(db, "warning")?.is_empty() {
        return Ok(());
    }
    let _com = Apartment::enter()?;
    if use_windows {
        if was_public && privacy == "private" {
            ToastNotificationManager::History()?.ClearWithId(&HSTRING::from(ID))?;
        }
        set(db, "privacy", privacy)?;
        if !current {
            // Je note aussi une installation incomplète. Le commutateur
            // Windows doit permettre le retrait même en cas de refus ultérieur.
            set(db, "wake", "pending")?;
            protocol(&exe, &owner, true)?;
            task(&exe, &owner, at)?;
            set(db, "wake", &signature)?;
            set(db, "checked", &hour)?;
        }
        ensure!(
            ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(ID))?.Setting()?
                == NotificationSetting::Enabled,
            "Vérifie les autorisations de notifications Windows pour Issou.AI."
        );
    } else {
        task(&exe, &owner, None)?;
        protocol(&exe, &owner, false)?;
        ToastNotificationManager::History()?.ClearWithId(&HSTRING::from(ID))?;
        set(db, "wake", "")?;
    }
    Ok(())
}

pub(crate) fn unregister(root: &Path, exe: &Path) -> Result<()> {
    let owner = owned::owner(root)?.id;
    let profile = model::local_data()?;
    let active = owned::registered().as_deref() == Some(root);
    let association = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(REG)
        .ok()
        .and_then(|r| r.get_value::<String, _>("IssouOwner").ok());
    let db = profile
        .join("planning-rappels.sqlite3")
        .is_file()
        .then(|| open(&profile).ok())
        .flatten();
    let wake = db
        .as_ref()
        .and_then(|db| get(db, "wake").ok())
        .unwrap_or_default();
    if association.as_deref() != Some(owner.as_str()) && !wake.starts_with(&format!("{owner}|")) {
        return Ok(());
    }
    let _com = Apartment::enter()?;
    task(exe, &owner, None)?;
    protocol(exe, &owner, false)?;
    if active {
        let _ = ToastNotificationManager::History().and_then(|h| h.ClearWithId(&HSTRING::from(ID)));
    }
    if let Some(db) = db {
        // Une erreur des données d'agenda ne doit pas bloquer le retrait du
        // programme. Le cache sera de toute façon revérifié à la réouverture.
        let _ = db.execute("DELETE FROM status WHERE k='wake' AND v=?1", [wake]);
    }
    Ok(())
}

fn escaped(value: &str) -> String {
    value
        .chars()
        .filter(|c| !c.is_control() && !matches!(*c, '\u{fffe}' | '\u{ffff}'))
        .take(280)
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn xml(card: &Value, private: bool, audible: bool) -> Result<String> {
    let id = text(card, "id");
    ensure!(storage::valid_id(id), "Rappel invalide.");
    let (title, details) = if private {
        (
            "Issou.AI · Planning".to_string(),
            "Un rappel privé est disponible.".to_string(),
        )
    } else {
        (escaped(text(card, "title")), escaped(text(card, "message")))
    };
    let audio = if audible {
        ""
    } else {
        r#"<audio silent="true"/>"#
    };
    Ok(format!(
        r#"<toast activationType="protocol" launch="{SCHEME}{id}"><visual><binding template="ToastGeneric"><text>{title}</text><text>{details}</text></binding></visual>{audio}</toast>"#
    ))
}

pub(super) fn toast(card: &Value, private: bool, audible: bool) -> Result<()> {
    let (exe, owner) = installed()?;
    // Quelqu'un peut avoir remplacé l'association depuis le dernier contrôle.
    // Dans ce cas je ne publie pas de notification menant à son programme.
    protocol(&exe, &owner, true)?;
    let _com = Apartment::enter()?;
    let doc = XmlDocument::new()?;
    doc.LoadXml(&HSTRING::from(xml(card, private, audible)?.as_str()))?;
    let message = ToastNotification::CreateToastNotification(&doc)?;
    message.SetGroup(&HSTRING::from(GROUP))?;
    message.SetTag(&HSTRING::from(&text(card, "id")[..16]))?;
    let sender = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(ID))?;
    ensure!(
        sender.Setting()? == NotificationSetting::Enabled,
        "Vérifie les réglages de notification Windows."
    );
    sender.Show(&message)?;
    Ok(())
}

pub(super) fn dismiss(id: &str) -> Result<()> {
    ensure!(storage::valid_id(id), "Identifiant du rappel invalide.");
    installed()?;
    let _com = Apartment::enter()?;
    ToastNotificationManager::History()?.RemoveGroupedTagWithId(
        &HSTRING::from(&id[..16]),
        &HSTRING::from(GROUP),
        &HSTRING::from(ID),
    )?;
    Ok(())
}

fn parse_link(url: &str) -> Option<&str> {
    url.strip_prefix(SCHEME).filter(|s| storage::valid_id(s))
}

fn activate(db: &Connection, url: &str) -> Result<bool> {
    let Some(id) = parse_link(url) else {
        return Ok(false);
    };
    let changed = db.execute(
        "INSERT OR REPLACE INTO status(k,v)
        SELECT 'open',id FROM (
            SELECT id FROM notices WHERE pending=0 ORDER BY at DESC,rowid DESC LIMIT 200
        ) WHERE id=?1",
        [id],
    )?;
    Ok(changed == 1)
}

fn wake(root: &Path) -> Result<()> {
    let Ok(_guard) = crate::desktop::single_instance(false) else {
        return Ok(());
    };
    let now = Local::now().naive_local();
    let req = json!({"op":"list","from":(now.date()-Duration::days(1)).to_string(),
        "to":(now.date()+Duration::days(32)).to_string()});
    let snapshot = crate::planning::calendar::run(root, &req)?;
    tick(&mut open(root)?, &snapshot, now, true, true)?;
    Ok(())
}

/// Ce point d'entrée traite exclusivement un réveil local ou un lien qui
/// cible un reçu existant. Le contenu du lien n'est jamais une commande.
pub fn background_entry() -> Result<bool> {
    let mut args = std::env::args_os().skip(1);
    let Some(action) = args.next() else {
        return Ok(false);
    };
    if action != WORKER && action != OPEN {
        return Ok(false);
    }
    if cfg!(test) || installed().is_err() {
        return Ok(true);
    }
    let Ok(root) = model::local_data() else {
        return Ok(true);
    };
    if !root.join("planning-active").is_file() {
        return Ok(true);
    }
    if action == OPEN {
        let Some(url) = args.next().and_then(|v| v.into_string().ok()) else {
            return Ok(true);
        };
        if args.next().is_some() || parse_link(&url).is_none() {
            return Ok(true);
        }
        let db = open(&root)?;
        if !activate(&db, &url)? {
            return Ok(true);
        }
        // Un clic très rapide peut arriver pendant que le réveil libère
        // encore son verrou. Je ne le confonds pas avec une fenêtre ouverte.
        for _ in 0..15 {
            if get(&db, "open")?.is_empty() {
                return Ok(true);
            }
            if crate::desktop::single_instance(false).is_ok() {
                return Ok(false);
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        return Ok(true);
    }
    // Un réveil nocturne ne doit jamais provoquer de fenêtre modale.
    if args.next().is_none()
        && wake(&root).is_err()
        && let Ok(db) = open(&root)
    {
        let _ = set(
            &db,
            "warning",
            "Le dernier contrôle des rappels en arrière-plan a échoué.",
        );
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn un_lien_de_rappel_ne_transporte_que_son_identifiant() {
        let id = "112233445566778899aabbcc";
        assert_eq!(parse_link(&format!("{SCHEME}{id}")), Some(id));
        for url in [
            format!("{SCHEME}{id}?op=delete"),
            format!("{SCHEME}{id} --desinstaller"),
            format!("{SCHEME}../{id}"),
            format!("https://example.org/{id}"),
        ] {
            assert!(parse_link(&url).is_none());
        }
    }
    #[test]
    fn contenu_echappe_et_confidentialite_des_notifications() -> Result<()> {
        let card = json!({"id":"112233445566778899aabbcc","title":"<Jo & Léo>","message":"secret <audio/>\u{fffe}\u{ffff}"});
        let full = xml(&card, false, true)?;
        assert!(full.contains("&lt;Jo &amp; Léo&gt;") && !full.contains("<audio"));
        assert!(!full.contains(['\u{fffe}', '\u{ffff}']));
        let private = xml(&card, true, false)?;
        assert!(
            !private.contains("Jo") && !private.contains("secret") && private.contains("silent")
        );
        Ok(())
    }
    #[test]
    fn une_tache_etrangere_n_est_pas_remplacee() {
        let exe = Path::new(r"C:\Test\application\IssouAIV0.4.0[BETA].exe");
        assert!(is_same_program(
            Path::new(r"C:\Test\application\IssouAIV0.3.0[BETA].exe"),
            exe
        ));
        assert!(!is_same_program(
            Path::new(r"D:\Autre\application\IssouAIV0.4.0[BETA].exe"),
            exe
        ));
        assert!(!is_same_program(
            Path::new(r"C:\Test\application\autre.exe"),
            exe
        ));
    }

    #[test]
    fn retrait_apres_restauration_reconnait_uniquement_les_arguments_d_origine() {
        let exe = Path::new(r"C:\Test\application\IssouAIV0.3.0[BETA].exe");
        let main = r"C:\Test\application\IssouAIV0.4.0[BETA].exe";
        assert!(owns_worker(main, WORKER, exe));
        assert!(!owns_worker(main, "--planning-rappels --desinstaller", exe));
        assert!(!owns_worker(main, "", exe));
        assert!(owns_command(
            &format!(r#""{main}" --planning-ouvrir "%1""#),
            exe
        ));
        assert!(!owns_command(
            &format!(r#""{main}" --desinstaller "%1""#),
            exe
        ));
        assert!(!owns_command(
            &format!(r#""{main}" --planning-ouvrir "%1" --essai"#),
            exe
        ));
        assert!(!owns_command(
            r#""D:\Autre\application\IssouAI.exe" --planning-ouvrir "%1""#,
            exe
        ));
    }

    #[test]
    fn cliquer_application_fermee_ouvre_le_recu_une_seule_fois_a_la_reprise() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let now = parse("2027-01-07T08:00")?;
        let req = json!({"op":"tick","events":[],"tasks":[],"settings":{"morning":"08:00"}});
        let wake = tick(&mut open(tmp.path())?, &req, now, false, true)?;
        let id = text(&wake["alerts"][0], "id");
        assert!(activate(&open(tmp.path())?, &format!("{SCHEME}{id}"))?);
        // Un éventuel réveil Windows intermédiaire laisse le clic à l'interface.
        let late = tick(&mut open(tmp.path())?, &req, now, false, true)?;
        assert!(late["openId"].is_null());
        let launch = tick(&mut open(tmp.path())?, &req, now, false, false)?;
        assert_eq!(launch["openId"], id);
        assert_eq!(launch["alerts"], json!([]));
        let data = run(tmp.path(), &json!({"op":"inbox"}), true)?;
        assert_eq!(data["alerts"][0]["id"], id);
        assert!(tick(&mut open(tmp.path())?, &req, now, false, false)?["openId"].is_null());
        Ok(())
    }
    #[test]
    fn seul_un_recu_visible_peut_ouvrir_le_centre() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let db = open(tmp.path())?;
        let id = "112233445566778899aabbcc";
        let url = format!("{SCHEME}{id}");
        assert!(!activate(&db, &url)?);
        db.execute(
            "INSERT INTO notices(id,at,payload,pending) VALUES(?1,'2027-01-07T10:00','{}',1)",
            [id],
        )?;
        assert!(!activate(&db, &url)?);
        assert_eq!(get(&db, "open")?, "");
        db.execute("UPDATE notices SET pending=0 WHERE id=?1", [id])?;
        assert!(activate(&db, &url)?);
        assert_eq!(get(&db, "open")?, id);
        Ok(())
    }

    #[test]
    fn le_raccourci_temporaire_porte_l_identite_des_notifications() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("Issou.AI.lnk");
        let p = platform::wide(&path);
        let exe = platform::wide(std::env::current_exe()?);
        let _com = Apartment::enter()?;
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(PCWSTR(exe.as_ptr()))?;
            link.cast::<IPersistFile>()?
                .Save(PCWSTR(p.as_ptr()), true)?;
        }
        identify_shortcut(&path)?;
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.cast::<IPersistFile>()?
                .Load(PCWSTR(p.as_ptr()), STGM_READWRITE)?;
            let props: IPropertyStore = link.cast()?;
            let name = props.GetValue(&PROPERTYKEY {
                fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
                pid: 5,
            })?;
            assert_eq!(name.to_string(), ID);
        }
        Ok(())
    }
}
