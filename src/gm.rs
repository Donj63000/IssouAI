//! Les préférences ordinaires et l’administration ont un seul point d’écriture.
//! Je conserve les retours arrière dans la même transaction que le changement.
use crate::{
    desktop,
    gm_inspect::GmLimits,
    model::{self, Model},
    platform,
    preferences::{Profiles, Tuning},
    storage::{Storage, valid_id},
};
use anyhow::{Context, Result, bail, ensure};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const SETTINGS: &str = "profiles.v1";
const STORE: &str = "gm.v1";
const BACKUP: &str = "gm.rescue.v1";

fn read(db: &Connection, key: &str) -> Result<Option<String>> {
    Ok(db
        .query_row("SELECT value FROM config WHERE key=?1", [key], |r| r.get(0))
        .optional()?)
}
fn put(db: &Connection, key: &str, raw: &str) -> Result<()> {
    db.execute(
        "INSERT OR REPLACE INTO config VALUES (?1,?2)",
        params![key, raw],
    )?;
    Ok(())
}
pub(crate) fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Share {
    version: u8,
    pub model: Model,
    pub tuning: Tuning,
    pub limits: GmLimits,
}
impl Share {
    pub fn from_input(v: &Value, model: Model) -> Result<Self> {
        Self::parse(
            &serde_json::to_string(
                &json!({"version":1,"model":model,"tuning":v["tuning"],"limits":v["limits"]}),
            )?,
            model,
        )
    }
    pub fn parse(raw: &str, model: Model) -> Result<Self> {
        ensure!(raw.len() <= 32768, "Fichier de profil trop volumineux.");
        let s: Self =
            serde_json::from_str(raw).context("Fichier de profil invalide ou incompatible.")?;
        ensure!(s.version == 1, "Version de profil non prise en charge.");
        ensure!(
            model == s.model,
            "Ce fichier concerne le {}. Sélectionne ce modèle.",
            s.model.title()
        );
        s.tuning.validate()?;
        s.limits.validate()?;
        // Le format partagé exige toutes les clés et refuse les données supplémentaires,
        // même si une ancienne préférence interne tolère des valeurs manquantes.
        let input: Value = serde_json::from_str(raw)?;
        let canonical = serde_json::to_value(&s)?;
        for section in ["tuning", "limits"] {
            let actual = input[section]
                .as_object()
                .context("Objet de réglages attendu.")?;
            let wanted = canonical[section].as_object().unwrap();
            ensure!(
                wanted.len() == actual.len() && wanted.keys().all(|k| actual.contains_key(k)),
                "Option manquante ou inconnue dans le profil."
            );
        }
        Ok(s)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct Item {
    id: String,
    name: String,
    model: Model,
    tuning: Tuning,
    limits: GmLimits,
    stamp: i64,
}
impl Item {
    fn new(model: Model, name: &str, tuning: &Tuning, limits: &GmLimits) -> Self {
        Self {
            id: platform::id(),
            name: name.into(),
            model,
            tuning: tuning.clone(),
            limits: limits.clone(),
            stamp: now(),
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct Track {
    initial: Item,
    active: String,
    profiles: Vec<Item>,
    history: Vec<Item>,
    limits: GmLimits,
    revision: u64,
}
impl Track {
    // Les catalogues et secours antérieurs au 4B n'ont pas de date pour ce
    // profil. Une valeur stable permet de relire la même copie après confirmation.
    fn migrated_light() -> Self {
        let mut track = Self::new(&Profiles::default(), Model::Light);
        track.initial.stamp = 0;
        track
    }

    fn new(p: &Profiles, m: Model) -> Self {
        let mut initial = Item::new(
            m,
            "Profil personnel initial",
            p.tuning(m),
            &Default::default(),
        );
        initial.id = "initial".into();
        Self {
            initial,
            active: String::new(),
            profiles: Vec::new(),
            history: Vec::new(),
            limits: Default::default(),
            revision: 0,
        }
    }
    fn check(&self, m: Model) -> Result<()> {
        self.limits.validate()?;
        ensure!(
            self.profiles.len() <= 64 && self.history.len() <= 50 && self.initial.id == "initial",
            "Historique de profils invalide."
        );
        for i in self
            .profiles
            .iter()
            .chain(&self.history)
            .chain([&self.initial])
        {
            ensure!(
                i.model == m && (valid_id(&i.id) || i.id == "initial"),
                "Mauvaise cible de profil."
            );
            i.tuning.validate()?;
            i.limits.validate()?;
        }
        ensure!(
            self.active.is_empty() || self.profiles.iter().any(|i| i.id == self.active),
            "Profil actif absent."
        );
        Ok(())
    }
    fn remember(&mut self, model: Model, tuning: &Tuning, limits: &GmLimits, label: &str) {
        self.history
            .insert(0, Item::new(model, label, tuning, limits));
        self.history.truncate(50);
    }
    fn named(&self, id: &str) -> Result<&Item> {
        self.profiles
            .iter()
            .find(|i| i.id == id)
            .context("Profil introuvable pour ce modèle.")
    }
    fn name(&self, v: &Value, except: &str) -> Result<String> {
        let n = v["name"].as_str().unwrap_or("").trim();
        ensure!(
            (1..=64).contains(&n.chars().count()) && !n.chars().any(char::is_control),
            "Choisis un nom de 1 à 64 caractères."
        );
        ensure!(
            !self
                .profiles
                .iter()
                .any(|i| i.id != except && i.name.to_lowercase() == n.to_lowercase()),
            "Ce nom existe déjà pour ce modèle."
        );
        Ok(n.into())
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct Book {
    revision: u64,
    small: Track,
    large: Track,
    #[serde(default = "Track::migrated_light")]
    light: Track,
}
impl Book {
    fn track(&self, m: Model) -> &Track {
        match m {
            Model::Small => &self.small,
            Model::Large => &self.large,
            Model::Light => &self.light,
        }
    }
    fn edit(&mut self, m: Model) -> &mut Track {
        match m {
            Model::Small => &mut self.small,
            Model::Large => &mut self.large,
            Model::Light => &mut self.light,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub(crate) struct Snapshot {
    pub profiles: Profiles,
    book: Book,
}

impl Snapshot {
    pub fn revision(&self) -> u64 {
        self.book.revision
    }
    pub fn limits(&self, m: Model) -> GmLimits {
        self.book.track(m).limits.clone()
    }
    pub fn view(&self, m: Model) -> Value {
        let t = self.book.track(m);
        json!({"revision":self.revision(),"modelRevision":t.revision,"model":m,"tuning":self.profiles.tuning(m),
            "limits":t.limits,"active":t.active,"profiles":t.profiles,"history":t.history,"initial":t.initial})
    }
    pub fn share(&self, m: Model, id: &str) -> Result<Share> {
        let t = self.book.track(m);
        let (tuning, limits) = if id.is_empty() {
            (self.profiles.tuning(m), &t.limits)
        } else {
            let i = t.named(id)?;
            (&i.tuning, &i.limits)
        };
        Ok(Share {
            version: 1,
            model: m,
            tuning: tuning.clone(),
            limits: limits.clone(),
        })
    }
    fn valid(&self) -> Result<()> {
        self.profiles.validate()?;
        for m in Model::ALL {
            let t = self.book.track(m);
            t.check(m)?;
            ensure!(t.revision <= self.revision(), "Révision incohérente.");
        }
        Ok(())
    }
    fn read(db: &Connection) -> Result<Self> {
        let profiles: Profiles =
            serde_json::from_str(&read(db, SETTINGS)?.context("Préférences IA absentes.")?)
                .context(
                    "Préférences IA illisibles. Utilise la récupération du dernier profil valide.",
                )?;
        let book = if let Some(s) = read(db, STORE)? {
            serde_json::from_str(&s).context("Historique GM illisible. Utilise le secours GM.")?
        } else {
            Book {
                revision: 0,
                small: Track::new(&profiles, Model::Small),
                large: Track::new(&profiles, Model::Large),
                light: Track::new(&profiles, Model::Light),
            }
        };
        let s = Self { profiles, book };
        s.valid()?;
        Ok(s)
    }
    fn write(&self, db: &Connection) -> Result<()> {
        self.valid()?;
        put(db, SETTINGS, &serde_json::to_string(&self.profiles)?)?;
        put(db, STORE, &serde_json::to_string(&self.book)?)?;
        ensure!(Self::read(db)? == *self, "Échec de la relecture du profil.");
        Ok(())
    }
    fn backup(&self, db: &Connection) -> Result<()> {
        let s = serde_json::to_string(self)?;
        put(
            db,
            BACKUP,
            &format!("{:x}\n{s}", Sha256::digest(s.as_bytes())),
        )?;
        ensure!(
            Self::previous(db)? == *self,
            "La sauvegarde n’a pas pu être vérifiée."
        );
        Ok(())
    }
    fn previous(db: &Connection) -> Result<Self> {
        let raw = read(db, BACKUP)?.context("Aucun changement de profil sauvegardé.")?;
        let (digest, s) = raw
            .split_once('\n')
            .context("Copie de secours incomplète.")?;
        ensure!(
            digest == format!("{:x}", Sha256::digest(s.as_bytes())),
            "Copie de secours endommagée."
        );
        let snap: Self = serde_json::from_str(s)?;
        snap.valid()?;
        Ok(snap)
    }
    fn commit(mut self, db: &Connection, old: &Self, label: &str) -> Result<Self> {
        self.book.revision = old
            .revision()
            .checked_add(1)
            .context("Révision trop élevée.")?;
        let mut changed = self.profiles != old.profiles;
        for m in Model::ALL {
            let prior = old.book.track(m);
            let revision = self.book.revision;
            let t = self.book.edit(m);
            if t.limits != prior.limits
                || self.profiles.tuning(m) != old.profiles.tuning(m)
                || t.active != prior.active
            {
                changed = true;
                t.remember(m, old.profiles.tuning(m), &prior.limits, label);
            }
            if *t != *prior {
                t.revision = revision
            }
        }
        if changed || read(db, BACKUP)?.is_none() {
            old.backup(db)?;
        }
        self.write(db)?;
        Ok(self)
    }
    pub fn change(&mut self, op: &str, m: Model, v: &Value, input: Option<Share>) -> Result<()> {
        let t = self.book.edit(m);
        let id = v["id"].as_str().unwrap_or_default();
        match op {
            "create" | "duplicate" | "import" => {
                let name = t.name(v, "")?;
                ensure!(t.profiles.len() < 64, "64 profils maximum par modèle.");
                let item = if op == "duplicate" {
                    let i = t.named(id)?;
                    Item::new(m, &name, &i.tuning, &i.limits)
                } else {
                    let s = input.context("Réglages absents.")?;
                    ensure!(s.model == m, "Modèle incompatible.");
                    Item::new(m, &name, &s.tuning, &s.limits)
                };
                t.profiles.insert(0, item);
            }
            "delete" => {
                ensure!(
                    id != t.active,
                    "Choisis un autre profil avant de retirer le profil actif."
                );
                let item = t.named(id)?.clone();
                t.remember(m, &item.tuning, &item.limits, &item.name);
                t.profiles.retain(|i| i.id != id);
            }
            "rename" => {
                let name = t.name(v, id)?;
                let item = t
                    .profiles
                    .iter_mut()
                    .find(|i| i.id == id)
                    .context("Profil absent.")?;
                item.name = name;
            }
            "restore" => {
                let selected = if id == "initial" {
                    &t.initial
                } else {
                    t.history
                        .iter()
                        .find(|i| i.id == id)
                        .context("Version introuvable pour ce modèle.")?
                };
                *self.profiles.tuning_mut(m) = selected.tuning.clone();
                t.limits = selected.limits.clone();
                t.active.clear();
            }
            "save" => {
                let s = input.context("Réglages absents.")?;
                ensure!(s.model == m, "Modèle incompatible.");
                if !id.is_empty() {
                    let item = t.named(id)?;
                    ensure!(
                        item.tuning == s.tuning && item.limits == s.limits,
                        "Le profil a changé. Enregistre une nouvelle copie ou applique les réglages sans sélectionner ce profil."
                    );
                }
                t.active = id.into();
                *self.profiles.tuning_mut(m) = s.tuning;
                t.limits = s.limits;
            }
            _ => bail!("Action de profil inconnue."),
        }
        Ok(())
    }
}

impl Storage {
    pub(crate) fn gm_snapshot(&self) -> Result<Snapshot> {
        let mut db = self.connect()?;
        // J’inscris la date de la référence une seule fois. La recalculer à
        // chaque consultation faisait varier un profil pourtant inchangé.
        let init = !db.query_row(
            "SELECT EXISTS(SELECT 1 FROM config WHERE key=?1)",
            [STORE],
            |r| r.get::<_, bool>(0),
        )?;
        let tx = db.transaction_with_behavior(if init {
            TransactionBehavior::Immediate
        } else {
            TransactionBehavior::Deferred
        })?;
        let s = Snapshot::read(&tx)?;
        if init && read(&tx, STORE)?.is_none() {
            put(&tx, STORE, &serde_json::to_string(&s.book)?)?;
            if read(&tx, BACKUP)?.is_none() {
                s.backup(&tx)?;
            }
        }
        tx.commit()?;
        Ok(s)
    }
    pub(crate) fn gm_update(
        &self,
        revision: u64,
        label: &str,
        change: impl FnOnce(&mut Snapshot) -> Result<()>,
    ) -> Result<Snapshot> {
        let mut db = self.connect()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let before = Snapshot::read(&tx)?;
        ensure!(
            before.revision() == revision,
            "Les réglages ont changé. Rouvre le panneau et compare les nouvelles valeurs."
        );
        let mut next = before.clone();
        change(&mut next)?;
        let saved = next.commit(&tx, &before, label)?;
        tx.commit()?;
        Ok(saved)
    }
    pub(crate) fn gm_preferences(&self, revision: u64, p: Profiles) -> Result<Snapshot> {
        self.gm_update(revision, "Avant les préférences", |s| {
            for m in Model::ALL {
                if p.tuning(m) != s.profiles.tuning(m) {
                    s.book.edit(m).active.clear();
                }
            }
            s.profiles = p;
            Ok(())
        })
    }
}

// Je relis la révision confirmée une fois la transaction réservée. Si seule la
// configuration active est illisible, je préserve le catalogue encore lisible.
fn recover(db: &mut Connection, expected: &Snapshot, revision: Option<u64>) -> Result<Snapshot> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let saved = Snapshot::previous(&tx)?;
    ensure!(&saved == expected, "La copie de secours a changé.");
    let current = Snapshot::read(&tx);
    ensure!(
        current.as_ref().ok().map(Snapshot::revision) == revision,
        "La configuration a changé. Recommence le contrôle."
    );
    let result = if let Ok(current) = current {
        let mut next = current.clone();
        next.profiles = saved.profiles.clone();
        for m in Model::ALL {
            let t = next.book.edit(m);
            t.limits = saved.limits(m);
            t.active.clear();
        }
        next.commit(&tx, &current, "Avant le secours")?
    } else {
        // Si un des deux enregistrements a été endommagé je le garde à part
        // pour éviter de perdre des modifications qui n’étaient pas en cause.
        for key in [SETTINGS, STORE] {
            if let Some(raw) = read(&tx, key)? {
                put(&tx, &format!("gm.damaged.{key}"), &raw)?;
            }
        }
        let mut restored = saved;
        if let Some(book) = read(&tx, STORE)?.and_then(|s| serde_json::from_str::<Book>(&s).ok()) {
            let mut candidate = restored.clone();
            candidate.book = book;
            if candidate.valid().is_ok() {
                for m in Model::ALL {
                    let t = candidate.book.edit(m);
                    t.active.clear();
                    t.limits = restored.limits(m);
                }
                restored = candidate;
            }
        }
        restored.book.revision = restored
            .revision()
            .checked_add(1)
            .context("Révision trop élevée.")?;
        restored.write(&tx)?;
        restored
    };
    tx.commit()?;
    Ok(result)
}
pub(crate) fn confirm_recovery(
    db: &mut Connection,
    allowed: impl FnOnce() -> bool,
) -> Result<Snapshot> {
    let saved = Snapshot::previous(db)?;
    let revision = Snapshot::read(db).ok().map(|s| s.revision());
    ensure!(
        desktop::ask_native(
            "Issou.AI · Récupération des préférences",
            &format!(
                "Révision actuelle · {}\nCopie vérifiée · révision {}\n\nRestaurer les réglages 4B, 9B et 27B ainsi que les consignes communes de cette copie ? Les conversations, projets et fiches sont conservés.",
                revision.map_or_else(|| "illisible".to_string(), |n| n.to_string()),
                saved.revision()
            )
        ) && allowed(),
        "Restauration annulée."
    );
    recover(db, &saved, revision)
}
fn rescue_connection() -> Result<Connection> {
    let root = model::local_data()?;
    let path = crate::policy::safe_join(&root, "issou.sqlite3")?;
    let db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA foreign_keys=ON;")?;
    let version: u32 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
    ensure!((1..=2).contains(&version), "Version de base incompatible.");
    Ok(db)
}
fn rescue_dialog(mut db: Connection) -> Result<()> {
    let s = confirm_recovery(&mut db, || true)?;
    rfd::MessageDialog::new()
        .set_title("Issou.AI · Récupération")
        .set_description(format!(
            "Réglages restaurés et relus, révision {}. Tu peux relancer Issou.AI.",
            s.revision()
        ))
        .show();
    Ok(())
}
pub fn rescue() -> Result<()> {
    let _guard = desktop::single_instance(false)?;
    rescue_dialog(rescue_connection()?)
}
pub(crate) fn offer_rescue() {
    let Ok(_guard) = desktop::single_instance(false) else {
        return;
    };
    let Ok(db) = rescue_connection() else { return };
    if Snapshot::previous(&db).is_ok()
        && Snapshot::read(&db).is_err()
        && let Err(e) = rescue_dialog(db)
    {
        desktop::alert(&e.to_string())
    }
}
#[cfg(test)]
mod tests;
