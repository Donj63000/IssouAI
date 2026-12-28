//! Les greffons tournent sur le fil des éditeurs et ne publient aucun port réseau.
//! Chaque aperçu possède son propre ticket, à usage unique et lié à la sélection.
use crate::{platform, policy, storage::valid_id};
use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio_util::sync::CancellationToken;

// Une réponse ancienne ou illisible ne prouve jamais l'absence de mutation.
#[derive(Debug)]
pub(super) enum Phase {
    Before,
    Apply,
}

impl std::fmt::Display for Phase {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Before => {
                "Opération refusée avant exécution. Aucune modification envoyée à la scène"
            }
            Self::Apply => {
                "Erreur pendant l’opération. Des changements sont possibles. Vérifie la scène"
            }
        })
    }
}

#[derive(Clone, Deserialize)]
pub struct Session {
    pub id: String,
    pub name: String,
    pub version: String,
    pub project: String,
    pub capabilities: Vec<String>,
    token: String,
    time: u64,
    protocol: u8,
    #[serde(skip)]
    pub dir: PathBuf,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub fn hash(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit())
}
impl Session {
    pub(super) fn same_editor(&self, other: &Self) -> bool {
        self.id == other.id
            && self.project == other.project
            && self.token == other.token
            && self.name == other.name
            && self.version == other.version
    }
    pub fn open(root: &Path, id: &str) -> Result<Self> {
        ensure!(valid_id(id), "Séance inconnue.");
        let dir = policy::safe_join(root, &format!("Passerelles/{id}"))?;
        let data = policy::bounded(&dir.join("session.json"), 16_000)
            .context("La connexion à l’éditeur est fermée.")?;
        let mut s: Self = serde_json::from_slice(&data)?;
        ensure!(
            s.id == id
                && s.protocol == 1
                && hash(&s.token)
                && matches!(s.name.as_str(), "Blender" | "Unreal"),
            "Connecteur incompatible."
        );
        ensure!(
            s.time.abs_diff(now()) <= 12,
            "L’éditeur ne répond plus. Vérifie que le projet est ouvert et réactualise la liste."
        );
        ensure!(
            s.project.len() < 1024 && s.version.len() < 130 && s.capabilities.len() <= 40,
            "Métadonnées 3D incorrectes."
        );
        s.dir = dir;
        Ok(s)
    }
    pub fn public(&self) -> Value {
        json!({"id":self.id,"name":self.name,"version":self.version,"project":self.project,"capabilities":self.capabilities})
    }
    pub fn list(root: &Path) -> Vec<Value> {
        let Ok(dir) = policy::safe_join(root, "Passerelles") else {
            return vec![];
        };
        let Ok(items) = fs::read_dir(dir) else {
            return vec![];
        };
        items
            .flatten()
            .filter_map(|f| Self::open(root, &f.file_name().to_string_lossy()).ok())
            .map(|s| s.public())
            .take(24)
            .collect()
    }
    pub async fn call(&self, op: &str, data: Value, cancel: &CancellationToken) -> Result<Value> {
        self.request(op, data, &platform::id(), cancel).await
    }
    pub async fn request(
        &self,
        op: &str,
        data: Value,
        key: &str,
        cancel: &CancellationToken,
    ) -> Result<Value> {
        let timeout = Duration::from_secs(if op == "apply" { 125 } else { 15 });
        self.exchange(op, data, key, cancel, timeout).await
    }

    async fn exchange(
        &self,
        op: &str,
        data: Value,
        key: &str,
        cancel: &CancellationToken,
        timeout: Duration,
    ) -> Result<Value> {
        let applying = op == "apply";
        let (ask, reply) = self
            .publish(op, data, key, cancel, timeout.as_secs())
            .context(Phase::Before)?;
        let start = Instant::now();
        loop {
            if reply.exists() {
                let bytes = policy::bounded(&reply, 1_000_000)?;
                let _ = fs::remove_file(&reply);
                let mut v: Value = serde_json::from_slice(&bytes)?;
                ensure!(
                    v["id"] == key && v["session"] == self.id,
                    "Réponse d’une autre séance."
                );
                if applying && v["ok"] == false {
                    let error = anyhow::anyhow!(
                        "{}",
                        v["error"].as_str().unwrap_or("Erreur de l’éditeur.")
                    );
                    return match v["phase"].as_str() {
                        Some("before") => Err(error.context(Phase::Before)),
                        Some("apply") => Err(error.context(Phase::Apply)),
                        _ => Err(error),
                    };
                }
                ensure!(
                    v["ok"] == true,
                    "{}",
                    v["error"]
                        .as_str()
                        .unwrap_or("L’éditeur a refusé la commande.")
                );
                return Ok(v["data"].take());
            }
            if cancel.is_cancelled() && (!applying || fs::remove_file(&ask).is_ok()) {
                let _ = fs::remove_file(&ask);
                return Err(
                    anyhow::anyhow!("Demande retirée avant exécution.").context(Phase::Before)
                );
            }
            if start.elapsed() > timeout {
                let withdrawn = fs::remove_file(&ask).is_ok();
                if applying && !withdrawn {
                    bail!(
                        "Réponse perdue après transmission. Vérifie l’état du projet avant de relancer."
                    )
                }
                return Err(
                    anyhow::anyhow!("Délai dépassé. Rouvre la connexion dans l’éditeur.")
                        .context(Phase::Before),
                );
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    fn publish(
        &self,
        op: &str,
        mut data: Value,
        key: &str,
        cancel: &CancellationToken,
        timeout: u64,
    ) -> Result<(PathBuf, PathBuf)> {
        ensure!(
            valid_id(key)
                && matches!(op, "inspect" | "preview" | "apply" | "cancel" | "close")
                && data.is_object(),
            "Commande incorrecte."
        );
        ensure!(!cancel.is_cancelled(), "Opération annulée.");
        let ask = policy::safe_join(&self.dir, &format!("{key}.ask"))?;
        let reply = policy::safe_join(&self.dir, &format!("{key}.reply"))?;
        ensure!(!reply.exists(), "Identifiant d’échange déjà utilisé.");
        data["id"] = json!(key);
        data["op"] = json!(op);
        data["session"] = json!(self.id);
        data["token"] = json!(self.token);
        data["protocol"] = json!(1);
        data["expires"] = json!(now() + timeout);
        policy::atomic_new(&ask, &serde_json::to_vec(&data)?)?;
        Ok((ask, reply))
    }
}

pub struct Glb {
    pub name: String,
    pub bytes: Vec<u8>,
    pub sha: String,
}
impl Glb {
    pub fn open(path: &Path) -> Result<Self> {
        use sha2::{Digest, Sha256};
        ensure!(
            path.extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("glb")),
            "Choisis un fichier GLB autonome."
        );
        let bytes = policy::bounded(path, 80_000_000)?;
        check_glb(&bytes)?;
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        ensure!(policy::leaf(&name), "Nom du GLB non valide.");
        Ok(Self {
            name,
            sha: format!("{:x}", Sha256::digest(&bytes)),
            bytes,
        })
    }
}

// Je refuse les ressources externes, les longueurs ambiguës et les références distantes,
// y compris celles présentes dans des extensions.
pub fn check_glb(data: &[u8]) -> Result<()> {
    fn number(bytes: &[u8], start: usize) -> usize {
        u32::from_le_bytes(bytes[start..start + 4].try_into().unwrap()) as usize
    }
    fn reference(v: &Value) -> bool {
        match v {
            Value::Object(o) => o
                .iter()
                .any(|(k, v)| k.eq_ignore_ascii_case("uri") || reference(v)),
            Value::Array(a) => a.iter().any(reference),
            _ => false,
        }
    }
    ensure!(
        (24..=80_000_000).contains(&data.len())
            && &data[0..4] == b"glTF"
            && number(data, 4) == 2
            && number(data, 8) == data.len(),
        "En-tête GLB 2.0 incorrect."
    );
    let n = number(data, 12);
    ensure!(
        n % 4 == 0 && n <= 8_000_000 && 20 + n <= data.len() && &data[16..20] == b"JSON",
        "Description GLB trop grande ou invalide."
    );
    let doc: Value = serde_json::from_slice(&data[20..20 + n])?;
    ensure!(
        doc["asset"]["version"] == "2.0" && !reference(&doc),
        "Le GLB doit être autonome, sans aucune ressource externe."
    );
    let pos = 20 + n;
    if pos == data.len() {
        ensure!(
            doc["buffers"].as_array().is_none_or(|a| a.is_empty()),
            "Données binaires absentes."
        );
    } else {
        ensure!(
            pos + 8 <= data.len() && &data[pos + 4..pos + 8] == b"BIN\0",
            "Bloc binaire absent."
        );
        let size = number(data, pos);
        ensure!(
            size % 4 == 0 && pos + 8 + size == data.len(),
            "Bloc binaire tronqué."
        );
        let buffers = doc["buffers"]
            .as_array()
            .context("Données binaires non déclarées")?;
        ensure!(
            buffers.len() == 1
                && buffers[0]["byteLength"]
                    .as_u64()
                    .is_some_and(|b| (size as u64).checked_sub(b).is_some_and(|n| n < 4)),
            "Longueur binaire incohérente."
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn glb(body: &str) -> Vec<u8> {
        let mut bytes = b"glTF\x02\0\0\0\0\0\0\0\0\0\0\0JSON".to_vec();
        bytes.extend_from_slice(body.as_bytes());
        while bytes.len() % 4 != 0 {
            bytes.push(b' ')
        }
        let n = bytes.len() as u32;
        bytes[8..12].copy_from_slice(&n.to_le_bytes());
        bytes[12..16].copy_from_slice(&(n - 20).to_le_bytes());
        bytes
    }
    #[test]
    fn glb_autonome_seulement() {
        let mut good = glb(r#"{"asset":{"version":"2.0"},"scenes":[{}]}"#);
        check_glb(&good).unwrap();
        assert!(
            check_glb(&glb(
                r#"{"asset":{"version":"2.0"},"images":[{"uri":"../confidentiel.png"}]}"#
            ))
            .is_err()
        );
        assert!(
            check_glb(&glb(
                r#"{"asset":{"version":"2.0"},"extensions":{"nom":{"uri":"https://exemple.fr/"}}}"#
            ))
            .is_err()
        );
        for i in 0..good.len() {
            assert!(check_glb(&good[..i]).is_err());
        }
        good[12..16].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(check_glb(&good).is_err());
    }
    pub fn session(root: &Path) -> Session {
        let id = platform::id();
        let dir = policy::checked_dir(root, &format!("Passerelles/{id}")).unwrap();
        let data = json!({"name":"Blender","version":"5.3","id":id,"token":platform::secret(),"capabilities":["box","move"],"project":"Test","time":now(),"protocol":1});
        policy::atomic_new(&dir.join("session.json"), data.to_string().as_bytes()).unwrap();
        Session::open(root, &id).unwrap()
    }

    #[tokio::test]
    async fn refus_erreur_et_reponse_perdue_apres_transmission() -> Result<()> {
        use crate::{
            connectors::{editor_result, finish_editor},
            model::Model,
            storage::{Mode, Turn},
        };
        let tmp = tempfile::tempdir()?;
        let cancel = CancellationToken::new();
        for editor in ["Blender", "Unreal"] {
            let mut session = session(tmp.path());
            session.name = editor.to_owned();
            for (phase, message) in [
                (Some("before"), "refusée avant exécution"),
                (Some("apply"), "Erreur pendant"),
                (Some("legacy"), "non confirmée"),
                (None, "perdue"),
            ] {
                let key = platform::id();
                let ask = session.dir.join(format!("{key}.ask"));
                let simulate = async {
                    while !ask.exists() {
                        tokio::time::sleep(Duration::from_millis(5)).await;
                    }
                    fs::remove_file(&ask)?;
                    if let Some(phase) = phase {
                        let reply = json!({"id":key,"session":session.id,"ok":false,
                            "phase":phase,"error":"Diagnostic de l’éditeur"});
                        policy::atomic_new(
                            &ask.with_extension("reply"),
                            &serde_json::to_vec(&reply)?,
                        )?;
                    }
                    Ok::<_, anyhow::Error>(())
                };
                let request = session.exchange(
                    "apply",
                    json!({}),
                    &key,
                    &cancel,
                    Duration::from_millis(350),
                );
                let (result, sent) = tokio::time::timeout(Duration::from_secs(5), async {
                    tokio::join!(request, simulate)
                })
                .await?;
                sent?;
                let mut t = Turn::new(String::new(), "Déplace".into(), Mode::Dev, Model::Small);
                t.extra = json!({"scene":true});
                t.checkpoint.editor_pending = true;
                assert!(editor_result(&mut t, result).is_err());
                finish_editor(&mut t);
                assert!(t.info.contains(message), "{}", t.info);
                let uncertain = matches!(phase, None | Some("legacy"));
                assert_eq!(t.checkpoint.editor_pending, uncertain);
                assert_eq!(t.info.contains("Diagnostic de l’éditeur"), !uncertain);
                assert!(!t.can_resume());
                assert!(!ask.exists());
            }
        }
        Ok(())
    }

    #[tokio::test]
    async fn gm_selection_modifiee_deux_lectures_sans_ticket() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let sess = session(tmp.path());
        let cancel = CancellationToken::new();
        let editor = async {
            for name in ["ObjetPrive1", "ObjetPrive2"] {
                let path = loop {
                    if let Some(req) = fs::read_dir(&sess.dir)?
                        .flatten()
                        .find(|f| f.path().extension().is_some_and(|s| s == "ask"))
                    {
                        break req.path();
                    }
                    tokio::time::sleep(Duration::from_millis(10)).await;
                };
                let request: Value = serde_json::from_slice(&fs::read(&path)?)?;
                assert_eq!(request["op"], "inspect");
                fs::remove_file(&path)?;
                let data = json!({"ok":true,"id":request["id"],"session":sess.id,
                    "data":{"project":"Test","revision":"a".repeat(64),"selection":[{"name":name}]}});
                policy::atomic_new(&path.with_extension("reply"), &serde_json::to_vec(&data)?)?;
            }
            Ok::<_, anyhow::Error>(())
        };
        let (report, ()) = tokio::time::timeout(Duration::from_secs(5), async {
            tokio::try_join!(crate::gm_inspect::connectors(tmp.path(), &cancel), editor)
        })
        .await??;
        assert_eq!(report["sessions"][0]["selected"], 1);
        assert_eq!(report["sessions"][0]["stable"], false);
        assert!(
            !report.to_string().contains("ObjetPrive") && !report.to_string().contains(&sess.token)
        );
        Ok(())
    }
    #[tokio::test]
    async fn filtre_session_perimee_et_reponse_incorrecte() {
        let tmp = tempfile::tempdir().unwrap();
        let sess = session(tmp.path());
        let meta = Session::list(tmp.path());
        assert_eq!(meta.len(), 1);
        assert!(!meta[0].to_string().contains(&sess.token));
        let key = platform::id();
        let q = sess.dir.join(format!("{key}.ask"));
        let r = sess.dir.join(format!("{key}.reply"));
        let cancel = CancellationToken::new();
        let mauvais = async {
            while !q.exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            let data: Value = serde_json::from_slice(&fs::read(q).unwrap()).unwrap();
            assert_eq!(data["token"], sess.token);
            policy::atomic_new(
                &r,
                json!({"id":key,"session":"autre","ok":true})
                    .to_string()
                    .as_bytes(),
            )
            .unwrap();
        };
        let request = sess.request("inspect", json!({}), &key, &cancel);
        let (res, _) = tokio::join!(request, mauvais);
        assert!(res.is_err());
        cancel.cancel();
        assert!(sess.call("apply", json!({}), &cancel).await.is_err());
        let path = sess.dir.join("session.json");
        let mut data: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        data["time"] = json!(now() - 16);
        fs::write(&path, data.to_string()).unwrap();
        assert!(Session::list(tmp.path()).is_empty());
        data["time"] = json!(now());
        data["protocol"] = json!(9);
        fs::write(path, data.to_string()).unwrap();
        assert!(Session::list(tmp.path()).is_empty());
        assert!(Session::open(tmp.path(), "../extérieur").is_err());
    }
}
