//! L'application et l'installateur partagent le verrou Windows pendant le passage
//! de relais. Une simple création de processus ne vaut pas confirmation de démarrage.
use crate::{owned, platform, policy, storage};
use anyhow::{Context, Result, bail, ensure};
use std::{
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::Path,
    process::Command,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{ERROR_ALREADY_EXISTS, GetLastError, WAIT_OBJECT_0},
    System::Threading::{
        CreateEventW, EVENT_MODIFY_STATE, OpenEventW, SetEvent, WaitForSingleObject,
    },
};

fn name(id: &str, state: &str) -> Vec<u16> {
    platform::wide(format!("Local\\DonjDev-IssouAI-{id}-{state}"))
}

fn create(id: &str, state: &str) -> Result<OwnedHandle> {
    let raw = unsafe { CreateEventW(std::ptr::null(), 1, 0, name(id, state).as_ptr()) };
    let status = unsafe { GetLastError() };
    ensure!(!raw.is_null(), "Signal d’ouverture indisponible.");
    let event = unsafe { OwnedHandle::from_raw_handle(raw) };
    ensure!(
        status != ERROR_ALREADY_EXISTS,
        "Signal d’ouverture déjà utilisé."
    );
    Ok(event)
}

fn open(state: &str) -> Option<OwnedHandle> {
    let mut args = std::env::args().skip(1);
    if args.next()? != "--depuis-installateur" {
        return None;
    }
    let id = args.next()?;
    if !storage::valid_id(&id) || args.next().is_some() {
        return None;
    }
    let handle = unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, name(&id, state).as_ptr()) };
    (!handle.is_null()).then(|| unsafe { OwnedHandle::from_raw_handle(handle) })
}

pub fn opening() -> bool {
    open("pret").is_some()
}

pub fn signal_opening(result: Result<()>) {
    if let Some(event) = open(if result.is_ok() { "pret" } else { "erreur" }) {
        unsafe { SetEvent(event.as_raw_handle()) };
    }
}

fn signalled(event: &OwnedHandle) -> bool {
    unsafe { WaitForSingleObject(event.as_raw_handle(), 0) == WAIT_OBJECT_0 }
}

pub(super) async fn launch(dir: &Path) -> Result<()> {
    let id = platform::id();
    let ready = create(&id, "pret")?;
    let failure = create(&id, "erreur")?;
    let mut child = Command::new(policy::safe_join(dir, owned::APPLICATION)?)
        .current_dir(dir)
        .args(["--depuis-installateur", &id])
        .spawn()
        .context("Ouverture de l’application installée")?;
    let start = Instant::now();
    loop {
        if child.try_wait()?.is_some() {
            bail!("Issou.AI s’est fermé avant de confirmer l’interface et le moteur.");
        }
        let failed = signalled(&failure);
        if failed || start.elapsed() >= Duration::from_secs(300) {
            // Je laisse l'application refermer sa base et son moteur avant de
            // restituer le dossier précédent. Je ne touche à aucun autre PID.
            for _ in 0..50 {
                if child.try_wait()?.is_some() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            if child.try_wait()?.is_none() {
                child.kill()?;
                child.wait()?;
            }
            bail!(if failed {
                "Le moteur installé n’a pas confirmé le chargement. Relance l’installation après avoir libéré de la mémoire."
            } else {
                "Délai de démarrage dépassé. Libère de la mémoire puis reprends."
            });
        }
        if signalled(&ready) {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(120)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signal_attendu_et_signal_refuse_sont_distincts() -> Result<()> {
        let id = platform::id();
        let ready = create(&id, "pret")?;
        let failure = create(&id, "erreur")?;
        assert!(create(&id, "pret").is_err());
        assert!(!signalled(&ready));
        unsafe { SetEvent(failure.as_raw_handle()) };
        assert!(signalled(&failure) && !signalled(&ready));
        Ok(())
    }
}
