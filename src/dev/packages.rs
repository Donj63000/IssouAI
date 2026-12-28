//! Dépendances facultatives. Je limite l'installation à des wheels Python pures, sans compilation ni exécution de pip.
use super::*;
use crate::{
    agent::{Agent, Brain},
    storage::Artifact,
};
use anyhow::bail;
use futures_util::StreamExt;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::time::Duration;
use url::Url;

pub fn names(list: &Value) -> Result<Vec<String>> {
    ensure!(list.is_array(), "Liste des dépendances Python incorrecte.");
    let mut names = vec![];
    for p in list.as_array().into_iter().flatten() {
        let n = p.as_str().unwrap_or("").trim().to_ascii_lowercase();
        ensure!(
            (1..=50).contains(&n.len())
                && n.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
                && n.as_bytes()[0].is_ascii_alphanumeric(),
            "Nom de bibliothèque externe refusé."
        );
        if !names.contains(&n) {
            names.push(n)
        }
    }
    ensure!(names.len() <= 6, "Trop de dépendances externes.");
    Ok(names)
}
async fn fetch(
    client: &reqwest::Client,
    url: Url,
    max: usize,
    cancel: &CancellationToken,
) -> Result<Vec<u8>> {
    ensure!(
        url.scheme() == "https"
            && matches!(url.host_str(), Some("files.pythonhosted.org" | "pypi.org"))
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none(),
        "Dépôt Python inconnu."
    );
    let res = tokio::select! {_=cancel.cancelled()=>bail!("Téléchargement annulé."),r=client.get(url).send()=>r?};
    ensure!(
        res.status() == 200,
        "Le dépôt PyPI ne fournit pas ce paquet."
    );
    let mut stream = res.bytes_stream();
    let mut data = Vec::new();
    loop {
        let item = tokio::select! {_=cancel.cancelled()=>bail!("Téléchargement annulé."),v=stream.next()=>v};
        let Some(item) = item else { break };
        let chunk = item?;
        ensure!(
            data.len() + chunk.len() <= max,
            "Bibliothèque trop volumineuse."
        );
        data.extend_from_slice(&chunk);
    }
    Ok(data)
}
fn choose(urls: &Value) -> Result<(&str, &str, &str)> {
    for f in urls.as_array().into_iter().flatten() {
        let Some(name) = f["filename"].as_str() else {
            continue;
        };
        if name.ends_with("py3-none-any.whl")
            && policy::leaf(name)
            && f["yanked"] == false
            && f["size"].as_u64().unwrap_or(u64::MAX) <= 8_000_000
        {
            let sha = f["digests"]["sha256"]
                .as_str()
                .context("Empreinte PyPI absente")?;
            let url = f["url"].as_str().context("URL PyPI absente")?;
            ensure!(
                sha.len() == 64
                    && sha.bytes().all(|c| c.is_ascii_hexdigit())
                    && url.starts_with("https://files.pythonhosted.org/packages/")
                    && url.ends_with(name),
                "Référence PyPI incorrecte."
            );
            return Ok((name, sha, url));
        }
    }
    bail!("Aucune distribution Python pure compatible de moins de 8 Mo.")
}
pub async fn acquire<B: Brain>(
    agent: &mut Agent<'_, B>,
    names: &[String],
) -> Result<Vec<Artifact>> {
    acquire_matching(agent, names, &BTreeMap::new(), |_, _| true).await
}

fn endpoint(name: &str) -> Result<Url> {
    // Même un numéro de version arbitraire peut contenir un identifiant privé.
    // Je ne le copie jamais dans la requête. La sélection se fait localement
    // dans les publications effectivement renvoyées par le catalogue public.
    ensure!(
        names(&serde_json::json!([name]))?[0] == name,
        "Nom de paquet non contrôlé."
    );
    Ok(Url::parse(&format!("https://pypi.org/pypi/{name}/json"))?)
}

// Je choisis la wheel avant de la télécharger. Une limite de version ne
// doit jamais devenir implicitement une demande de la dernière publication.
fn distribution<'a>(
    meta: &'a Value,
    name: &str,
    pin: Option<&String>,
    accept: impl Fn(&str, &str) -> bool,
) -> Result<(&'a str, &'a str, &'a str)> {
    let version = meta["info"]["version"]
        .as_str()
        .context("Version PyPI manquante.")?;
    if let Some(v) = pin {
        ensure!(accept(name, v), "La version imposée est incompatible.");
        if v != version {
            return choose(&meta["releases"][v.as_str()])
                .context("La publication exacte demandée est absente ou incompatible.");
        }
    }
    if accept(name, version) {
        return choose(&meta["urls"]);
    }
    if pin.is_none()
        && let Some(releases) = meta["releases"].as_object()
    {
        let mut choices = Vec::new();
        for (v, items) in releases {
            if !accept(name, v) {
                continue;
            }
            let Ok(key) = v
                .split('.')
                .map(str::parse::<u64>)
                .collect::<std::result::Result<Vec<_>, _>>()
            else {
                continue;
            };
            if let Ok(item) = choose(items) {
                choices.push((key, item))
            }
        }
        if let Some((_, item)) = choices.into_iter().max_by(|a, b| a.0.cmp(&b.0)) {
            return Ok(item);
        }
    }
    bail!("Aucune distribution Python pure de moins de 8 Mo ne respecte les versions demandées.")
}

// Le nom d'un module du projet peut être confidentiel. Seuls ces noms
// publics fixes sont éligibles à une recherche sans accord supplémentaire.
fn automatic(project: &str, names: &[String]) -> bool {
    !project.is_empty()
        && names.iter().all(|n| {
            matches!(
                n.as_str(),
                "requests"
                    | "urllib3"
                    | "charset-normalizer"
                    | "certifi"
                    | "idna"
                    | "packaging"
                    | "click"
                    | "tomli"
                    | "six"
                    | "python-dateutil"
                    | "tabulate"
                    | "colorama"
                    | "pytz"
            )
        })
}

pub(crate) async fn acquire_matching<B: Brain>(
    agent: &mut Agent<'_, B>,
    requested: &[String],
    pins: &BTreeMap<String, String>,
    accept: impl Fn(&str, &str) -> bool + Sync + Send,
) -> Result<Vec<Artifact>> {
    let checked = names(&serde_json::to_value(requested)?)?;
    ensure!(checked == requested, "Liste de bibliothèques ambiguë.");
    let names = checked.as_slice();
    if names.is_empty() {
        return Ok(vec![]);
    }
    ensure!(
        crate::search::web_allowed(true, &agent.turn.input),
        "La demande exclut le téléchargement de paquets."
    );
    let mut labels = Vec::new();
    for n in names {
        labels.push(if let Some(version) = pins.get(n) {
            format!("{n}=={version}")
        } else {
            n.clone()
        });
    }
    let local = automatic(&agent.turn.checkpoint.project, names);
    ensure!(
        crate::platform::free_space(agent.root)? > 500_000_000 + names.len() as u64 * 40_000_000,
        "Espace disque insuffisant pour les bibliothèques."
    );
    if !local {
        let attempt = agent.turn.activity.last().map(|a| a.attempt).unwrap_or(1);
        agent.activity(
            "Développeur",
            "waiting",
            attempt,
            "Accord requis avant de contacter PyPI",
        )?;
        let approved=agent.bridge.request(&agent.turn.id,"packages","Bibliothèques Python externes",
        &format!("Autoriser les paquets {} depuis pypi.org et files.pythonhosted.org pour ce projet ? Les noms seront transmis au catalogue. Seules les distributions Python pures avec empreinte seront utilisées. Le programme restera isolé.",labels.join(", ")),Value::Null,agent.cancel).await?;
        let approved = approved.as_deref() == Some("ok");
        agent.activity(
            "Développeur",
            "work",
            attempt,
            if approved {
                "Accord reçu pour cette liste de paquets"
            } else {
                "Dépendances refusées · adaptation hors ligne"
            },
        )?;
        ensure!(approved, "Téléchargement de dépendances refusé.");
    }
    agent.step("Contrôle des paquets PyPI autorisés")?;
    let client = reqwest::Client::builder()
        .no_proxy()
        .https_only(true)
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let folder = format!("Projets/{}/Bibliotheques", agent.turn.thread);
    let dir = policy::checked_dir(agent.root, &folder)?;
    let mut files = vec![];
    for n in names {
        let url = endpoint(n)?;
        let meta: Value =
            serde_json::from_slice(&fetch(&client, url, 5_000_000, agent.cancel).await?)?;
        let (file, sha, url) =
            distribution(&meta, n, pins.get(n), &accept).with_context(|| format!("Paquet {n}"))?;
        let path = policy::safe_join(&dir, file)?;
        if path.exists() {
            ensure!(
                model::digest(&path, agent.cancel, |_| {})? == sha,
                "Empreinte du paquet local incorrecte."
            );
        } else {
            let data = fetch(&client, Url::parse(url)?, 8_000_000, agent.cancel).await?;
            ensure!(
                format!("{:x}", Sha256::digest(&data)) == sha,
                "Échec du contrôle PyPI."
            );
            policy::atomic_new(&path, &data)?;
        }
        files.push(policy::record(
            agent.root,
            &format!("{folder}/{file}"),
            "wheel",
        )?);
        agent.step(format!("Bibliothèque vérifiée · {file}"))?;
    }
    Ok(files)
}
pub fn extract(
    root: &Path,
    scratch: &Path,
    wheels: &[Artifact],
    cancel: &CancellationToken,
) -> Result<()> {
    if wheels.is_empty() {
        return Ok(());
    }
    ensure!(wheels.len() <= 6, "Trop de bibliothèques.");
    let dir = policy::checked_dir(scratch, "packages")?;
    for f in wheels {
        ensure!(
            f.kind == "wheel" && f.name.ends_with("py3-none-any.whl"),
            "Format de bibliothèque refusé."
        );
        archive::unpack(
            File::open(policy::known_file(root, f)?)?,
            &dir,
            32_000_000,
            cancel,
            |name| {
                let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
                ![
                    "exe", "dll", "pyd", "so", "cmd", "bat", "ps1", "pth", "pyc", "com", "lnk",
                    "vbs", "js",
                ]
                .contains(&ext.as_str())
            },
        )?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn origine_des_paquets() {
        assert!(automatic("projet", &["six".into(), "requests".into()]));
        assert!(!automatic("", &["six".into()]));
        assert!(!automatic(
            "projet",
            &["requests".into(), "secret-interne".into()]
        ));
        for value in [
            json!([".."]),
            json!(["--target"]),
            json!(["https://a.com"]),
            json!(["x @ y"]),
            json!(["./a.whl"]),
        ] {
            assert!(names(&value).is_err());
        }
        assert_eq!(
            names(&json!(["Colorama", "colorama"])).unwrap(),
            vec!["colorama"]
        );
        let mut f = json!({"urls":[{"filename":"pkg-1-py3-none-any.whl","size":300,"yanked":false,"url":"https://files.pythonhosted.org/packages/xy/pkg-1-py3-none-any.whl","digests":{"sha256":"a".repeat(64)}}]});
        assert!(choose(&f["urls"]).is_ok());
        f["urls"][0]["yanked"] = json!(true);
        assert!(choose(&f["urls"]).is_err());
        f["urls"][0]["yanked"] = json!(false);
        f["urls"][0]["url"] = json!("https://ailleurs.fr/a");
        assert!(choose(&f["urls"]).is_err());
    }
    #[test]
    fn selection_avant_telechargement() -> Result<()> {
        let file = |v: &str| json!({"filename":format!("pkg-{v}-py3-none-any.whl"),"size":300,"yanked":false,"url":format!("https://files.pythonhosted.org/packages/xy/pkg-{v}-py3-none-any.whl"),"digests":{"sha256":"a".repeat(64)}});
        let data = json!({"info":{"version":"3.0"},"urls":[file("3.0")],"releases":{"2.3":[file("2.3")],"2.11":[file("2.11")]}});
        let pin = String::from("2.11");
        assert_eq!(endpoint("pkg")?.as_str(), "https://pypi.org/pypi/pkg/json");
        assert!(endpoint("../fichier").is_err());
        assert!(endpoint("pkg?secret=contenu").is_err());
        assert_eq!(
            distribution(&data, "pkg", Some(&pin), |_, _| true)?.0,
            "pkg-2.11-py3-none-any.whl"
        );
        assert!(
            distribution(&data, "pkg", Some(&"122334455667788990".into()), |_, _| {
                true
            })
            .is_err()
        );
        assert_eq!(
            distribution(&data, "pkg", None, |_, v| v.starts_with("2."))?.0,
            "pkg-2.11-py3-none-any.whl"
        );
        assert!(distribution(&data, "pkg", None, |_, _| false).is_err());
        Ok(())
    }
}
