//! Les journaux n’acceptent que des catégories connues. Les erreurs brutes,
//! chemins et noms de profils restent hors du rapport d’assistance.
use super::*;
use crate::gm::now;
use rusqlite::{Connection, TransactionBehavior, params};

fn table(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS gm_events(
        stamp INTEGER NOT NULL, op TEXT NOT NULL, status TEXT NOT NULL, ms INTEGER NOT NULL, version TEXT NOT NULL)")?;
    Ok(())
}
fn trim(db: &Connection) -> Result<()> {
    db.execute(
        "DELETE FROM gm_events WHERE stamp < ?1 OR rowid IN
        (SELECT rowid FROM gm_events ORDER BY rowid DESC LIMIT -1 OFFSET 500)",
        [now() - 7 * 86400],
    )?;
    Ok(())
}

fn export_file(
    label: &str,
    filename: &str,
    bytes: &[u8],
    cancel: &CancellationToken,
) -> Result<Value> {
    let dest = rfd::FileDialog::new()
        .set_title(label)
        .set_file_name(filename)
        .add_filter("JSON", &["json"])
        .save_file()
        .context("Export annulé.")?;
    save_export(&dest, bytes, cancel)
}

pub(super) fn save_export(
    dest: &std::path::Path,
    bytes: &[u8],
    cancel: &CancellationToken,
) -> Result<Value> {
    ensure!(
        dest.extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("json")),
        "Choisis un nom de fichier .json."
    );
    check_token(cancel)?;
    ensure!(
        !dest.exists(),
        "Ce fichier existe déjà. Choisis un nouveau nom."
    );
    policy::atomic_new(dest, bytes)?;
    ensure!(
        policy::bounded(dest, bytes.len() as u64)? == bytes,
        "Le fichier exporté a changé."
    );
    Ok(message("Fichier JSON enregistré et vérifié."))
}
fn python(root: &std::path::Path, cancel: &CancellationToken, repair: bool) -> Result<Value> {
    let package = dev::archive_path()?;
    ensure!(
        model::digest(&package, cancel, |_| {})? == dev::PYTHON_SHA,
        "Archive Python non conforme. Utilise l’installateur."
    );
    let dir = policy::safe_join(root, "Python/3.14.11")?;
    let intact = || -> Result<bool> {
        Ok(dir.is_dir()
            && policy::bounded(&dir.join(".issuance"), 128)
                .is_ok_and(|s| s == dev::PYTHON_SHA.as_bytes())
            && dev::same_runtime(&dir, &package, cancel)?)
    };
    if intact()? {
        return Ok(message("Python 3.14.11 et son archive ont été vérifiés."));
    }
    if !repair {
        return Ok(message(if dir.exists() {
            "L’archive est valide. L’interpréteur est incomplet, utilise Réparer Python."
        } else {
            "L’archive est valide. Python sera extrait au premier usage ou avec Réparer Python."
        }));
    }
    ensure!(
        desktop::ask_native(
            "Préparer Python 3.14.11 ?",
            "Restaurer l’interpréteur privé d’Issou.AI à partir de l’archive vérifiée ? Prévoir 275 Mo libres. Le dossier endommagé sera conservé à part."
        ),
        "Réparation annulée."
    );
    check_token(cancel)?;
    dev::prepare_from(root, cancel, &package, true)?;
    ensure!(
        intact()?,
        "L’interpréteur reconstruit n’a pas passé la vérification."
    );
    Ok(message("Interpréteur privé préparé et contrôlé."))
}
impl State {
    pub(super) fn record_event(&self, c: Command, status: &str, duration: Duration) -> Result<()> {
        let mut db = self.db.connect()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        table(&tx)?;
        tx.execute(
            "INSERT INTO gm_events(stamp,op,status,ms,version) VALUES(?1,?2,?3,?4,?5)",
            params![
                now(),
                c.op,
                status,
                duration.as_millis() as i64,
                env!("CARGO_PKG_VERSION")
            ],
        )?;
        trim(&tx)?;
        tx.commit()?;
        Ok(())
    }
    pub(super) fn gm_logs(&self) -> Result<Vec<Value>> {
        let db = self.db.connect()?;
        table(&db)?;
        trim(&db)?;
        let mut q = db.prepare(
            "SELECT stamp,op,status,ms,version FROM gm_events ORDER BY rowid DESC LIMIT 500",
        )?;
        let mut rows = q.query([])?;
        let mut events = vec![];
        let commands = catalog();
        while let Some(row) = rows.next()? {
            let op: String = row.get(1)?;
            let Some(c) = commands.iter().find(|c| c.op == op) else {
                continue;
            };
            let version: String = row.get(4)?;
            if version.len() > 24 || !version.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
                continue;
            }
            let status: String = row.get(2)?;
            let reason = match status.as_str() {
                "ok" => "Contrôle terminé",
                "cancelled" => "Arrêt demandé",
                "error" => match c.section {
                    "web" => "Vérifie la connexion et le quota de recherche.",
                    "memory" => "Vérifie les accès et l’état de l’index.",
                    "profiles" | "model" => {
                        "Contrôle la révision, le modèle et la mémoire disponible."
                    }
                    _ => "Consulte le diagnostic de la fonction concernée.",
                },
                _ => continue,
            };
            events.push(
                json!({"stamp":row.get::<_,i64>(0)?,"op":c.op,"label":c.label,"status":status,
                "ms":row.get::<_,i64>(3)?,"version":version,"component":c.section,"reason":reason}),
            );
        }
        Ok(events)
    }

    pub(super) async fn gm_profile(
        &self,
        op: &str,
        m: Model,
        v: &Value,
        s: Snapshot,
        cancel: &CancellationToken,
    ) -> Result<Value> {
        let rev = revision(v)?;
        ensure!(
            s.revision() == rev,
            "Profil modifié depuis l’ouverture. Actualise les réglages."
        );
        let id = v["id"].as_str().unwrap_or("");
        let share = match op {
            "export" => {
                let selected = if v.get("tuning").is_some() {
                    Share::from_input(v, m)?
                } else {
                    s.share(m, id)?
                };
                let data = serde_json::to_string_pretty(&selected)?;
                return export_file(
                    "Exporter les réglages du modèle",
                    "Profil-IssouAI.json",
                    data.as_bytes(),
                    cancel,
                );
            }
            "import" => {
                let path = rfd::FileDialog::new()
                    .set_title("Importer une copie inactive")
                    .add_filter("JSON", &["json"])
                    .pick_file()
                    .context("Import annulé.")?;
                let raw = policy::bounded(&path, 32768)?;
                let input = Share::parse(std::str::from_utf8(&raw)?, m)?;
                let ctx = if input.tuning.context == 0 {
                    "Auto".into()
                } else {
                    input.tuning.context.to_string()
                };
                ensure!(
                    desktop::ask_native(
                        "Importer les réglages ?",
                        &format!(
                            "{} · Contexte {ctx} · {} fils CPU\nCréer une copie inactive de ces réglages ? Vérifie la carte dans Modèle et contexte avant de les appliquer.",
                            m.title(),
                            input.tuning.threads
                        )
                    ),
                    "Import annulé."
                );
                Some(input)
            }
            "delete" => {
                s.share(m, id)?;
                ensure!(
                    !id.is_empty()
                        && desktop::ask_native(
                            "Retirer le profil ?",
                            &format!(
                                "Retirer ce profil du {} ? Ses valeurs seront conservées dans l’historique.",
                                m.title()
                            )
                        ),
                    "Retrait annulé."
                );
                None
            }
            "create" | "save" => Some(Share::from_input(v, m)?),
            _ => None,
        };
        check_token(cancel)?;
        let label = if op == "restore" {
            "Avant restauration"
        } else {
            "Avant modification"
        };
        let updated = self.db.gm_update(rev, label, |s| {
            check_token(cancel)?;
            s.change(op, m, v, share)
        })?;
        self.gm_send_profiles(&updated);
        Ok(self.gm_view(&updated, m))
    }

    pub(super) async fn gm_maintenance(
        &self,
        op: &str,
        m: Model,
        v: &Value,
        cancel: &CancellationToken,
        status: Status,
    ) -> Result<Value> {
        match op {
            "logs" => Ok(json!({"events":self.gm_logs()?})),
            "clearLogs" => {
                ensure!(
                    desktop::ask_native(
                        "Effacer les traces GM ?",
                        "Supprimer uniquement le journal des commandes GM de ce profil Windows ? Les conversations et profils sont conservés."
                    ),
                    "Effacement annulé."
                );
                check_token(cancel)?;
                let db = self.db.connect()?;
                table(&db)?;
                db.execute("DELETE FROM gm_events", [])?;
                self.gm.preview.lock().unwrap().take();
                ensure!(self.gm_logs()?.is_empty(), "Nouvel événement reçu.");
                Ok(message("Journal GM effacé."))
            }
            "support" => {
                let report = serde_json::to_string_pretty(
                    &json!({"format":1,"application":"Issou.AI","version":env!("CARGO_PKG_VERSION"),
                    "model":m,"available":self.model(m).present(),"events":self.gm_logs()?}),
                )?;
                let token = platform::id();
                *self.gm.preview.lock().unwrap() = Some((token.clone(), report.clone()));
                Ok(json!({"report":report,"token":token}))
            }
            "exportSupport" => {
                let token = field(v, "token")?;
                let preview = self
                    .gm
                    .preview
                    .lock()
                    .unwrap()
                    .clone()
                    .filter(|(k, _)| k == token)
                    .context("Actualise l’aperçu du rapport.")?;
                export_file(
                    "Exporter le diagnostic affiché",
                    if serde_json::from_str::<Value>(&preview.1)?["type"] == "diagnostic-modele" {
                        "Diagnostic-modele-IssouAI.json"
                    } else {
                        "Assistance-IssouAI.json"
                    },
                    preview.1.as_bytes(),
                    cancel,
                )
            }
            "recover" => {
                let s = crate::gm::confirm_recovery(&mut self.db.connect()?, || {
                    !cancel.is_cancelled()
                })?;
                self.gm_send_profiles(&s);
                Ok(self.gm_view(&s, m))
            }
            "installation" => {
                let exe = model::exe_dir()?;
                let path = self.model(m);
                let token = cancel.clone();
                tokio::task::spawn_blocking(move||{
                    if let Some(root)=model::installed(&exe) {
                        crate::owned::owner(&root)?;
                        crate::owned::verify(&exe,&token)?;
                        Ok(message("Installation vérifiée, moteur et paquet Python inclus. Les poids se vérifient séparément."))
                    }else{
                        model::verify_engine(&path.engine,&token)?;
                        Ok(message("Moteur vérifié. Cette copie de développement ne possède pas de manifeste d’installation."))
                    }
                }).await?
            }
            "repairPython" | "python" => {
                let root = self.root.clone();
                let token = cancel.clone();
                let repair = op == "repairPython";
                tokio::task::spawn_blocking(move || python(&root, &token, repair)).await?
            }
            "verify" => {
                let path = self.model(m);
                let token = cancel.clone();
                tokio::task::spawn_blocking(move || {
                    path.verify(&token, |n, total| {
                        status(format!(
                            "Contrôle de {} · {} %",
                            m.title(),
                            100 * n / total.max(1)
                        ))
                    })?;
                    Ok(message(format!("{} et moteur vérifiés.", m.title())))
                })
                .await?
            }
            "repairModel" => {
                let exe = model::exe_dir()?;
                let root = model::installed(&exe)
                    .context("La réparation nécessite la version installée.")?;
                crate::owned::owner(&root)?;
                let folder = policy::safe_join(&root, "modeles")?;
                ensure!(
                    !self.diagnostic
                        && !exe.join("modele-local.txt").exists()
                        && folder.join(m.asset().name) == self.model(m).weights
                        && self.model(m).weights.is_file(),
                    "Aucun poids installé à réparer. Pour un modèle absent, utilise le téléchargement des paramètres."
                );
                ensure!(
                    !self.engine.try_lock().context("Moteur occupé.")?.loaded(),
                    "Libère d’abord le moteur."
                );
                // acquire vérifie le poids complet puis demande un accord natif
                // uniquement si l’intégrité a effectivement échoué.
                let progress: crate::download::Progress = Arc::new(move |phase, n, total, _| {
                    let label = if phase == crate::download::Phase::Check {
                        "Vérification"
                    } else {
                        "Téléchargement"
                    };
                    status(format!("{label} · {} %", 100 * n / total.max(1)));
                });
                crate::download::acquire(&folder, m.asset(), cancel, progress).await?;
                self.bridge.send(json!({"type":"models","models":self.models(),"message":"Contrôle des poids terminé."}));
                Ok(message(format!("Poids de {} vérifiés.", m.title())))
            }
            _ => bail!("Opération de maintenance inconnue."),
        }
    }
}
