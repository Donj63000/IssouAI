//! Cet écran natif reste disponible si la vue Microsoft n'est pas encore installée.
use crate::{platform, policy};
use anyhow::{Context, Result, ensure};
use futures_util::StreamExt;
use std::{os::windows::process::CommandExt, path::Path, process::Command, time::Duration};
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
pub fn powershell() -> Result<Command> {
    let windows = std::env::var_os("SystemRoot").context("Dossier Windows inconnu")?;
    let mut command =
        Command::new(Path::new(&windows).join("System32/WindowsPowerShell/v1.0/powershell.exe"));
    command.creation_flags(CREATE_NO_WINDOW).args([
        "-NoLogo",
        "-NoProfile",
        "-NonInteractive",
        "-Command",
    ]);
    Ok(command)
}
fn check(
    available: bool,
    approve: impl FnOnce() -> bool,
    setup: impl FnOnce() -> Result<()>,
) -> Result<()> {
    if available {
        return Ok(());
    }
    ensure!(approve(), "L’installation de WebView2 a été annulée.");
    setup()
}
/// Je demande seulement l'accord pour WebView2. Le choix du modèle reste
/// dans la même interface sur un PC neuf et sur un poste déjà équipé.
pub fn ensure_webview(root: &Path) -> Result<()> {
    check(
        wry::webview_version().is_ok(),
        || {
            crate::desktop::ask_native(
                "Composant Windows nécessaire",
                "Issou.AI a besoin de Microsoft Edge WebView2. Télécharger le programme officiel Microsoft et l’exécuter après vérification de sa signature ?",
            )
        },
        || webview(root),
    )
}
fn webview(root: &Path) -> Result<()> {
    let bytes = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            let client = reqwest::Client::builder()
                .https_only(true)
                .timeout(Duration::from_secs(75))
                .build()?;
            let res = client
                .get("https://go.microsoft.com/fwlink/p/?LinkId=2124703")
                .send()
                .await?
                .error_for_status()?;
            let mut bytes = Vec::new();
            let mut stream = res.bytes_stream();
            while let Some(data) = stream.next().await {
                let part = data?;
                ensure!(
                    bytes.len() + part.len() <= 12 * 1024 * 1024,
                    "Le programme Microsoft dépasse la taille prévue."
                );
                bytes.extend_from_slice(&part);
            }
            Ok::<_, anyhow::Error>(bytes)
        })?;
    let installer = root.join(format!("WebView2-{}.exe", platform::id()));
    policy::write_new(&installer, &bytes)?;
    let result = (|| -> Result<()> {
        let verified=powershell()?.env("ISSOU_BOOTSTRAP",&installer)
            .arg("$s=Get-AuthenticodeSignature -LiteralPath $env:ISSOU_BOOTSTRAP; if($s.Status -ne 'Valid' -or $s.SignerCertificate.GetNameInfo('SimpleName',$false) -ne 'Microsoft Corporation'){exit 1}").status()?;
        ensure!(
            verified.success(),
            "Le programme WebView2 ne possède pas une signature Microsoft vérifiable."
        );
        let setup = Command::new(&installer)
            .args(["/silent", "/install"])
            .creation_flags(CREATE_NO_WINDOW)
            .status()?;
        ensure!(
            setup.success() && wry::webview_version().is_ok(),
            "WebView2 n’a pas pu être installé. Vérifiez la connexion et les droits Windows."
        );
        Ok(())
    })();
    let _ = std::fs::remove_file(installer);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detection_absence_refus_et_reprise_webview() {
        check(
            true,
            || panic!("Demande inutile"),
            || panic!("Runtime déjà présent"),
        )
        .unwrap();
        assert!(check(false, || false, || panic!("Téléchargement refusé")).is_err());
        assert!(check(false, || true, || Err(anyhow::anyhow!("Signature absente"))).is_err());
        let mut count = 0;
        check(
            false,
            || true,
            || {
                count += 1;
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(count, 1);
    }
}
