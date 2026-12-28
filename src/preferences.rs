//! Les préférences éditables restent séparées de la navigation du chat.
//! Une mission emporte seulement les consignes et le réglage qui la concernent.
use crate::{
    model::Model,
    storage::{Mode, Settings, Storage, Turn},
};
use anyhow::{Context, Result, ensure};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};

// Zéro représente le choix « Auto » dans le profil. Le serveur reçoit toujours
// une taille réelle, y compris à la reprise d’une ancienne conversation.
pub const AUTO_CONTEXT: u32 = 0;
pub const MAX_CONTEXT: u32 = 262_144;
pub(crate) const CONTEXTS: [u32; 7] = [4096, 8192, 16_384, 32_768, 65_536, 131_072, MAX_CONTEXT];

pub(crate) fn valid_context(context: u32) -> bool {
    context == AUTO_CONTEXT || CONTEXTS.contains(&context)
}

pub fn context_limit(context: u32) -> u32 {
    if context == AUTO_CONTEXT {
        MAX_CONTEXT
    } else {
        context
    }
}

// Je choisis un palier avant le chargement, en réservant la place des
// consignes, des sources et de la réponse. Le dimensionnement précis de chaque
// appel se fait ensuite sur la capacité que le moteur a réellement obtenue.
pub fn context_demand(t: &Turn, attachment_bytes: usize) -> u32 {
    let text = t.input.to_lowercase();
    let web =
        t.web && !t.local_only && crate::search::needs_assessment(&t.input, t.mode == Mode::Dev);
    // Une étude Web complète peut exploiter jusqu’à 24 sources. Je réserve
    // alors plus de place qu’à une comparaison ou une demande factuelle.
    let extensive = web
        && ([
            "approfond",
            "exhausti",
            "rapport complet",
            "étude complète",
            "comparatif complet",
            "guide complet",
            "en détail",
        ]
        .iter()
        .any(|term| text.contains(term))
            || crate::search::public_versions(&t.input).len() > 1);
    let deep = t.checkpoint.preferences.as_ref().is_some_and(|p| p.maximum)
        || [
            "rapport",
            "approfond",
            "exhausti",
            "en détail",
            "détaillé",
            "compare",
            "analyse",
        ]
        .iter()
        .any(|term| text.contains(term));
    let reserve = if extensive {
        32_768
    } else if deep || attachment_bytes > 0 {
        16_384
    } else if t.mode != Mode::Chat || web {
        12_288
    } else {
        6144
    };
    let bytes = t
        .input
        .len()
        .saturating_add(attachment_bytes)
        .saturating_add(t.memory.iter().map(|p| p.excerpt.len()).sum::<usize>());
    let demand = bytes.div_ceil(2).saturating_add(reserve);
    CONTEXTS
        .into_iter()
        .find(|&n| n as usize >= demand)
        .unwrap_or(MAX_CONTEXT)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Tuning {
    pub context: u32,
    pub cpu: bool,
    // Un identifiant vide laisse le choix à Vulkan. Je garde le booléen
    // historique pour les profils qui demandaient déjà le processeur seul.
    pub device: String,
    pub threads: u32,
    pub batch: u32,
    pub ubatch: u32,
    pub reserve_mib: u32,
    pub idle_minutes: u32,
    pub chat_tokens: u32,
    pub work_tokens: u32,
    pub dev_tokens: u32,
    pub reasoning_tokens: u32,
    pub temperature: f32,
    pub top_p: f32,
    pub top_k: u32,
    pub repeat_penalty: f32,
}
impl Default for Tuning {
    fn default() -> Self {
        Self {
            context: AUTO_CONTEXT,
            cpu: false,
            device: String::new(),
            threads: 6,
            batch: 256,
            ubatch: 128,
            reserve_mib: 0,
            idle_minutes: 6,
            chat_tokens: 0,
            work_tokens: 0,
            dev_tokens: 0,
            reasoning_tokens: 0,
            temperature: 0.45,
            top_p: 0.92,
            top_k: 32,
            repeat_penalty: 1.08,
        }
    }
}
impl Tuning {
    pub fn response_limit(&self, mode: Mode) -> u32 {
        match mode {
            Mode::Chat => self.chat_tokens,
            Mode::Work => self.work_tokens,
            Mode::Dev => self.dev_tokens,
        }
    }

    pub(crate) fn reserve(&self, model: Model) -> u64 {
        match (self.reserve_mib, model) {
            (0, Model::Large) => 1792,
            (0, Model::Small | Model::Light) => 1024,
            (n, _) => n.into(),
        }
    }

    pub(crate) fn validate(&self) -> Result<()> {
        ensure!(valid_context(self.context), "Contexte incompatible.");
        ensure!(
            self.device.is_empty()
                || !self.cpu
                    && self
                        .device
                        .strip_prefix("Vulkan")
                        .is_some_and(|id| id.parse::<u8>().is_ok_and(|n| n.to_string() == id)),
            "Choix de carte Vulkan incompatible."
        );
        ensure!(
            (1..=64).contains(&self.threads),
            "Choisir entre 1 et 64 fils CPU."
        );
        ensure!(
            [self.batch, self.ubatch]
                .into_iter()
                .all(|n| n.is_power_of_two() && (32..=1024).contains(&n))
                && self.ubatch <= self.batch,
            "Le lot et le sous-lot doivent être des puissances de deux entre 32 et 1 024, avec le sous-lot inférieur ou égal au lot."
        );
        ensure!(
            self.reserve_mib == 0 || (512..=8192).contains(&self.reserve_mib),
            "Réserve vidéo hors limites (Auto ou 512 à 8 192 Mio)."
        );
        ensure!(
            self.idle_minutes <= 120,
            "Délai de libération limité à 120 minutes."
        );
        ensure!(
            [self.chat_tokens, self.work_tokens, self.dev_tokens]
                .into_iter()
                .all(|n| n == 0 || (64..=32768).contains(&n)),
            "Longueur de réponse hors limites (Auto ou 64 à 32 768 jetons)."
        );
        ensure!(
            self.reasoning_tokens == 0 || (64..=12288).contains(&self.reasoning_tokens),
            "Réflexion hors limites (Auto ou 64 à 12 288 jetons)."
        );
        ensure!(
            (0.05..=1.2).contains(&self.temperature)
                && (0.1..=1.).contains(&self.top_p)
                && (1..=100).contains(&self.top_k)
                && (1.0..=1.3).contains(&self.repeat_penalty),
            "Valeurs de génération hors limites."
        );
        Ok(())
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    pub general: String,
    pub mode: String,
    pub tuning: Tuning,
    pub maximum: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Profiles {
    pub general: String,
    pub chat: String,
    pub work: String,
    pub dev: String,
    pub light: Tuning,
    pub small: Tuning,
    pub large: Tuning,
}

impl Default for Profiles {
    fn default() -> Self {
        Self {
            general:"Réponds dans la langue de la demande, en français par défaut. Sois précis, vivant et honnête. Commence par le résultat utile. Explique les termes difficiles, distingue les faits des hypothèses et indique ce qui reste incertain.".into(),
            chat:"Adopte un ton chaleureux et décontracté. Pour une question de fond, développe des paragraphes riches en explications et en exemples concrets. Relie les idées et donne les détails qui aident à comprendre. Reste direct pour une salutation ou une demande de réponse courte.".into(),
            work:"Travaille avec la rigueur d’un ingénieur. Décompose le problème, confronte les sources et explique les désaccords. Justifie les conclusions par des données vérifiables, en précisant les unités, les hypothèses, les limites et les prochaines vérifications utiles.".into(),
            dev:"Agis en ingénieur logiciel. Examine le projet et les contraintes avant de modifier le code. Préserve les changements existants, avance par étapes, écris du code maintenable, ajoute des tests de régression et distingue les vérifications réussies des contrôles restant à faire.".into(),
            light: Tuning::default(),
            small: Tuning::default(),
            large: Tuning { temperature:0.50,top_k:40,..Default::default() },
        }
    }
}

impl Profiles {
    pub fn tuning(&self, m: Model) -> &Tuning {
        match m {
            Model::Light => &self.light,
            Model::Small => &self.small,
            Model::Large => &self.large,
        }
    }
    pub(crate) fn tuning_mut(&mut self, m: Model) -> &mut Tuning {
        match m {
            Model::Light => &mut self.light,
            Model::Small => &mut self.small,
            Model::Large => &mut self.large,
        }
    }
    pub fn snapshot(&self, m: Model, mode: Mode, maximum: bool) -> Style {
        Style {
            general: self.general.clone(),
            mode: match mode {
                Mode::Chat => self.chat.clone(),
                Mode::Work => self.work.clone(),
                Mode::Dev => self.dev.clone(),
            },
            tuning: self.tuning(m).clone(),
            maximum,
        }
    }
    pub(crate) fn validate(&self) -> Result<()> {
        for s in [&self.general, &self.chat, &self.work, &self.dev] {
            ensure!(
                s.chars().count() <= 1800 && !s.contains('\0'),
                "Chaque consigne doit tenir dans 1 800 caractères et ne pas contenir de caractère nul."
            );
        }
        Model::ALL
            .into_iter()
            .try_for_each(|m| self.tuning(m).validate())
    }
    pub fn initial(prefs: &Settings, calibrated: Option<(Model, u32, bool)>) -> Self {
        let mut p = Self::default();
        if let Some((model, context, cpu)) = calibrated {
            let selected = p.tuning_mut(model);
            if valid_context(context) {
                selected.context = context
            }
            selected.cpu = cpu;
        }
        // Un choix déjà fait par la personne prime sur un essai d’installation.
        if let Some(m) = prefs.model {
            let selected = p.tuning_mut(m);
            selected.context = prefs.context;
            selected.cpu = prefs.cpu;
        }
        p
    }
}
impl Storage {
    pub fn profiles(&self, calibrated: Option<(Model, u32, bool)>) -> Result<Profiles> {
        let db = self.connect()?;
        let raw: Option<String> = db
            .query_row(
                "SELECT value FROM config WHERE key='profiles.v1'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(raw) = raw {
            let value: Profiles = serde_json::from_str(&raw)
                .context("Préférences IA illisibles, copie d’origine conservée")?;
            value.validate()?;
            return Ok(value);
        }
        let value = Profiles::initial(&self.settings()?, calibrated);
        db.execute(
            "INSERT OR IGNORE INTO config VALUES ('profiles.v1',?1)",
            [serde_json::to_string(&value)?],
        )?;
        Ok(value)
    }

    pub fn save_profiles(&self, p: &Profiles) -> Result<()> {
        p.validate()?;
        self.connect()?.execute(
            "INSERT OR REPLACE INTO config VALUES ('profiles.v1',?1)",
            [serde_json::to_string(p)?],
        )?;
        Ok(())
    }
}

// Je fixe un plafond par appel, sans relancer le serveur entre deux questions.
// Une tâche simple ne reçoit pas le même budget qu’un plan à plusieurs étapes.
pub fn effort(t: &Turn, context: u32, evidence: bool) -> u32 {
    if !t.thinking {
        return 0;
    }
    let server = crate::runtime::reasoning_budget(t.model, context);
    let ceiling = t
        .checkpoint
        .preferences
        .as_ref()
        .map(|p| p.tuning.reasoning_tokens)
        .filter(|&n| n > 0)
        .map_or(server, |n| n.min(server));
    if t.checkpoint.preferences.as_ref().is_some_and(|p| p.maximum) {
        return ceiling;
    }
    let text = t.input.to_lowercase();
    let complex = evidence
        || !t.attachments.is_empty()
        || t.input.chars().count() > 360
        || [
            "compare",
            "analyse",
            "explique en détail",
            "démontre",
            "diagnosti",
            "approfond",
            "vérifi",
            "corrig",
            "contradic",
            "étude ",
        ]
        .iter()
        .any(|needle| text.contains(needle));
    // Une opération courte n’a pas besoin d’occuper toute la fenêtre, même
    // lorsque la consigne précise la forme et la longueur de la réponse.
    let arithmetic = text.chars().any(|c| c.is_ascii_digit())
        && (["combien", "calcule", "calculer", "résultat de"]
            .iter()
            .any(|s| text.contains(s))
            || text
                .chars()
                .all(|c| c.is_ascii_digit() || c.is_whitespace() || "+-−*/×÷=,.()?".contains(c)));
    // Une réponse volontairement courte doit arriver vite, même avec la
    // réflexion active. Les comparaisons et les dossiers gardent leur budget.
    let concise = [
        "en une phrase",
        "en 1 phrase",
        "en une seule phrase",
        "réponds uniquement",
        "moins de 100 mots",
        "en trois mots",
        "en quelques mots",
        "réponse courte",
    ]
    .iter()
    .any(|term| text.contains(term))
        && t.input.chars().count() <= 350
        && ![
            "compare",
            "analyse",
            "détail",
            "contradic",
            "approfond",
            "démontre",
        ]
        .iter()
        .any(|word| text.contains(word));
    static OPERATION: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"\d\s*[-+−*/×÷]\s*\d").unwrap());
    let target = match (t.mode, complex, t.model) {
        // Un problème rédigé peut nécessiter plusieurs opérations ou le rappel
        // d'une quantité précédente, même si on attend seulement trois mots.
        (Mode::Chat, false, _)
            if arithmetic && OPERATION.is_match(&text) && text.split_whitespace().count() <= 12 =>
        {
            192
        }
        (Mode::Chat, false, _) if arithmetic => 640,
        (Mode::Chat | Mode::Work, _, _) if concise => 384,
        (Mode::Chat, false, _) if t.input.chars().count() < 90 => 384,
        (Mode::Chat, false, Model::Small | Model::Light) => 768,
        (Mode::Chat, false, Model::Large) => 1024,
        (_, true, Model::Small | Model::Light) => (context / 12).clamp(1792, 6144),
        (_, true, Model::Large) => (context / 10).clamp(2816, 8192),
        (_, false, Model::Small | Model::Light) => 1152,
        (_, false, Model::Large) => 1920,
    };
    target.min(ceiling)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gm_anciens_profils_et_validation_des_nouvelles_options() -> Result<()> {
        let initial: Tuning = serde_json::from_str(r#"{"cpu":true,"context":32768,"topK":29}"#)?;
        assert_eq!(
            initial,
            Tuning {
                cpu: true,
                context: 32768,
                top_k: 29,
                ..Default::default()
            }
        );
        assert_eq!(initial.reserve(Model::Large), 1792);
        assert_eq!(initial.reserve(Model::Small), 1024);
        assert_eq!(
            (
                initial.threads,
                initial.batch,
                initial.ubatch,
                initial.idle_minutes
            ),
            (6, 256, 128, 6)
        );
        let changed: Tuning = serde_json::from_value(serde_json::json!({
            "device":"Vulkan2","threads":64,"batch":1024,"ubatch":1024,
            "reserveMib":512,"idleMinutes":0,"reasoningTokens":12288,
            "chatTokens":64,"workTokens":32768,"devTokens":96
        }))?;
        changed.validate()?;
        assert_eq!(changed.reserve(Model::Large), 512);
        for invalid in [
            r#"{"device":"Vulkan0 --port 1"}"#,
            r#"{"device":"Vulkan01"}"#,
            r#"{"cpu":true,"device":"Vulkan0"}"#,
            r#"{"threads":0}"#,
            r#"{"threads":65}"#,
            r#"{"batch":33}"#,
            r#"{"ubatch":16}"#,
            r#"{"batch":32,"ubatch":64}"#,
            r#"{"batch":2048}"#,
            r#"{"idleMinutes":121}"#,
            r#"{"reserveMib":511}"#,
            r#"{"reserveMib":8193}"#,
            r#"{"reasoningTokens":12289}"#,
            r#"{"reasoningTokens":1}"#,
            r#"{"chatTokens":63}"#,
            r#"{"workTokens":32769}"#,
            r#"{"devTokens":32769}"#,
        ] {
            assert!(
                serde_json::from_str::<Tuning>(invalid)?.validate().is_err(),
                "{invalid}"
            );
        }
        assert!(serde_json::from_str::<Tuning>(r#"{"threadsInconnus":1}"#).is_err());
        Ok(())
    }

    #[test]
    fn gm_effort_et_longueur_trois_modeles_trois_modes_sept_paliers_et_auto() {
        for model in Model::ALL {
            for (mode, expected) in [(Mode::Chat, 128), (Mode::Work, 3000), (Mode::Dev, 7000)] {
                for context in CONTEXTS.into_iter().chain([AUTO_CONTEXT]) {
                    let mut turn =
                        Turn::new(String::new(), "Analyse en détail".into(), mode, model);
                    turn.thinking = true;
                    let mut style = Profiles::default().snapshot(model, mode, true);
                    style.tuning = Tuning {
                        context,
                        chat_tokens: 128,
                        work_tokens: 3000,
                        dev_tokens: 7000,
                        reasoning_tokens: 1152,
                        ..Default::default()
                    };
                    assert_eq!(style.tuning.response_limit(mode), expected);
                    turn.checkpoint.preferences = Some(style);
                    let loaded = if context == AUTO_CONTEXT {
                        context_demand(&turn, 0)
                    } else {
                        context
                    };
                    let server = crate::runtime::reasoning_budget(model, loaded);
                    assert_eq!(effort(&turn, loaded, true), 1152.min(server));
                    turn.thinking = false;
                    assert_eq!(effort(&turn, loaded, true), 0);
                }
            }
        }
    }

    #[test]
    fn contexte_automatique_et_paliers_persistes_par_modele() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let db = Storage::open(tmp.path())?;
        let mut profiles = db.profiles(None)?;
        assert_eq!(profiles.small.context, AUTO_CONTEXT);
        assert_eq!(context_limit(AUTO_CONTEXT), MAX_CONTEXT);
        for n in CONTEXTS.into_iter().chain([AUTO_CONTEXT]) {
            profiles.large.context = n;
            db.save_profiles(&profiles)?;
            assert_eq!(db.profiles(None)?, profiles);
            let settings = Settings {
                context: n,
                ..Default::default()
            };
            db.save_settings(&settings)?;
            assert_eq!(db.settings()?.context, n);
        }
        for n in [1, 20000, MAX_CONTEXT + 1, u32::MAX] {
            profiles.small.context = n;
            assert!(db.save_profiles(&profiles).is_err());
            let mut s = Settings {
                context: n,
                ..Default::default()
            };
            s.clean();
            assert_eq!(s.context, 8192);
        }
        Ok(())
    }

    #[test]
    fn estimation_du_palier_et_calcul_rapide() {
        let mut t = Turn::new(
            String::new(),
            "Combien font 17 × 6 ?".into(),
            Mode::Chat,
            Model::Small,
        );
        t.thinking = true;
        assert_eq!(context_demand(&t, 0), 8192);
        assert_eq!(context_demand(&t, usize::MAX), MAX_CONTEXT);
        assert!(context_demand(&t, 60_000) > 32768);
        for (text, expected) in [
            ("17 × 6 ?", 192),
            (
                "J’en enlève encore 8. Combien m’en reste-t-il et de quelle couleur ?",
                640,
            ),
            (
                "Je range 7 boîtes de 13 et donne 16 pions. Combien en reste-t-il ? Réponds uniquement en trois mots.",
                640,
            ),
        ] {
            t.input = text.into();
            assert_eq!(effort(&t, 32768, false), expected);
        }
        t.checkpoint.preferences = Some(Profiles::default().snapshot(t.model, t.mode, true));
        assert_eq!(
            effort(&t, 32768, false),
            crate::runtime::reasoning_budget(t.model, 32768)
        );
        assert!(effort(&t, 32768, false) > effort(&t, 8192, false));
        assert_eq!(context_demand(&t, 0), 32768);
        t.web = true;
        t.input = "Compare en détail les versions 3.25.0 et 3.26.0 de Path of Exile".into();
        assert_eq!(context_demand(&t, 0), 65_536);
        assert_eq!(context_demand(&t, 130_000), 131_072);
        assert_eq!(context_demand(&t, 300_000), MAX_CONTEXT);
    }

    #[test]
    fn migration_et_reglages_separes() -> Result<()> {
        let dir = tempfile::tempdir()?;
        assert_eq!(Storage::saved_model(dir.path()), None);
        assert!(!dir.path().join("issou.sqlite3").exists());
        let db = Storage::open(dir.path())?;
        let mut prefs = db.settings()?;
        assert!(prefs.thinking);
        prefs.model = Some(Model::Small);
        prefs.context = 16384;
        db.save_settings(&prefs)?;
        assert_eq!(Storage::saved_model(dir.path()), Some(Model::Small));
        let mut p = db.profiles(Some((Model::Large, 4096, true)))?;
        assert_eq!(p.small.context, 16384);
        assert!(p.large.cpu && p.large.context == 4096);
        p.general = "Conseil simple".into();
        p.work = "Dater les sources".into();
        db.save_profiles(&p)?;
        prefs.last = "a".repeat(24);
        db.save_settings(&prefs)?;
        let saved = Storage::open(dir.path())?.profiles(None)?;
        assert_eq!(p, saved);
        for model in Model::ALL {
            assert_eq!(saved.snapshot(model, Mode::Work, false).mode, p.work);
            for mode in [Mode::Chat, Mode::Dev] {
                let s = saved.snapshot(model, mode, false);
                assert_ne!(s.mode, p.work);
                assert_eq!(s.general, p.general);
            }
        }
        p.chat = "é".repeat(1801);
        assert!(db.save_profiles(&p).is_err());
        p.chat.clear();
        p.large.temperature = 3.;
        assert!(db.save_profiles(&p).is_err());
        assert_eq!(db.profiles(None)?, saved);
        Ok(())
    }

    #[test]
    fn la_concision_reduit_le_delai_sauf_en_reflexion_maximale() {
        for mode in [Mode::Chat, Mode::Work] {
            let mut t=Turn::new(String::new(),"Quelle est la hauteur de la tour Eiffel ? Cite les sources et réponds en une phrase.".into(),mode,Model::Small);
            t.thinking = true;
            assert_eq!(effort(&t, 16384, true), 384);
            t.input.push_str(" Compare les chiffres publiés.");
            assert!(effort(&t, 16384, true) > 384);
            t.checkpoint.preferences = Some(Profiles::default().snapshot(t.model, t.mode, true));
            assert_eq!(
                effort(&t, 16384, true),
                crate::runtime::reasoning_budget(t.model, 16384)
            );
        }
    }

    #[test]
    fn profil_4b_independant_apres_migration() -> Result<()> {
        let mut old = serde_json::to_value(Profiles::default())?;
        old.as_object_mut().unwrap().remove("light");
        old["small"]["context"] = 8192.into();
        let mut profiles: Profiles = serde_json::from_value(old)?;
        assert_eq!(profiles.light, Tuning::default());
        let before = profiles.clone();
        profiles.tuning_mut(Model::Light).context = 4096;
        profiles.validate()?;
        assert_eq!(
            profiles
                .snapshot(Model::Light, Mode::Chat, false)
                .tuning
                .context,
            4096
        );
        assert_eq!(profiles.small, before.small);
        assert_eq!(profiles.large, before.large);
        profiles.light.context = 7;
        assert!(profiles.validate().is_err());
        Ok(())
    }

    #[test]
    fn qualite_adaptative_et_arret() {
        for m in Model::ALL {
            for ctx in CONTEXTS {
                let mut t = Turn::new(String::new(), "Bonjour".into(), Mode::Chat, m);
                t.thinking = true;
                let quick = effort(&t, ctx, false);
                t.input = "Analyse les divergences".into();
                let deep = effort(&t, ctx, false);
                t.checkpoint.preferences = Some(Profiles::default().snapshot(m, Mode::Chat, true));
                let max = effort(&t, ctx, false);
                assert!(quick < deep && deep <= max && max + 600 < ctx / 2);
                t.thinking = false;
                assert_eq!(effort(&t, ctx, true), 0);
            }
        }
    }
}
