//! Les demandes Windows sont des opérations fermées. Je garde les références
//! du catalogue et les versions observées séparées du texte de la demande.
use crate::{
    agent::{Agent, Brain},
    desktop,
    dev::sandbox::terminal::{self, Invocation},
    platform, search,
    workspace::Project,
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};
use tokio_util::sync::CancellationToken;

pub(super) mod prerequisites;

const BUILD_TOOLS: &str = "Microsoft.VisualStudio.2022.BuildTools";
const RUST: &str = "Rustlang.Rustup";
const NODE: &str = "OpenJS.NodeJS.LTS";
const CATALOG: &[(&str, &[&str])] = &[
    ("Git.Git", &["git"]),
    ("Kitware.CMake", &["cmake"]),
    ("Ninja-build.Ninja", &["ninja"]),
    (RUST, &["rustup", "rust", "cargo"]),
    (NODE, &["node", "nodejs", "npm"]),
    (BUILD_TOOLS, &["msvc", "buildtools"]),
    ("Microsoft.VisualStudioCode", &["vscode"]),
    ("Python.Python.3.14", &["python", "python3"]),
    ("Microsoft.DotNet.SDK.10", &["dotnet"]),
];
const ABSENT: u32 = 0x8a150014;

fn valid_version(v: &str) -> bool {
    !v.is_empty()
        && v.len() <= 44
        && v.as_bytes()[0].is_ascii_digit()
        && v.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'+'))
}

fn requested(detail: &str, input: &str) -> Result<BTreeMap<String, String>> {
    let tokens = |text: &str| {
        text.split(|c: char| !c.is_ascii_alphanumeric())
            .map(str::to_ascii_lowercase)
            .collect::<BTreeSet<_>>()
    };
    let mut list = BTreeMap::new();
    if detail.trim().is_empty() {
        let terms = tokens(input);
        for &(name, aliases) in CATALOG {
            if aliases.iter().any(|a| terms.contains(*a)) {
                list.insert(name.to_string(), String::new());
            }
        }
    } else {
        for raw in detail.split([',', '\n']) {
            let raw = raw.trim();
            let (id, version) = raw.split_once('@').unwrap_or((raw, ""));
            let &(name, _) = CATALOG
                .iter()
                .find(|(name, aliases)| {
                    id.eq_ignore_ascii_case(name)
                        || aliases.iter().any(|alias| id.eq_ignore_ascii_case(alias))
                })
                .context("Outil hors du catalogue de développement autorisé.")?;
            ensure!(
                !raw.contains('@') || valid_version(version),
                "Version de l’outil non valide."
            );
            ensure!(
                list.insert(name.to_string(), version.to_string()).is_none(),
                "Un même outil est demandé deux fois."
            );
        }
    }
    ensure!(
        (1..=6).contains(&list.len()),
        "Indique de un à six outils du catalogue de développement."
    );
    Ok(list)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct Package {
    id: String,
    version: String,
    sha: String,
}
impl Package {
    fn key(&self) -> String {
        format!("{}@{}", self.id, self.version)
    }
}

#[derive(Debug)]
enum Query<'a> {
    Inventory,
    Source,
    List(&'a str),
    Show(&'a str, &'a str),
    Install(&'a Package),
    OpenUpdate,
}
struct Output {
    code: u32,
    text: String,
}
trait Machine: Sync {
    fn invoke(
        &self,
        query: Query<'_>,
        cancel: &CancellationToken,
    ) -> impl Future<Output = Result<Output>> + Send;
}

// Je ne transmets au terminal que des constantes et les identifiants validés.
// Les détails fournis par le modèle, chemins et filtres de matériel restent en Rust.
fn script(query: &Query<'_>) -> Result<String> {
    const DEVICES: &str = r#"$d=@(Get-CimInstance Win32_PnPSignedDriver | Where-Object { $_.DeviceID -and $_.DriverVersion -and $_.DeviceName -and $_.DeviceClass -in 'DISPLAY','NET','MEDIA','HDC','SCSIADAPTER','BLUETOOTH','CAMERA','USB','BIOMETRIC','MONITOR','PRINTER' } | Sort-Object DeviceClass,DeviceName | Select-Object -First 100 DeviceName,DeviceID,DriverVersion,DeviceClass,DriverProviderName,IsSigned); @{cpu=(Get-CimInstance Win32_Processor | Select-Object -First 1 -ExpandProperty Name); drivers=$d} | ConvertTo-Json -Compress -Depth 3"#;
    const WINGET: &str = r#"$p=Get-AppxPackage -Name Microsoft.DesktopAppInstaller; if (!$p -or $p.IsDevelopmentMode -or $p.PackageFamilyName -ne 'Microsoft.DesktopAppInstaller_8wekyb3d8bbwe' -or $p.Status -ne 'Ok') {exit 9}; $w=Join-Path $p.InstallLocation 'winget.exe';"#;
    let cmd = match query {
        Query::Inventory => DEVICES.to_string(),
        Query::OpenUpdate => bail!("Opération sans terminal."),
        _ => {
            let args = match query {
                Query::Source => "source export --name winget".to_string(),
                _ => {
                    let (op, id, version) = match query {
                        Query::List(id) => ("list", *id, ""),
                        Query::Show(id, v) => ("show", *id, *v),
                        Query::Install(pkg) => ("install", pkg.id.as_str(), pkg.version.as_str()),
                        _ => unreachable!(),
                    };
                    ensure!(
                        CATALOG.iter().any(|(name, _)| *name == id),
                        "Identifiant d’outil refusé."
                    );
                    let mut args = format!("{op} --source winget --exact --id {id}");
                    if !version.is_empty() || op == "install" {
                        ensure!(valid_version(version), "Version refusée.");
                        args.push_str(&format!(" --version {version}"));
                    }
                    if op == "install" {
                        args.push_str(" --no-upgrade --skip-dependencies");
                        if id == BUILD_TOOLS {
                            // Le programme d'installation de base seul ne fournit pas link.exe.
                            // Aucune option libre du modèle n'entre dans la sélection des composants.
                            args.push_str(" --override '--wait --passive --norestart --add Microsoft.VisualStudio.Workload.VCTools --add Microsoft.VisualStudio.Component.VC.Tools.x86.x64 --add Microsoft.VisualStudio.Component.Windows11SDK.26100'");
                        }
                    }
                    args
                }
            };
            format!("{WINGET} & $w {args} --disable-interactivity; exit $LASTEXITCODE")
        }
    };
    Ok(format!(
        r#""%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe" -NoLogo -NoProfile -NonInteractive -Command "$ErrorActionPreference='Stop'; $env:PSModulePath=$PSHOME+'\Modules'; [Console]::OutputEncoding=[Text.Encoding]::UTF8; {cmd}""#
    ))
}

struct Windows;
impl Machine for Windows {
    async fn invoke(&self, query: Query<'_>, cancel: &CancellationToken) -> Result<Output> {
        ensure!(!cancel.is_cancelled(), "Opération arrêtée.");
        if matches!(query, Query::OpenUpdate) {
            // Je ne lance ni installation de pilote ni redémarrage. Seule
            // l'interface Windows Update peut appliquer le choix de l'utilisateur.
            desktop::open_target(std::ffi::OsStr::new(
                "ms-settings:windowsupdate-optionalupdates",
            ))?;
            return Ok(Output {
                code: 0,
                text: String::new(),
            });
        }
        let directory =
            PathBuf::from(std::env::var_os("SystemRoot").context("Dossier Windows introuvable.")?)
                .join("System32");
        if let Query::Install(pkg) = &query {
            let reserve = match pkg.id.as_str() {
                BUILD_TOOLS => 8_000_000_000,
                RUST => 3_000_000_000,
                _ => 600_000_000,
            };
            ensure!(
                platform::free_space(&directory)? > reserve,
                "Espace libre insuffisant pour engager l’installation. Réserve prévue · {} Mo.",
                reserve / 1_000_000
            );
        }
        let call = Invocation {
            command: script(&query)?,
            directory,
            python: None,
            timeout: Duration::from_secs(if matches!(query, Query::Install(_)) {
                600
            } else {
                60
            }),
            elevated_scope: true,
            input: None,
            stream: Arc::new(|_| {}),
            started: None,
        };
        let stop = cancel.clone();
        let result = tokio::task::spawn_blocking(move || terminal::run(call, &stop))
            .await?
            .map_err(|_| anyhow::anyhow!("Commande Windows interrompue ou indisponible."))?;
        ensure!(!cancel.is_cancelled(), "Opération arrêtée.");
        Ok(Output {
            code: result.code,
            text: result.text,
        })
    }
}

fn installed(id: &str, out: Output) -> Result<Option<String>> {
    if out.code == ABSENT {
        return Ok(None);
    }
    ensure!(out.code == 0, "Impossible de lire la version installée.");
    let rows = out
        .text
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            words.find(|word| *word == id)?;
            words.next().filter(|v| valid_version(v))
        })
        .collect::<Vec<_>>();
    ensure!(
        rows.len() == 1,
        "Version installée ambiguë ou inaccessible."
    );
    Ok(Some(rows[0].to_owned()))
}

fn package(id: &str, version: &str, out: Output) -> Result<Package> {
    ensure!(
        out.code == 0 && out.text.contains(&format!("[{id}]")),
        "Fiche WinGet exacte introuvable."
    );
    let mut versions = Vec::new();
    let mut hashes = Vec::new();
    for line in out.text.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        if key.trim().eq_ignore_ascii_case("version") && valid_version(value) {
            versions.push(value);
        }
        if key.to_ascii_lowercase().contains("sha256")
            && value.len() == 64
            && value.bytes().all(|c| c.is_ascii_hexdigit())
        {
            hashes.push(value.to_ascii_lowercase());
        }
    }
    ensure!(
        versions.len() == 1 && (version.is_empty() || versions[0] == version) && hashes.len() == 1,
        "Version exacte ou empreinte de l’installeur non vérifiable."
    );
    Ok(Package {
        id: id.to_owned(),
        version: versions[0].to_string(),
        sha: hashes.remove(0),
    })
}

async fn source(m: &impl Machine, cancel: &CancellationToken) -> Result<()> {
    let out = m.invoke(Query::Source, cancel).await?;
    let valid = out.code == 0
        && out
            .text
            .lines()
            .filter_map(|line| {
                serde_json::from_str::<Value>(line.trim_start_matches('\u{feff}')).ok()
            })
            .any(|v| {
                v["Name"] == "winget"
                    && v["Arg"] == "https://cdn.winget.microsoft.com/cache"
                    && v["Type"] == "Microsoft.PreIndexed.Package"
                    && v["Identifier"] == "Microsoft.Winget.Source_8wekyb3d8bbwe"
            });
    ensure!(
        valid,
        "WinGet indisponible ou source non reconnue. Aucune installation autorisée."
    );
    Ok(())
}

async fn agree<B: Brain>(
    a: &mut Agent<'_, B>,
    p: &Project,
    kind: &str,
    title: &str,
    detail: &str,
    data: Value,
) -> Result<Option<String>> {
    a.turn.status = "waiting".into();
    a.activity("Opérateur terminal", "waiting", 1, title)?;
    let answer = a
        .bridge
        .request(&a.turn.id, kind, title, detail, data, a.cancel)
        .await?;
    a.turn.status = "running".into();
    a.activity(
        "Opérateur terminal",
        "work",
        1,
        if answer.is_some() {
            "Décision reçue"
        } else {
            "Action refusée"
        },
    )?;
    ensure!(
        Project::load(a.root, &p.id)? == *p,
        "Le projet ou ses droits ont changé."
    );
    a.check()?;
    Ok(answer)
}

fn save<B: Brain>(a: &mut Agent<'_, B>, key: &str, result: Value) -> Result<()> {
    a.check()?;
    a.turn.checkpoint.workspace["system"][key] = result;
    a.db.update(a.turn)
}

fn selected(reply: Option<String>, offered: &[String]) -> Result<BTreeSet<String>> {
    let Some(reply) = reply else {
        return Ok(BTreeSet::new());
    };
    let items =
        serde_json::from_str::<Vec<String>>(&reply).context("Sélection d’outils invalide.")?;
    let count = items.len();
    let selected = items.into_iter().collect::<BTreeSet<_>>();
    ensure!(
        count == selected.len() && selected.iter().all(|item| offered.contains(item)),
        "Sélection d’outils modifiée."
    );
    Ok(selected)
}

async fn install<B: Brain>(
    a: &mut Agent<'_, B>,
    p: &Project,
    m: &impl Machine,
    pkg: &Package,
) -> Result<String> {
    // L'accord porte sur un installateur précis. Je relis sa fiche et l'état
    // du PC avant l'effet, notamment après une longue attente de confirmation.
    source(m, a.cancel).await?;
    let id = &pkg.id;
    let version = &pkg.version;
    let current = package(
        id,
        version,
        m.invoke(Query::Show(id, version), a.cancel).await?,
    )?;
    ensure!(
        current == *pkg,
        "La fiche ou l’empreinte de l’installeur a changé."
    );
    if let Some(found) = installed(id, m.invoke(Query::List(id), a.cancel).await?)? {
        ensure!(
            found == *version,
            "Une autre version est désormais présente. Aucune mise à jour automatique."
        );
        return Ok(format!("Déjà présent · {found}"));
    }
    ensure!(
        Project::load(a.root, &p.id)? == *p,
        "Projet ou accord périmé."
    );
    a.activity(
        "Opérateur terminal",
        "work",
        1,
        format!("Installation de {}", pkg.key()),
    )?;
    save(
        a,
        id,
        json!({"state":"pending","package":pkg,"action":platform::id()}),
    )?;
    let result = m.invoke(Query::Install(pkg), a.cancel).await;
    a.check()?;
    let found = installed(id, m.invoke(Query::List(id), a.cancel).await?)?;
    if let Some(found) = found {
        ensure!(
            found == *version,
            "Version installée différente · {found}. Vérification nécessaire."
        );
        let out = result?;
        ensure!(
            out.code == 0,
            "Version {found} détectée, mais WinGet signale 0x{:08X}. Vérifie le résultat.",
            out.code
        );
        Ok(format!("Installé et vérifié · {found}"))
    } else {
        let out = result?;
        bail!(
            "Version absente après installation · code WinGet 0x{:08X}.",
            out.code
        )
    }
}

async fn tools<B: Brain>(
    a: &mut Agent<'_, B>,
    p: &Project,
    m: &impl Machine,
    detail: &str,
    project: Option<&super::Sources>,
) -> Result<String> {
    ensure!(
        search::web_allowed(a.turn.web, &a.turn.input),
        "Une installation WinGet requiert le réseau. La consigne hors ligne reste active."
    );
    let requests = requested(detail, &a.turn.input)?;
    a.activity(
        "Opérateur terminal",
        "work",
        1,
        "Contrôle du catalogue WinGet et des versions déjà installées",
    )?;
    source(m, a.cancel).await?;
    let mut pending = Vec::new();
    let mut report = Vec::new();
    let mut partial = false;
    for (id, version) in requests {
        a.check()?;
        let past = a.turn.checkpoint.workspace["system"].get(&id).cloned();
        let state = async {
            let found = installed(&id, m.invoke(Query::List(&id), a.cancel).await?)?;
            if let Some(found) = found {
                let expected = past
                    .as_ref()
                    .and_then(|v| v["package"]["version"].as_str())
                    .unwrap_or(&version);
                ensure!(
                    expected.is_empty() || expected == found,
                    "Version {found} présente. La version {expected} n’a pas été appliquée."
                );
                return Ok(Some(format!("Déjà présent · {found}")));
            }
            ensure!(
                past.is_none(),
                "Tentative ou refus enregistré. Aucun nouvel envoi automatique."
            );
            let pkg = package(
                &id,
                &version,
                m.invoke(Query::Show(&id, &version), a.cancel).await?,
            )?;
            if id == NODE
                && let Some(src) = project
            {
                prerequisites::node_offer(src, &pkg.version)?;
            }
            pending.push(pkg);
            Ok::<_, anyhow::Error>(None)
        }
        .await;
        a.check()?;
        match state {
            Ok(Some(summary)) => {
                report.push(format!("- {id} · {summary}"));
                if past.as_ref().is_some_and(|entry| {
                    entry["state"] == "pending" || entry["state"] == "unconfirmed"
                }) {
                    // L'outil peut avoir fini de s'installer après une interruption.
                    // Seule la relecture WinGet de la version prévue confirme l'effet.
                    let mut record = past.unwrap();
                    record["state"] = json!("verified");
                    record["result"] = json!(summary);
                    save(a, &id, record)?;
                } else if past.is_none() {
                    save(a, &id, json!({"state":"present","result":summary}))?;
                }
            }
            Err(error) => {
                partial = true;
                report.push(format!("- {id} · {error}"));
                if past.is_none() {
                    save(a, &id, json!({"state":"blocked","error":error.to_string()}))?;
                }
            }
            Ok(None) => (),
        }
    }
    if !pending.is_empty() {
        let choices = pending.iter().map(Package::key).collect::<Vec<_>>();
        let summary = pending
            .iter()
            .map(|pkg| {
                let detail = match pkg.id.as_str() {
                    BUILD_TOOLS => " · MSVC x64 et SDK Windows 11 (26100), composants et dépendances Microsoft, plusieurs Go. Réserve prévue de 8 Go.",
                    RUST => " · Chaîne Rust par défaut de Rustup. Réserve prévue de 3 Go.",
                    _ => "",
                };
                format!("{} · SHA-256 {}{detail}", pkg.key(), pkg.sha)
            })
            .collect::<Vec<_>>()
            .join("\n");
        let reply=agree(a,p,"tools","Installer des outils de développement",
            "Coche les versions souhaitées. WinGet téléchargera leurs installateurs depuis le catalogue Microsoft. L’installation peut modifier le PATH. Windows gère toute élévation. Aucun redémarrage ni remplacement automatique. Les applications se désinstallent via les Paramètres.",
            json!({"summary":summary,"tools":choices})).await?;
        let allowed = selected(reply, &choices)?;
        // Je consigne aussi les refus en une fois. Ils ne redeviennent jamais
        // une nouvelle proposition d’installation à la suite d’une coupure.
        for pkg in &pending {
            if !allowed.contains(&pkg.key()) {
                a.turn.checkpoint.workspace["system"][&pkg.id] =
                    json!({"state":"denied","package":pkg});
            }
        }
        a.db.update(a.turn)?;
        for pkg in pending {
            a.check()?;
            if !allowed.contains(&pkg.key()) {
                partial = true;
                report.push(format!("- {} · non autorisé", pkg.key()));
                continue;
            }
            let result = install(a, p, m, &pkg).await;
            a.check()?;
            let (state, message) = match result {
                Ok(text) => ("verified", text),
                Err(e) => {
                    partial = true;
                    ("unconfirmed", e.to_string())
                }
            };
            let action = a.turn.checkpoint.workspace["system"][&pkg.id]["action"].clone();
            save(
                a,
                &pkg.id,
                json!({"state":state,"package":pkg,"action":action,"result":message}),
            )?;
            report.push(format!("- {} · {message}", pkg.id));
        }
    }
    if partial {
        a.note(
            "Certains outils n’ont pas été installés ou vérifiés. Consulte le bilan par version.",
        );
    }
    Ok(format!(
        "### Outils de développement\n\n{}",
        report.join("\n")
    ))
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct Device {
    key: String,
    name: String,
    provider: String,
    version: String,
    class: String,
    signed: bool,
}
impl Device {
    fn summary(&self) -> String {
        format!(
            "{} · {} · {} · {}",
            self.name,
            self.provider,
            self.version,
            if self.signed {
                "signature signalée par Windows"
            } else {
                "signature non confirmée"
            }
        )
    }
    fn matches(&self, filter: &str) -> bool {
        let s = filter.trim().to_lowercase();
        if s.is_empty() {
            return true;
        }
        let group = match s.as_str() {
            "gpu" | "carte graphique" | "graphique" | "vidéo" | "video" => "display",
            "réseau" | "wifi" | "wi-fi" | "ethernet" => "net",
            "audio" => "media",
            _ => s.as_str(),
        };
        self.class.eq_ignore_ascii_case(group) || self.name.to_lowercase().contains(&s)
    }
}
fn inventory(out: Output) -> Result<(String, Vec<Device>)> {
    use sha2::{Digest, Sha256};
    ensure!(out.code == 0, "Lecture du matériel refusée par Windows.");
    let data: Value = serde_json::from_str(out.text.trim().trim_start_matches('\u{feff}'))
        .context("Inventaire Windows illisible ou incomplet.")?;
    let clean = |v: &Value| {
        v.as_str()
            .unwrap_or("")
            .chars()
            .filter(|c| !c.is_control() && !matches!(*c, '`' | '[' | ']' | '<' | '>'))
            .take(150)
            .collect::<String>()
    };
    let mut rows = Vec::new();
    for item in data["drivers"]
        .as_array()
        .context("Inventaire sans pilotes.")?
    {
        let Some(id) = item["DeviceID"].as_str().filter(|v| !v.is_empty()) else {
            continue;
        };
        // Je compare localement une empreinte stable. Le numéro de série brut
        // n'est pas conservé dans le fil ni transmis au modèle ou au Web.
        let device = Device {
            key: format!("{:x}", Sha256::digest(id.as_bytes())),
            name: clean(&item["DeviceName"]),
            provider: clean(&item["DriverProviderName"]),
            version: clean(&item["DriverVersion"]),
            class: clean(&item["DeviceClass"]),
            signed: item["IsSigned"] == true,
        };
        if !device.name.is_empty() && valid_version(&device.version) {
            rows.push(device)
        }
    }
    Ok((clean(&data["cpu"]), rows))
}

async fn devices<B: Brain>(
    a: &mut Agent<'_, B>,
    p: &Project,
    m: &impl Machine,
    maintenance: bool,
    detail: &str,
) -> Result<String> {
    a.activity(
        "Opérateur terminal",
        "work",
        1,
        "Lecture locale des composants et des pilotes Windows",
    )?;
    let (cpu, all) = inventory(m.invoke(Query::Inventory, a.cancel).await?)?;
    a.check()?;
    let old = a.turn.checkpoint.workspace["system"]["driver"].clone();
    let target: Vec<_> = all.iter().filter(|d| d.matches(detail)).collect();
    if !maintenance {
        let ram = platform::system_memory() as f64 / 1073741824.;
        let mut report =
            format!("### Matériel local\n\n{cpu} · {ram:.1} Gio de mémoire physique\n\n");
        for row in target.iter().take(35) {
            report.push_str(&format!("- {}\n", row.summary()));
        }
        if target.is_empty() {
            a.note("Aucun pilote correspondant n’a été identifié.");
        }
        if target.len() > 35 {
            report.push_str("\nAffichage limité aux 35 premiers pilotes. Précise le composant pour affiner la liste.");
        }
        return Ok(report);
    }
    let before = if !old.is_null() {
        ensure!(
            old["state"] != "denied",
            "Ouverture déjà refusée. Aucun renvoi automatique."
        );
        serde_json::from_value::<Device>(old["before"].clone())?
    } else {
        if target.len() != 1 {
            a.note("Le périphérique doit être identifié sans ambiguïté. Aucun réglage Windows n’a été ouvert.");
            let candidates = if target.is_empty() {
                all.iter().collect::<Vec<_>>()
            } else {
                target
            };
            return Ok(format!(
                "### Précise le périphérique\n\n{}",
                candidates
                    .iter()
                    .take(20)
                    .map(|d| format!("- {}", d.summary()))
                    .collect::<Vec<_>>()
                    .join("\n")
            ));
        }
        let current = target[0].clone();
        let summary = format!(
            "{}\nSource officielle · Windows Update, mises à jour facultatives.\nAvant toute modification, vérifie le fournisseur et la version proposés. En cas de problème, utilise Propriétés du périphérique → Pilote → Restaurer le pilote si disponible.",
            current.summary()
        );
        let reply=agree(a,p,"command","Ouvrir Windows Update pour ce périphérique",
            "Issou.AI ouvre uniquement les mises à jour facultatives. Tu choisis personnellement le pilote dans Windows. L’affichage ou la connexion peuvent être interrompus et un redémarrage peut être demandé par Windows.",
            json!({"summary":summary})).await?;
        if reply.as_deref() != Some("ok") {
            save(a, "driver", json!({"state":"denied","before":current}))?;
            a.note("Ouverture de Windows Update refusée.");
            return Ok(format!("Version observée · {}", current.summary()));
        }
        let (_, fresh) = inventory(m.invoke(Query::Inventory, a.cancel).await?)?;
        let still = fresh
            .iter()
            .filter(|d| d.key == current.key)
            .collect::<Vec<_>>();
        ensure!(
            still.len() == 1
                && still[0].version == current.version
                && still[0].provider == current.provider,
            "Le périphérique ou son pilote a changé depuis la demande d’accord."
        );
        save(a, "driver", json!({"state":"pending","before":current}))?;
        m.invoke(Query::OpenUpdate, a.cancel).await?;
        save(a, "driver", json!({"state":"opened","before":current}))?;
        let reply=agree(a,p,"command","Vérifier la version après ton intervention",
            "Après avoir terminé dans Windows Update, autorise la relecture du numéro de version. Tu peux reprendre plus tard après un éventuel redémarrage.",
            json!({"summary":current.summary()})).await?;
        if reply.as_deref() != Some("ok") {
            a.note(
                "Version active à contrôler après ton intervention. Reprendre relira le pilote.",
            );
            return Ok(format!("Version initiale · {}", current.summary()));
        }
        current
    };
    let (_, fresh) = if old.is_null() {
        inventory(m.invoke(Query::Inventory, a.cancel).await?)?
    } else {
        (cpu, all)
    };
    let matched = fresh
        .iter()
        .filter(|d| d.key == before.key)
        .collect::<Vec<_>>();
    ensure!(
        matched.len() == 1,
        "Le périphérique d’origine n’est plus identifiable. Aucun changement de pilote confirmé."
    );
    let after = matched[0];
    let changed = after.version != before.version;
    save(
        a,
        "driver",
        json!({"state":if changed{"changed"}else{"unchanged"},"before":before,"after":after}),
    )?;
    if !changed || !after.signed {
        a.note("Changement de pilote signé non confirmé. Aucune autre intervention automatique.");
    }
    Ok(format!(
        "### Contrôle du pilote\n\nAvant · {}\n\nVersion active · {}\n\nIssou.AI n’a lancé aucune installation de pilote ni redémarrage.",
        before.summary(),
        after.summary()
    ))
}

pub async fn run<B: Brain>(
    a: &mut Agent<'_, B>,
    p: &Project,
    full: bool,
    action: &str,
    detail: &str,
) -> Result<String> {
    execute(a, p, full, action, detail, &Windows).await
}

async fn execute<B: Brain>(
    a: &mut Agent<'_, B>,
    p: &Project,
    full: bool,
    action: &str,
    detail: &str,
    m: &impl Machine,
) -> Result<String> {
    check_scope(a, p, full, detail)?;
    match action {
        "tools" => tools(a, p, m, detail, None).await,
        "inventory" | "drivers" => devices(a, p, m, action == "drivers", detail).await,
        _ => bail!("Opération Windows inconnue."),
    }
}

fn check_scope<B: Brain>(a: &Agent<'_, B>, p: &Project, full: bool, detail: &str) -> Result<()> {
    a.check()?;
    ensure!(
        full,
        "Accès complet temporaire requis pour les opérations Windows."
    );
    ensure!(
        a.turn.checkpoint.project == p.id && Project::load(a.root, &p.id)? == *p,
        "Le projet ou ses droits ont changé."
    );
    let workspace = &a.turn.checkpoint.workspace;
    ensure!(
        workspace.is_null() || workspace.is_object(),
        "État du projet invalide."
    );
    ensure!(
        workspace["system"].is_null() || workspace["system"].is_object(),
        "Journal Windows invalide."
    );
    ensure!(detail.len() <= 500, "Détail d’opération Windows trop long.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        bridge,
        model::Model,
        runtime::{Answer, Prompt},
        storage::{Mode, Storage, Turn},
    };
    use std::{collections::VecDeque, sync::Mutex};

    struct Offline;
    impl Brain for Offline {
        fn context(&self) -> u32 {
            4096
        }
        async fn generate(
            &self,
            _: &Prompt,
            _: &CancellationToken,
            _: impl FnMut(&str) + Send,
        ) -> Result<Answer> {
            panic!("Aucun modèle ne doit être sollicité")
        }
    }

    // La file ne contient que des réponses fictives. Toute opération réelle
    // ou supplémentaire constitue un échec du scénario.
    struct Simulated(Mutex<VecDeque<(&'static str, Output)>>);
    impl Machine for Simulated {
        async fn invoke(&self, query: Query<'_>, _: &CancellationToken) -> Result<Output> {
            let actual = match query {
                Query::Inventory => "inventory",
                Query::Source => "source",
                Query::List(_) => "list",
                Query::Show(_, _) => "show",
                Query::Install(_) => "install",
                Query::OpenUpdate => "settings",
            };
            let (expected, result) = self
                .0
                .lock()
                .unwrap()
                .pop_front()
                .expect("Réexécution inattendue");
            assert_eq!(expected, actual);
            Ok(result)
        }
    }
    fn ok(text: impl Into<String>) -> Output {
        Output {
            code: 0,
            text: text.into(),
        }
    }
    fn absent() -> Output {
        Output {
            code: ABSENT,
            text: String::new(),
        }
    }
    fn repository() -> Output {
        ok(json!({"Name":"winget","Arg":"https://cdn.winget.microsoft.com/cache","Type":"Microsoft.PreIndexed.Package","Identifier":"Microsoft.Winget.Source_8wekyb3d8bbwe"}).to_string())
    }
    fn metadata(id: &str, hash: &str) -> Output {
        ok(format!(
            "Trouvé [{id}]\nVersion : 2.4\n SHA256 : {}",
            hash.repeat(64)
        ))
    }

    struct Probes(Mutex<VecDeque<prerequisites::State>>);
    impl prerequisites::Probe for Probes {
        async fn inspect(
            &self,
            _: crate::studio::verify::Language,
            _: &std::path::Path,
            _: &CancellationToken,
        ) -> Result<prerequisites::State> {
            Ok(self
                .0
                .lock()
                .unwrap()
                .pop_front()
                .expect("Contrôle local supplémentaire"))
        }
    }

    #[tokio::test]
    async fn outils_manquants_droits_relecture_et_reprise() -> Result<()> {
        use prerequisites::{State, prepare_with};
        let tmp = tempfile::tempdir()?;
        let data = tmp.path().join("Profil");
        let source = tmp.path().join("Projet");
        std::fs::create_dir(&data)?;
        std::fs::create_dir(&source)?;
        let p = Project::open(&data, &source)?;
        let db = Storage::open(&data)?;
        let src = crate::studio::Sources::from([("index.js".into(), "".into())]);
        let missing = || State::Missing(vec![NODE], "Node.js LTS".into());
        let node = || State::Ready("v24.0.0".into());
        let metadata_node = || ok(metadata(NODE, "a").text.replace("2.4", "24.0.0"));
        let probes = Probes(Mutex::new(VecDeque::from([
            missing(),
            missing(),
            missing(),
            missing(),
            node(),
            node(),
        ])));
        let simulator = Simulated(Mutex::new(VecDeque::from([
            ("source", ok("Source inconnue")),
            ("source", repository()),
            ("list", absent()),
            ("show", metadata_node()),
            ("source", repository()),
            ("show", metadata_node()),
            ("list", absent()),
            ("install", ok("")),
            ("list", ok(format!("Node {NODE} 24.0.0"))),
        ])));
        let mut b = bridge::mock();
        let callback = b.clone();
        let offers = Arc::new(Mutex::new(0));
        let count = offers.clone();
        b.emit = Arc::new(move |e| {
            if e["type"] == "permission" {
                *count.lock().unwrap() += 1;
                let choices = &e["data"]["tools"];
                assert_eq!(choices, &json!(["OpenJS.NodeJS.LTS@24.0.0"]));
                callback
                    .resolve(e["key"].as_str().unwrap(), Some(choices.to_string()))
                    .unwrap();
            }
        });
        let mut turn = Turn::new(
            String::new(),
            "Créer un projet Node".into(),
            Mode::Dev,
            Model::Small,
        );
        turn.checkpoint.project = p.id.clone();
        turn.checkpoint.workspace = json!({"revision":"version-1"});
        db.begin(&turn, "")?;
        let token = CancellationToken::new();
        let mut a = Agent::new(&Offline, &mut turn, &token, &db, &b, &data, String::new())?;
        for (full, web, reason) in [
            (false, true, "Complet"),
            (true, false, "hors ligne"),
            (true, true, "WinGet indisponible"),
        ] {
            a.turn.web = web;
            let result = prepare_with(&mut a, &p, full, &src, 1, &simulator, &probes)
                .await
                .unwrap_err();
            assert!(result.to_string().contains(reason), "{result:#}");
            assert_eq!(*offers.lock().unwrap(), 0);
        }
        let log = prepare_with(&mut a, &p, true, &src, 1, &simulator, &probes).await?;
        assert!(log.last().unwrap().contains("Node.js 24.0.0"));
        assert_eq!(
            a.turn.checkpoint.workspace["system"][NODE]["state"],
            "verified"
        );
        prepare_with(&mut a, &p, false, &src, 2, &simulator, &probes).await?;
        assert_eq!(*offers.lock().unwrap(), 1);
        assert_eq!(
            a.turn.checkpoint.workspace["environment"]["revision"],
            "version-1"
        );
        assert!(simulator.0.lock().unwrap().is_empty() && probes.0.lock().unwrap().is_empty());
        assert_eq!(a.calls, 0);
        Ok(())
    }

    #[tokio::test]
    async fn outils_rust_accord_partiel_sans_repetition() -> Result<()> {
        use prerequisites::{State, prepare_with};
        let tmp = tempfile::tempdir()?;
        let data = tmp.path().join("Profil");
        let source = tmp.path().join("Projet");
        std::fs::create_dir(&data)?;
        std::fs::create_dir(&source)?;
        let p = Project::open(&data, &source)?;
        let db = Storage::open(&data)?;
        let src = crate::studio::Sources::from([("Cargo.toml".into(), "[package]".into())]);
        let probes = Probes(Mutex::new(VecDeque::from([
            State::Missing(vec![RUST, BUILD_TOOLS], "Cargo, MSVC et SDK".into()),
            State::Missing(vec![BUILD_TOOLS], "MSVC et SDK".into()),
        ])));
        let simulator = Simulated(Mutex::new(VecDeque::from([
            ("source", repository()),
            ("list", absent()),
            ("show", metadata(BUILD_TOOLS, "a")),
            ("list", absent()),
            ("show", metadata(RUST, "b")),
            ("source", repository()),
            ("show", metadata(RUST, "b")),
            ("list", absent()),
            ("install", ok("")),
            ("list", ok(format!("Rustup {RUST} 2.4"))),
        ])));
        let mut b = bridge::mock();
        let callback = b.clone();
        let offers = Arc::new(Mutex::new(0));
        let count = offers.clone();
        b.emit = Arc::new(move |e| {
            if e["type"] == "permission" {
                *count.lock().unwrap() += 1;
                assert_eq!(
                    e["data"]["tools"],
                    json!([format!("{BUILD_TOOLS}@2.4"), format!("{RUST}@2.4")])
                );
                assert!(
                    e["data"]["summary"]
                        .as_str()
                        .unwrap()
                        .contains("SDK Windows")
                );
                callback
                    .resolve(
                        e["key"].as_str().unwrap(),
                        Some(json!([format!("{RUST}@2.4")]).to_string()),
                    )
                    .unwrap();
            }
        });
        let mut turn = Turn::new(
            String::new(),
            "Répare le projet Rust".into(),
            Mode::Dev,
            Model::Small,
        );
        turn.web = true;
        turn.checkpoint.project = p.id.clone();
        turn.checkpoint.workspace = json!({"revision":"version-1"});
        db.begin(&turn, "")?;
        let token = CancellationToken::new();
        let mut a = Agent::new(&Offline, &mut turn, &token, &db, &b, &data, String::new())?;
        for (round, reason) in [(1, "non autorisé"), (2, "Aucun nouvel envoi")] {
            let err = prepare_with(&mut a, &p, true, &src, round, &simulator, &probes)
                .await
                .unwrap_err();
            assert!(err.to_string().contains(reason), "{err:#}");
        }
        let journal = &a.turn.checkpoint.workspace["system"];
        assert_eq!(journal[RUST]["state"], "verified");
        assert_eq!(journal[BUILD_TOOLS]["state"], "denied");
        assert_eq!(*offers.lock().unwrap(), 1);
        assert!(simulator.0.lock().unwrap().is_empty() && probes.0.lock().unwrap().is_empty());
        token.cancel();
        assert!(
            prepare_with(&mut a, &p, true, &src, 3, &simulator, &probes)
                .await
                .is_err()
        );
        assert_eq!(a.calls, 0);
        Ok(())
    }

    fn sample(id: &str, version: &str) -> Output {
        ok(json!({"cpu":"Processeur test","drivers":[{"DeviceID":id,"DriverVersion":version,"DriverProviderName":"Pilotes locaux","DeviceClass":"DISPLAY","DeviceName":"GPU test","IsSigned":true}]}).to_string())
    }
    async fn scenario(
        action: &str,
        detail: &str,
        events: Vec<(&'static str, Output)>,
        replies: Vec<Option<String>>,
        replay: bool,
    ) -> Result<Turn> {
        let tmp = tempfile::tempdir()?;
        let data = tmp.path().join("Profil");
        let root = tmp.path().join("Essai Windows");
        std::fs::create_dir(&data)?;
        std::fs::create_dir(&root)?;
        let project = Project::open(&data, &root)?;
        let db = Storage::open(&data)?;
        let mut b = bridge::mock();
        let callback = b.clone();
        let replies = Arc::new(Mutex::new(VecDeque::from(replies)));
        let answers = replies.clone();
        b.emit = Arc::new(move |event| {
            if event["type"] == "permission" {
                let response = answers
                    .lock()
                    .unwrap()
                    .pop_front()
                    .expect("Permission inattendue");
                callback
                    .resolve(event["key"].as_str().unwrap(), response)
                    .unwrap();
            }
        });
        let sim = Simulated(Mutex::new(events.into()));
        let cancel = CancellationToken::new();
        let mut t = Turn::new(
            String::new(),
            "Gérer les outils".into(),
            Mode::Dev,
            Model::Small,
        );
        t.web = true;
        t.checkpoint.project = project.id.clone();
        t.checkpoint.version = 1;
        db.begin(&t, "")?;
        let mut a = Agent::new(&Offline, &mut t, &cancel, &db, &b, &data, String::new())?;
        assert!(
            execute(&mut a, &project, false, action, detail, &sim)
                .await
                .is_err()
        );
        let result = execute(&mut a, &project, true, action, detail, &sim).await?;
        a.turn.answer = result;
        if replay {
            a.turn.checkpoint = db.turn(&a.turn.id)?.checkpoint;
            execute(&mut a, &project, true, action, detail, &sim).await?;
        }
        assert!(replies.lock().unwrap().is_empty() && sim.0.lock().unwrap().is_empty());
        assert!(b.pending_test().is_none());
        Ok(t)
    }

    #[test]
    fn catalogue_strict_et_perimetre_revise() -> Result<()> {
        for id in [
            "Git.Git@",
            "Autre.Nom",
            "Git.Git,git",
            "Git.Git@1.2 --force",
            "Git.Git & calc",
            "Git.Git@42%TMP%",
        ] {
            assert!(requested(id, "").is_err());
        }
        assert_eq!(requested("", "Installe Git et CMake")?.len(), 2);
        assert!(script(&Query::Show("git & calc", "1")).is_err());
        let pkg = package("Git.Git", "2.4", metadata("Git.Git", "a"))?;
        let cmd = script(&Query::Install(&pkg))?;
        assert!(cmd.contains("--exact --id Git.Git --version 2.4"));
        assert!(!cmd.contains("--override"));
        let build = package(BUILD_TOOLS, "2.4", metadata(BUILD_TOOLS, "a"))?;
        let args = script(&Query::Install(&build))?;
        assert!(args.contains("--norestart") && args.contains("Component.VC.Tools.x86.x64"));
        assert!(args.contains("Component.Windows11SDK.26100") && !args.contains("RunAs"));
        assert!(
            !cmd.contains("--force")
                && !cmd.contains("--allow-reboot")
                && !cmd.contains("--accept")
        );
        assert!(selected(Some("ok".into()), &[pkg.key()]).is_err());
        assert!(selected(Some(r#"["Git.Git@2.5"]"#.into()), &[pkg.key()]).is_err());
        assert!(package("Git.Git", "2.4", metadata("Kitware.CMake", "a")).is_err());
        assert!(installed("Git.Git", ok("Git Git.Git.2 2.4")).is_err());
        Ok(())
    }

    #[tokio::test]
    async fn choix_groupe_version_verifiee_refus_et_reprise_sans_rejeu() -> Result<()> {
        let t = scenario(
            "tools",
            "Git.Git@2.4,Kitware.CMake",
            vec![
                ("source", repository()),
                ("list", absent()),
                ("show", metadata("Git.Git", "a")),
                ("list", absent()),
                ("show", metadata("Kitware.CMake", "b")),
                ("source", repository()),
                ("show", metadata("Git.Git", "a")),
                ("list", absent()),
                ("install", ok("")),
                ("list", ok("Git Git.Git 2.4")),
                ("source", repository()),
                ("list", ok("Git Git.Git 2.4")),
                ("list", absent()),
            ],
            vec![Some(r#"["Git.Git@2.4"]"#.into())],
            true,
        )
        .await?;
        let log = &t.checkpoint.workspace["system"];
        assert_eq!(log["Git.Git"]["state"], "verified");
        assert_eq!(log["Kitware.CMake"]["state"], "denied");
        assert!(!t.info.is_empty() && t.answer.contains("vérifié"));
        Ok(())
    }

    #[tokio::test]
    async fn empreinte_modifiee_apres_accord_et_version_absente() -> Result<()> {
        for changed in [false, true] {
            let mut events = vec![
                ("source", repository()),
                ("list", absent()),
                ("show", metadata("Git.Git", "a")),
                ("source", repository()),
                ("show", metadata("Git.Git", if changed { "b" } else { "a" })),
            ];
            if !changed {
                events.extend([("list", absent()), ("install", ok("")), ("list", absent())]);
            }
            events.extend([("source", repository()), ("list", absent())]);
            let t = scenario(
                "tools",
                "git",
                events,
                vec![Some(r#"["Git.Git@2.4"]"#.into())],
                true,
            )
            .await?;
            assert_eq!(
                t.checkpoint.workspace["system"]["Git.Git"]["state"],
                "unconfirmed"
            );
            assert!(!t.info.is_empty());
        }
        Ok(())
    }

    #[tokio::test]
    async fn coupure_apres_premier_outil_reprise_du_seul_manquant() -> Result<()> {
        // J'interromps la mission entre l'effet de l'installeur et sa relecture.
        // À la reprise, seul l'inventaire simulé peut prouver que Git est là.
        struct Interrupted(Mutex<Vec<String>>);
        impl Machine for Interrupted {
            async fn invoke(&self, query: Query<'_>, cancel: &CancellationToken) -> Result<Output> {
                let mut present = self.0.lock().unwrap();
                Ok(match query {
                    Query::Source => repository(),
                    Query::List(id) => {
                        let version = if id == "Git.Git" { "2.4" } else { "2.5" };
                        if present.contains(&format!("{id}@{version}")) {
                            ok(format!("Outil {id} {version}"))
                        } else {
                            absent()
                        }
                    }
                    Query::Show(id, _) => {
                        if id == "Git.Git" {
                            assert!(
                                present.is_empty(),
                                "Git ne doit plus être proposé à la reprise"
                            );
                            metadata(id, "a")
                        } else {
                            assert_eq!(id, "Kitware.CMake");
                            if present.is_empty() {
                                metadata(id, "b")
                            } else {
                                // Le fournisseur a publié une autre version entre les exécutions.
                                ok(metadata(id, "c").text.replace("2.4", "2.5"))
                            }
                        }
                    }
                    Query::Install(pkg) => {
                        let key = pkg.key();
                        assert!(!present.contains(&key), "Installation répétée");
                        present.push(key);
                        if pkg.id == "Git.Git" {
                            cancel.cancel();
                        }
                        ok("")
                    }
                    _ => panic!("Accès Windows inattendu"),
                })
            }
        }
        let simulation = Interrupted(Mutex::new(Vec::new()));
        let temp = tempfile::tempdir()?;
        let data = temp.path().join("Profil");
        let root = temp.path().join("Projet");
        std::fs::create_dir(&data)?;
        std::fs::create_dir(&root)?;
        let p = Project::open(&data, &root)?;
        let db = Storage::open(&data)?;
        let mut turn = Turn::new(
            String::new(),
            "Installe Git et CMake".into(),
            Mode::Dev,
            Model::Small,
        );
        turn.web = true;
        turn.checkpoint.version = 1;
        turn.checkpoint.project = p.id.clone();
        db.begin(&turn, "")?;
        let mut b = bridge::mock();
        let callback = b.clone();
        let offers = Arc::new(Mutex::new(Vec::<Value>::new()));
        let trace = offers.clone();
        b.emit = Arc::new(move |event| {
            if event["type"] == "permission" {
                assert_eq!(event["kind"], "tools");
                let choices = event["data"]["tools"].clone();
                trace.lock().unwrap().push(choices.clone());
                callback
                    .resolve(event["key"].as_str().unwrap(), Some(choices.to_string()))
                    .unwrap();
            }
        });
        let cancel = CancellationToken::new();
        {
            let mut agent =
                Agent::new(&Offline, &mut turn, &cancel, &db, &b, &data, String::new())?;
            assert!(
                execute(&mut agent, &p, true, "tools", "git,cmake", &simulation)
                    .await
                    .is_err()
            );
        }
        assert!(cancel.is_cancelled() && b.pending_test().is_none());
        assert_eq!(*simulation.0.lock().unwrap(), vec!["Git.Git@2.4"]);
        drop(db);
        let db = Storage::open(&data)?;
        let mut replay = db.turn(&turn.id)?;
        let log = &replay.checkpoint.workspace["system"];
        assert_eq!(log["Git.Git"]["state"], "pending");
        assert!(log.get("Kitware.CMake").is_none());
        let stop = CancellationToken::new();
        let mut a = Agent::new(&Offline, &mut replay, &stop, &db, &b, &data, String::new())?;
        assert!(
            execute(&mut a, &p, false, "tools", "git,cmake", &simulation)
                .await
                .is_err()
        );
        let report = execute(&mut a, &p, true, "tools", "git,cmake", &simulation).await?;
        assert!(report.contains("Git.Git · Déjà présent · 2.4"));
        assert!(report.contains("Kitware.CMake · Installé et vérifié · 2.5"));
        assert_eq!(
            *offers.lock().unwrap(),
            vec![
                json!(["Git.Git@2.4", "Kitware.CMake@2.4"]),
                json!(["Kitware.CMake@2.5"])
            ]
        );
        assert_eq!(
            *simulation.0.lock().unwrap(),
            vec!["Git.Git@2.4", "Kitware.CMake@2.5"]
        );
        assert_eq!(
            a.turn.checkpoint.workspace["system"]["Kitware.CMake"]["state"],
            "verified"
        );
        assert!(b.pending_test().is_none());
        Ok(())
    }

    #[tokio::test]
    async fn pilote_incompatible_et_accord_perime_sans_ouverture() -> Result<()> {
        // La classe réseau ne correspond pas à la demande de carte graphique.
        let network = sample("ADAPTATEUR_TEST", "1.0")
            .text
            .replace("DISPLAY", "NET")
            .replace("GPU test", "Réseau test");
        let t = scenario(
            "drivers",
            "gpu",
            vec![("inventory", ok(network))],
            vec![],
            false,
        )
        .await?;
        assert!(t.info.contains("Aucun réglage Windows"));
        assert!(t.checkpoint.workspace["system"]["driver"].is_null());
        // Même identifiant, mais le fournisseur ou la version a changé avant
        // l'ouverture. La file interdit explicitement tout appel à settings.
        for stale in [
            sample("CARTE_TEST", "2.0"),
            ok(sample("CARTE_TEST", "1.0")
                .text
                .replace("Pilotes locaux", "Autre fournisseur")),
        ] {
            let result = scenario(
                "drivers",
                "gpu",
                vec![
                    ("inventory", sample("CARTE_TEST", "1.0")),
                    ("inventory", stale),
                ],
                vec![Some("ok".into())],
                false,
            )
            .await;
            assert!(result.unwrap_err().to_string().contains("a changé"));
        }
        let replay = scenario(
            "drivers",
            "gpu",
            vec![
                ("inventory", sample("CARTE_TEST", "1.0")),
                ("inventory", sample("CARTE_TEST", "1.0")),
            ],
            vec![None],
            true,
        )
        .await;
        assert!(replay.unwrap_err().to_string().contains("déjà refusée"));
        Ok(())
    }

    #[tokio::test]
    async fn pilote_redemarrage_differe_et_version_active_inchangee() -> Result<()> {
        // Windows demande à l'utilisateur de redémarrer. Le logiciel ne le
        // fait pas lui-même. Je diffère le contrôle puis recharge le journal.
        for version in ["1.0", "1.1"] {
            let t = scenario(
                "drivers",
                "gpu",
                vec![
                    ("inventory", sample("CARTE_TEST", "1.0")),
                    ("inventory", sample("CARTE_TEST", "1.0")),
                    ("settings", ok("Redémarrage demandé par Windows")),
                    ("inventory", sample("CARTE_TEST", version)),
                ],
                vec![Some("ok".into()), None],
                true,
            )
            .await?;
            let log = &t.checkpoint.workspace["system"]["driver"];
            assert_eq!(log["before"]["version"], "1.0");
            assert_eq!(log["after"]["version"], version);
            assert_eq!(
                log["state"],
                if version == "1.0" {
                    "unchanged"
                } else {
                    "changed"
                }
            );
            assert!(t.info.contains("Version active à contrôler"));
            assert_eq!(t.info.contains("signé non confirmé"), version == "1.0");
            assert!(!serde_json::to_string(&t)?.contains("CARTE_TEST"));
        }
        Ok(())
    }

    #[tokio::test]
    async fn pilote_accord_precis_et_relecture_sans_numero_de_serie() -> Result<()> {
        let gpu = "SERIE_PRIVEE_TEST";
        let t = scenario(
            "drivers",
            "gpu",
            vec![
                ("inventory", sample(gpu, "1.0")),
                ("inventory", sample(gpu, "1.0")),
                ("settings", ok("")),
                ("inventory", sample(gpu, "1.1")),
                ("inventory", sample(gpu, "1.1")),
            ],
            vec![Some("ok".into()), Some("ok".into())],
            true,
        )
        .await?;
        assert_eq!(
            t.checkpoint.workspace["system"]["driver"]["state"],
            "changed"
        );
        assert!(!serde_json::to_string(&t)?.contains(gpu));
        let denied = scenario(
            "drivers",
            "gpu",
            vec![("inventory", sample(gpu, "1.0"))],
            vec![None],
            false,
        )
        .await?;
        assert_eq!(
            denied.checkpoint.workspace["system"]["driver"]["state"],
            "denied"
        );
        let replaced = scenario(
            "drivers",
            "gpu",
            vec![
                ("inventory", sample(gpu, "1.0")),
                ("inventory", sample("AUTRE", "1.0")),
            ],
            vec![Some("ok".into())],
            false,
        )
        .await;
        assert!(replaced.is_err());
        Ok(())
    }
}
