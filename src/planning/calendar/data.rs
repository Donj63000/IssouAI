use super::*;
use chrono::LocalResult;

pub(super) fn date(s: &str) -> Result<Date> {
    let d = Date::parse_from_str(s, "%Y-%m-%d").context("Date invalide, utilise AAAA-MM-JJ.")?;
    ensure!(
        s.len() == 10 && s.is_ascii() && (1..=9998).contains(&d.year()) && d.to_string() == s,
        "Date invalide, utilise AAAA-MM-JJ."
    );
    Ok(d)
}

pub(super) fn clock(s: &str) -> Result<NaiveTime> {
    let t = NaiveTime::parse_from_str(s, "%H:%M").context("Heure invalide, utilise HH:MM.")?;
    ensure!(
        s.len() == 5 && t.format("%H:%M").to_string() == s,
        "Heure invalide, utilise HH:MM."
    );
    Ok(t)
}

pub(super) fn moment(s: &str) -> Result<Moment> {
    let (d, t) = s
        .split_once('T')
        .context("Date et heure locales attendues.")?;
    Ok(date(d)?.and_time(clock(t)?))
}

pub(super) fn iso(t: Moment) -> String {
    t.format("%Y-%m-%dT%H:%M").to_string()
}

pub(super) fn midnight(d: Date) -> Moment {
    d.and_time(NaiveTime::MIN)
}

pub(super) fn local(t: Moment) -> Result<chrono::DateTime<Local>> {
    match Local.from_local_datetime(&t) {
        LocalResult::Single(v) => Ok(v),
        LocalResult::Ambiguous(..) => bail!(
            "L’heure {} existe deux fois au changement d’heure. Choisis une autre heure.",
            iso(t)
        ),
        LocalResult::None => bail!(
            "L’heure {} n’existe pas dans le fuseau local. Choisis une autre heure.",
            iso(t)
        ),
    }
}

pub(super) fn duration(a: Moment, b: Moment) -> Result<i64> {
    Ok((local(b)? - local(a)?).num_minutes())
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default = "Settings::initial", rename_all = "camelCase")]
pub(super) struct Settings {
    pub day_start: String,
    pub day_end: String,
    pub days: Vec<u8>,
    pub quiet_start: String,
    pub quiet_end: String,
    pub quiet: bool,
    pub private: bool,
    pub windows: bool,
    pub morning: String,
    pub evening: String,
    pub sound: bool,
    pub volume: u8,
    pub read_aloud: bool,
    pub speech_rate: i8,
    pub fallback: bool,
    pub default_reminders: Vec<Reminder>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Settings {
    pub fn initial() -> Self {
        Self {
            day_start: "08:00".into(),
            day_end: "20:00".into(),
            days: (1..=6).collect(),
            quiet_start: "22:00".into(),
            quiet_end: "07:00".into(),
            quiet: true,
            private: true,
            windows: false,
            morning: "08:00".into(),
            evening: "20:00".into(),
            sound: true,
            volume: 70,
            read_aloud: true,
            fallback: true,
            ..Self::default()
        }
    }
    pub fn check(&self) -> Result<()> {
        clock(&self.day_start)?;
        clock(&self.day_end)?;
        clock(&self.quiet_start)?;
        clock(&self.quiet_end)?;
        for t in [&self.morning, &self.evening] {
            if !t.is_empty() {
                clock(t)?;
            }
        }
        ensure!(
            self.days.iter().all(|d| (1..=7).contains(d))
                && self.days.iter().collect::<BTreeSet<_>>().len() == self.days.len(),
            "Jours du planning invalides."
        );
        ensure!(
            self.volume <= 100,
            "Le volume doit être compris entre 0 et 100."
        );
        ensure!(
            (-5..=5).contains(&self.speech_rate),
            "Le débit de la voix doit être compris entre -5 et 5."
        );
        ensure!(
            serde_json::to_string(&self.extra)?.len() <= 32_768,
            "Réglages trop volumineux."
        );
        check_reminders(&self.default_reminders)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Reminder {
    #[serde(rename = "type")]
    pub channel: String,
    pub minutes: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub time: String,
}

fn check_reminders(reminders: &[Reminder]) -> Result<()> {
    ensure!(
        reminders.len() <= 24,
        "Choisis au maximum 24 rappels par élément."
    );
    let mut keys = BTreeSet::new();
    for r in reminders {
        ensure!(
            matches!(r.channel.as_str(), "bubble" | "alarm" | "windows"),
            "Type de rappel inconnu."
        );
        ensure!(
            r.minutes <= 43_200,
            "Le délai de rappel maximal est de 30 jours."
        );
        let delay = if r.time.is_empty() {
            Some(r.minutes)
        } else {
            clock(&r.time)?;
            None
        };
        ensure!(
            keys.insert((&r.channel, delay, &r.time)),
            "Ce rappel est déjà prévu."
        );
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct Event {
    #[serde(default)]
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub occurrence: String,
    pub title: String,
    pub start: String,
    pub end: String,
    pub kind: String,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default = "once")]
    pub repeat: String,
    #[serde(default)]
    pub until: String,
    #[serde(default)]
    pub reminders: Vec<Reminder>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub task_id: String,
}
fn once() -> String {
    "none".into()
}

fn common(title: &mut String, notes: &str, reminders: &[Reminder]) -> Result<()> {
    *title = title.trim().to_owned();
    ensure!(
        !title.is_empty() && title.chars().count() <= 240 && !title.chars().any(char::is_control),
        "Donne un titre de 1 à 240 caractères."
    );
    ensure!(
        notes.len() <= 32_768 && !notes.contains('\0'),
        "Notes invalides ou trop volumineuses."
    );
    check_reminders(reminders)
}

impl Event {
    pub fn check(&mut self) -> Result<()> {
        common(&mut self.title, &self.notes, &self.reminders)?;
        ensure!(
            self.location.len() <= 1024 && !self.location.chars().any(char::is_control),
            "Lieu invalide."
        );
        ensure!(
            matches!(
                self.kind.as_str(),
                "fixed" | "work" | "rest" | "flex" | "habit" | "task"
            ),
            "Type d’événement inconnu."
        );
        let a = moment(&self.start)?;
        let b = moment(&self.end)?;
        ensure!(
            b > a && b - a <= Duration::days(366) && duration(a, b)? > 0,
            "La fin doit suivre le début de l’événement, dans la limite de 366 jours."
        );
        ensure!(
            matches!(
                self.repeat.as_str(),
                "none" | "daily" | "weekdays" | "weekly" | "monthly"
            ),
            "Répétition inconnue."
        );
        if self.repeat == "none" {
            self.until.clear();
        } else {
            ensure!(
                self.task_id.is_empty(),
                "Un bloc de tâche ne peut pas être répété."
            );
            ensure!(
                self.repeat != "weekdays" || a.weekday().number_from_monday() <= 5,
                "La première date doit être un jour de semaine."
            );
            if !self.until.is_empty() {
                ensure!(
                    date(&self.until)? >= a.date(),
                    "Fin de série antérieure au début."
                );
            }
        }
        if !self.task_id.is_empty() {
            ensure!(
                self.kind == "task",
                "Un lien de tâche exige un bloc de tâche."
            );
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Series {
    pub base: Event,
    // L'identité d'une occurrence reste son jour d'origine, même après déplacement.
    // Une entrée nulle correspond à une occurrence retirée.
    pub exceptions: BTreeMap<String, Option<Event>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Task {
    #[serde(default)]
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub project: String,
    pub minutes: i64,
    #[serde(default)]
    pub due: String,
    #[serde(default = "normal")]
    pub priority: u8,
    #[serde(default)]
    pub min_block: i64,
    #[serde(default)]
    pub done: bool,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub reminders: Vec<Reminder>,
    #[serde(default)]
    pub completed_minutes: i64,
}
fn normal() -> u8 {
    2
}
impl Task {
    pub fn check(&mut self) -> Result<()> {
        common(&mut self.title, &self.notes, &self.reminders)?;
        ensure!(
            self.project.len() <= 1024 && !self.project.chars().any(char::is_control),
            "Nom de projet invalide."
        );
        ensure!(
            (1..=525_600).contains(&self.minutes)
                && (0..=self.minutes).contains(&self.min_block)
                && (0..=self.minutes).contains(&self.completed_minutes),
            "Durée, avancement ou taille de bloc incorrects."
        );
        ensure!(
            (1..=3).contains(&self.priority),
            "Choisis une priorité de 1 à 3."
        );
        if !self.due.is_empty() {
            date(&self.due)?;
        }
        Ok(())
    }
    pub fn remaining(&self, reserved: i64) -> i64 {
        if self.done {
            0
        } else {
            (self.minutes - self.completed_minutes - reserved).max(0)
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Agenda {
    pub events: BTreeMap<String, Series>,
    pub tasks: BTreeMap<String, Task>,
    pub settings: Settings,
}
impl Default for Agenda {
    fn default() -> Self {
        Self {
            events: BTreeMap::new(),
            tasks: BTreeMap::new(),
            settings: Settings::initial(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "entity", content = "value", rename_all = "camelCase")]
pub(super) enum Record {
    Event(Series),
    Task(Task),
    Settings(Settings),
}
impl Agenda {
    pub fn install(&mut self, id: &str, record: Option<Record>) -> Result<()> {
        match record {
            Some(Record::Event(s)) if s.base.id == id && crate::storage::valid_id(id) => {
                self.events.insert(id.into(), s);
            }
            Some(Record::Task(t)) if t.id == id && crate::storage::valid_id(id) => {
                self.tasks.insert(id.into(), t);
            }
            Some(Record::Settings(p)) if id == "settings" => self.settings = p,
            None if id != "settings" => {
                self.events.remove(id);
                self.tasks.remove(id);
            }
            _ => bail!("Identifiant d’agenda incohérent."),
        }
        Ok(())
    }
    pub fn record(&self, id: &str) -> Option<Record> {
        if id == "settings" {
            Some(Record::Settings(self.settings.clone()))
        } else if let Some(t) = self.tasks.get(id) {
            Some(Record::Task(t.clone()))
        } else {
            self.events.get(id).cloned().map(Record::Event)
        }
    }
}
