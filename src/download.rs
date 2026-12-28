//! Transfert reprenable du seul poids choisi. Les URL sont figées dans model.rs et les liens CDN ne sont jamais journalisés.
use crate::{
    model::{self, Asset},
    platform, policy,
};
use anyhow::{Context, Result, bail, ensure};
use futures_util::StreamExt;
use reqwest::{Client, StatusCode, header, redirect};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;

pub const RESERVE: u64 = 1_000_000_000;
pub type Progress = Arc<dyn Fn(Phase, u64, u64, u64) + Send + Sync>;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Network,
    Check,
}
pub fn host_allowed(url: &url::Url) -> bool {
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.host_str().is_some_and(|h| {
            h == "huggingface.co" || h.ends_with(".huggingface.co") || h.ends_with(".hf.co")
        })
}
fn client() -> Result<Client> {
    Ok(Client::builder()
        .https_only(true)
        .no_proxy()
        .connect_timeout(Duration::from_secs(12))
        .read_timeout(Duration::from_secs(65))
        .redirect(redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 8 || !host_allowed(attempt.url()) {
                attempt.stop()
            } else {
                attempt.follow()
            }
        }))
        .user_agent(concat!(
            "IssouAI/",
            env!("CARGO_PKG_VERSION"),
            " (Windows; GGUF installer)"
        ))
        .build()?)
}
pub fn paths(dir: &Path, a: Asset) -> Result<(PathBuf, PathBuf)> {
    let dest = policy::safe_join(dir, a.name)?;
    let part = policy::safe_join(dir, &format!("{}.{}.part", a.name, &a.sha[..12]))?;
    Ok((dest, part))
}
pub fn remaining(dir: &Path, a: Asset) -> Result<u64> {
    if !dir.is_dir() {
        return Ok(a.size);
    }
    let (dest, part) = paths(dir, a)?;
    if dest
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() == a.size)
    {
        return Ok(0);
    }
    let offset = part.metadata().map_or(0, |m| m.len());
    Ok(if offset <= a.size {
        a.size - offset
    } else {
        a.size
    })
}
pub fn space(free: u64, left: u64, unpacked: u64) -> Result<()> {
    let need = left.saturating_add(unpacked).saturating_add(RESERVE);
    ensure!(
        free >= need,
        "Espace insuffisant. Il faut encore {:.2} Go disponibles, marge de sécurité comprise.",
        need as f64 / 1e9
    );
    Ok(())
}
fn check_range(status: StatusCode, h: &header::HeaderMap, start: u64, total: u64) -> Result<u64> {
    let pos = if status == StatusCode::PARTIAL_CONTENT {
        let text = h
            .get(header::CONTENT_RANGE)
            .context("Serveur sans plage de reprise")?
            .to_str()?;
        ensure!(
            start < total && text == format!("bytes {start}-{}/{total}", total - 1),
            "La plage renvoyée ne correspond pas au fichier partiel."
        );
        start
    } else if status == StatusCode::OK {
        0
    } else if status == StatusCode::TOO_MANY_REQUESTS {
        bail!("Quota de téléchargement atteint. Reprenez plus tard.")
    } else {
        bail!(
            "Source du modèle inaccessible (HTTP {}). Le transfert partiel est conservé.",
            status.as_u16()
        )
    };
    if let Some(len) = h.get(header::CONTENT_LENGTH) {
        ensure!(
            len.to_str()?.parse::<u64>()? == total - pos,
            "Taille distante inattendue."
        );
    }
    ensure!(
        h.get(header::CONTENT_ENCODING)
            .is_none_or(|v| v == "identity"),
        "Encodage de transfert inattendu."
    );
    Ok(pos)
}
async fn verify(
    path: PathBuf,
    a: Asset,
    token: CancellationToken,
    progress: Progress,
) -> Result<()> {
    progress(Phase::Check, 0, a.size, 0);
    tokio::task::spawn_blocking(move || {
        model::verify(&path, a, &token, |done, all| {
            progress(Phase::Check, done, all, 0)
        })
    })
    .await?
}
async fn transfer(
    client: &Client,
    url: &str,
    part: &Path,
    a: Asset,
    token: &CancellationToken,
    progress: &Progress,
) -> Result<()> {
    let mut offset = part.metadata().map_or(0, |m| m.len());
    ensure!(
        offset <= a.size,
        "Le fichier partiel est trop grand. Recommencez le transfert."
    );
    let mut renewed = false;
    while offset < a.size {
        ensure!(!token.is_cancelled(), "Transfert en pause.");
        let mut req = client.get(url).header(header::ACCEPT_ENCODING, "identity");
        if offset > 0 {
            req = req.header(header::RANGE, format!("bytes={offset}-"));
        }
        let res = tokio::select! {
            _=token.cancelled()=>bail!("Transfert en pause."),
            resp=req.send()=>resp.map_err(|_|anyhow::anyhow!("Connexion au dépôt interrompue. Vérifiez le réseau puis reprenez."))?
        };
        if !renewed && matches!(res.status().as_u16(), 401 | 403) {
            renewed = true;
            continue;
        }
        let start = check_range(res.status(), res.headers(), offset, a.size)?;
        space(
            platform::free_space(part.parent().unwrap())?,
            a.size - offset,
            0,
        )?;
        let mut options = tokio::fs::OpenOptions::new();
        if start == 0 {
            options.write(true).truncate(true).create(true);
        } else {
            options.append(true);
        }
        let mut file = options.open(part).await?;
        ensure!(
            file.metadata().await?.len() == start,
            "Le fichier partiel a changé."
        );
        let mut stream = res.bytes_stream();
        let mut written = start;
        progress(Phase::Network, start, a.size, 0);
        let mut last_time = Instant::now();
        let mut last_pos = written;
        let mut rate = 0u64;
        loop {
            let part = tokio::select! {biased;
                _=token.cancelled()=>{file.flush().await?;file.sync_data().await?;bail!("Transfert en pause.")},
                b=stream.next()=>b,
            };
            let Some(data) = part else { break };
            let data = data.map_err(|_| {
                anyhow::anyhow!("Réseau interrompu. Les octets déjà reçus sont conservés.")
            })?;
            ensure!(
                data.len() as u64 <= a.size - written,
                "Le téléchargement dépasse la taille prévue."
            );
            file.write_all(&data).await?;
            written += data.len() as u64;
            let elapsed = last_time.elapsed();
            if elapsed >= Duration::from_millis(330) || written == a.size {
                let instant =
                    ((written - last_pos) as f64 / elapsed.as_secs_f64().max(0.01)) as u64;
                rate = if rate == 0 {
                    instant
                } else {
                    (rate * 3 + instant) / 4
                };
                progress(Phase::Network, written, a.size, rate);
                last_pos = written;
                last_time = Instant::now();
            }
        }
        file.flush().await?;
        file.sync_all().await?;
        ensure!(
            written == a.size,
            "Transfert incomplet. Reprenez le téléchargement."
        );
        offset = written;
    }
    Ok(())
}
// Je ne traite comme réparable qu’un écart mesuré de taille ou d’empreinte.
// Un fichier inaccessible ou un arrêt de la vérification ne déclenche jamais son remplacement.
async fn load_with_repair(
    client: &Client,
    url: &str,
    dir: &Path,
    a: Asset,
    token: &CancellationToken,
    progress: Progress,
    approve: fn(&str, &str) -> bool,
) -> Result<PathBuf> {
    let (dest, part) = paths(dir, a)?;
    ensure!(!token.is_cancelled(), "Opération arrêtée.");
    let mut previous = None;
    if dest.exists() {
        let meta = fs::metadata(&dest)?;
        ensure!(meta.is_file(), "Le chemin du modèle n’est pas un fichier.");
        match verify(dest.clone(), a, token.clone(), progress.clone()).await {
            Ok(()) => return Ok(dest),
            Err(e) if e.is::<model::Damaged>() && !token.is_cancelled() => {
                let old = (meta.len(), meta.modified()?);
                ensure!(
                    approve(
                        "Réparer ce modèle local ?",
                        &format!(
                            "{e}\n\nTélécharger une copie vérifiée de {} ({:.2} Go) et remplacer ce seul fichier endommagé ?\n{}\nL’original est conservé jusqu’à la fin du contrôle.",
                            a.name,
                            a.size as f64 / 1e9,
                            dest.display()
                        )
                    ),
                    "Remplacement refusé. Le modèle a été conservé."
                );
                previous = Some(old);
            }
            Err(e) => return Err(e).context("Impossible de vérifier le modèle présent."),
        }
    }
    ensure!(!token.is_cancelled(), "Opération arrêtée.");
    let mut offset = part.metadata().map_or(0, |m| m.len());
    if offset > a.size {
        ensure!(
            approve(
                "Recommencer ce transfert ?",
                &format!(
                    "Le fichier partiel dépasse la taille prévue. Remplacer uniquement le transfert incomplet ?\n{}",
                    part.display()
                )
            ),
            "Le transfert partiel est trop grand. Fichier conservé."
        );
        policy::regular(&part)?;
        fs::remove_file(&part)?;
        offset = 0;
    }
    space(platform::free_space(dir)?, a.size - offset, 0)?;
    transfer(client, url, &part, a, token, &progress).await?;
    if let Err(e) = verify(part.clone(), a, token.clone(), progress).await {
        if !token.is_cancelled()
            && part.metadata().is_ok_and(|m| m.len() == a.size)
            && e.is::<model::Damaged>()
        {
            // Seul le fichier temporaire de notre téléchargement corrompu est écarté.
            fs::remove_file(&part)?;
        }
        return Err(e);
    }
    ensure!(!token.is_cancelled(), "Opération arrêtée.");
    if let Some(old) = previous {
        use windows_sys::Win32::Storage::FileSystem::{
            MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
        };
        policy::regular(&dest)?;
        policy::regular(&part)?;
        let current = fs::metadata(&dest)?;
        ensure!(
            (current.len(), current.modified()?) == old,
            "Le modèle d’origine a changé. Relancez le contrôle pour préserver les deux fichiers."
        );
        if unsafe {
            MoveFileExW(
                platform::wide(&part).as_ptr(),
                platform::wide(&dest).as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        } == 0
        {
            return Err(std::io::Error::last_os_error())
                .context("Le modèle est en cours d’utilisation. Fermez le programme et reprenez.");
        }
    } else {
        policy::publish(&part, &dest)?;
    }
    Ok(dest)
}
#[cfg(test)]
async fn load(
    client: &Client,
    url: &str,
    dir: &Path,
    a: Asset,
    token: &CancellationToken,
    progress: Progress,
) -> Result<PathBuf> {
    load_with_repair(client, url, dir, a, token, progress, |_, _| false).await
}
pub async fn acquire(
    dir: &Path,
    a: Asset,
    cancel: &CancellationToken,
    progress: Progress,
) -> Result<PathBuf> {
    ensure!(
        host_allowed(&url::Url::parse(a.url)?),
        "Adresse du modèle interdite."
    );
    crate::owned::owner(dir.parent().context("Installation non reconnue")?)?;
    ensure!(
        dir.file_name().is_some_and(|s| s == "modeles"),
        "Dossier des modèles incorrect."
    );
    load_with_repair(
        &client()?,
        a.url,
        dir,
        a,
        cancel,
        progress,
        crate::desktop::ask_native,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{io::AsyncReadExt, net::TcpListener};
    const DATA: Asset = Asset {
        name: "essai.gguf",
        size: 3,
        sha: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        url: "",
    };
    async fn serve(
        responses: Vec<&'static str>,
    ) -> Result<(String, tokio::task::JoinHandle<Vec<String>>)> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let url = format!("http://{}/poids", listener.local_addr()?);
        let handle = tokio::spawn(async move {
            let mut queries = vec![];
            for response in responses {
                let (mut client, _) = listener.accept().await.unwrap();
                let mut req = vec![0; 4096];
                let n = client.read(&mut req).await.unwrap();
                queries.push(String::from_utf8_lossy(&req[..n]).to_ascii_lowercase());
                let _ = client.write_all(response.as_bytes()).await;
            }
            queries
        });
        Ok((url, handle))
    }
    const OK: &str = "HTTP/1.1 200 OK\r\nContent-Length: 3\r\nConnection: close\r\n\r\nabc";
    const RANGE: &str = "HTTP/1.1 206 Partial Content\r\nContent-Length: 2\r\nContent-Range: bytes 1-2/3\r\nConnection: close\r\n\r\nbc";
    const UNAUTH: &str = "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
    const SHORT: &str = "HTTP/1.1 200 OK\r\nContent-Length: 3\r\nConnection: close\r\n\r\na";
    const BAD: &str = "HTTP/1.1 200 OK\r\nContent-Length: 3\r\nConnection: close\r\n\r\nbad";
    fn progress() -> Progress {
        Arc::new(|_, _, _, _| {})
    }
    fn local() -> Client {
        Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(3))
            .build()
            .unwrap()
    }

    #[test]
    fn espace_limites_reprise_extraction_et_reserve() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path();
        let (dest, part) = paths(dir, DATA)?;
        for offset in 0..=DATA.size + 1 {
            fs::write(&part, &b"abcd"[..offset as usize])?;
            // Un partiel trop long ne donne aucun crédit d'espace.
            let left = DATA.size.checked_sub(offset).unwrap_or(DATA.size);
            assert_eq!(remaining(dir, DATA)?, left);
            for unpacked in [0, 250_000_000] {
                let need = RESERVE + left + unpacked;
                assert!(space(need - 1, left, unpacked).is_err());
                space(need, left, unpacked)?;
                space(need + 1, left, unpacked)?;
            }
        }
        assert!(space(u64::MAX - 1, u64::MAX, 1).is_err());
        assert!(space(u64::MAX - 1, u64::MAX - RESERVE + 1, 0).is_err());
        assert!(!dest.exists());
        assert_eq!(fs::read(part)?, b"abcd");
        Ok(())
    }

    #[tokio::test]
    async fn espace_insuffisant_refuse_avant_connexion_et_ecriture() -> Result<()> {
        // Je grossis seulement la taille déclarée pour ne jamais remplir le disque.
        let asset = Asset {
            size: u64::MAX,
            ..DATA
        };
        let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
        listener.set_nonblocking(true)?;
        let url = format!("http://{}/poids", listener.local_addr()?);
        for resume in [false, true] {
            let tmp = tempfile::tempdir()?;
            let dir = tmp.path();
            let (dest, part) = paths(dir, asset)?;
            if resume {
                fs::write(&part, b"ab")?;
            }
            let error = load(
                &local(),
                &url,
                dir,
                asset,
                &CancellationToken::new(),
                Arc::new(|_, _, _, _| panic!("Transfert commencé malgré le manque d'espace")),
            )
            .await
            .unwrap_err();
            assert!(error.to_string().contains("Espace insuffisant"), "{error}");
            assert_eq!(
                listener.accept().unwrap_err().kind(),
                std::io::ErrorKind::WouldBlock
            );
            assert!(!dest.exists());
            assert_eq!(fs::read_dir(dir)?.count(), usize::from(resume));
            if resume {
                assert_eq!(fs::read(&part)?, b"ab");
            }
        }
        Ok(())
    }

    #[tokio::test]
    async fn espace_recontrole_avant_troncature_si_reprise_ignoree() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let asset = Asset {
            size: u64::MAX,
            ..DATA
        };
        let (dest, part) = paths(tmp.path(), asset)?;
        fs::write(&part, b"ab")?;
        // Le serveur répond 200 sans taille annoncée au lieu de reprendre à l'octet 2.
        let (url, server) = serve(vec!["HTTP/1.1 200 OK\r\nConnection: close\r\n\r\nabc"]).await?;
        let error = transfer(
            &local(),
            &url,
            &part,
            asset,
            &CancellationToken::new(),
            &progress(),
        )
        .await
        .unwrap_err();
        assert!(error.to_string().contains("Espace insuffisant"), "{error}");
        assert!(server.await?[0].contains("range: bytes=2-"));
        assert_eq!(fs::read(&part)?, b"ab");
        assert!(!dest.exists());
        Ok(())
    }

    #[tokio::test]
    async fn reprendre_plage_ou_recommencer() -> Result<()> {
        for expected in [RANGE, OK] {
            let tmp = tempfile::tempdir()?;
            let dir = tmp.path();
            let (dest, part) = paths(dir, DATA)?;
            let c = CancellationToken::new();
            let cl = local();
            fs::write(&part, b"a")?;
            assert_eq!(remaining(dir, DATA)?, 2);
            let (url, joined) = serve(vec![UNAUTH, expected]).await?;
            load(&cl, &url, dir, DATA, &c, progress()).await?;
            assert!(joined.await?.iter().all(|q| q.contains("range: bytes=1-")));
            assert_eq!(fs::read(&dest)?, b"abc");
            assert!(!part.exists());
            assert_eq!(
                load(&cl, "http://127.0.0.1:1", dir, DATA, &c, progress()).await?,
                dest
            );
            assert_eq!(fs::read_dir(dir)?.count(), 1)
        }
        Ok(())
    }
    #[tokio::test]
    async fn couper_et_reprendre() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path();
        let (dest, part) = paths(dir, DATA)?;
        let c = CancellationToken::new();
        let cl = local();
        let (url, joined) = serve(vec![SHORT]).await?;
        assert!(load(&cl, &url, dir, DATA, &c, progress()).await.is_err());
        joined.await?;
        assert!(!dest.exists());
        let offset = fs::metadata(&part)?.len();
        assert!(offset <= 1);
        let (url, joined) = serve(vec![if offset == 1 { RANGE } else { OK }]).await?;
        load(&cl, &url, dir, DATA, &c, progress()).await?;
        joined.await?;
        assert_eq!(fs::read(&dest)?, b"abc");
        Ok(())
    }
    #[tokio::test]
    async fn poids_corrompu_et_annulation() -> Result<()> {
        let d = tempfile::tempdir()?;
        let dir = d.path();
        let (dest, part) = paths(dir, DATA)?;
        let c = CancellationToken::new();
        let cl = local();
        let (url, joined) = serve(vec![BAD]).await?;
        assert!(load(&cl, &url, dir, DATA, &c, progress()).await.is_err());
        joined.await?;
        assert!(!dest.exists() && !part.exists());
        fs::write(&part, b"abc")?;
        c.cancel();
        assert!(load(&cl, &url, dir, DATA, &c, progress()).await.is_err());
        assert_eq!(fs::read(&part)?, b"abc");
        assert!(!dest.exists());
        load(&cl, &url, dir, DATA, &CancellationToken::new(), progress()).await?;
        assert_eq!(fs::read(&dest)?, b"abc");
        Ok(())
    }
    #[tokio::test]
    async fn reparation_explicite_atomique_et_transferable() -> Result<()> {
        let d = tempfile::tempdir()?;
        let dir = d.path();
        let (dest, part) = paths(dir, DATA)?;
        let c = CancellationToken::new();
        let cl = local();
        fs::write(&dest, b"xyz")?;
        assert!(
            load(&cl, "http://127.0.0.1:1", dir, DATA, &c, progress())
                .await
                .is_err()
        );
        assert_eq!(fs::read(&dest)?, b"xyz");
        assert!(!part.exists());
        let (url, bad) = serve(vec![BAD]).await?;
        assert!(
            load_with_repair(&cl, &url, dir, DATA, &c, progress(), |_, _| true)
                .await
                .is_err()
        );
        bad.await?;
        assert_eq!(fs::read(&dest)?, b"xyz");
        assert!(!part.exists());
        let (url, good) = serve(vec![RANGE]).await?;
        fs::write(&part, b"a")?;
        let installed = load_with_repair(&cl, &url, dir, DATA, &c, progress(), |_, _| true).await?;
        assert_eq!(good.await?.len(), 1);
        assert_eq!(fs::read(&installed)?, b"abc");
        assert!(!part.exists());
        assert_eq!(fs::read_dir(dir)?.count(), 1);
        load_with_repair(&cl, &url, dir, DATA, &c, progress(), |_, _| {
            panic!("Réparation d'un fichier valide")
        })
        .await?;
        Ok(())
    }
    #[test]
    fn refuser_debordement_et_hote_inconnu() {
        assert!(space(RESERVE + 57, 40, 18).is_err());
        assert!(space(RESERVE + 58, 40, 18).is_ok());
        let mut h = header::HeaderMap::new();
        h.insert(header::CONTENT_RANGE, "bytes 0-2/3".parse().unwrap());
        assert!(check_range(StatusCode::PARTIAL_CONTENT, &h, 1, 3).is_err());
        for url in [
            "https://huggingface.co.exemple.org/a",
            "http://huggingface.co/",
            "https://bad@huggingface.co/a",
            "https://127.0.0.1/",
        ] {
            assert!(!host_allowed(&url.parse().unwrap()))
        }
        assert!(host_allowed(
            &"https://cas-bridge.xethub.hf.co/x".parse().unwrap()
        ));
    }
}
