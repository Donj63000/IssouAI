//! Voix du Planning. Les composants de langue Windows fonctionnent dans le
//! processus local. La vue ne reçoit jamais les échantillons du microphone.
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::sync::{
    Mutex,
    atomic::{AtomicU64, Ordering},
};
use std::time::Duration;

mod sapi;

const HELP: &str = "Dans les options de langue de Windows, ajoutez la reconnaissance vocale et la synthèse vocale du français (France), puis relancez Issou. L’écriture reste disponible.";
const MAX_SPEECH: usize = 2_500;
const MAX_DICTATION: usize = 4_000;
const INITIAL_SILENCE: Duration = Duration::from_secs(8);
const MAX_LISTEN: Duration = Duration::from_secs(40);
const PAUSE: Duration = Duration::from_millis(850);

// Je ne partage aucun objet COM entre les threads. L’arrêt invalide aussi les
// commandes qui attendent encore une place dans la file de travail.
static GENERATION: AtomicU64 = AtomicU64::new(1);
static AUDIO: Mutex<()> = Mutex::new(());

pub fn epoch() -> u64 {
    GENERATION.load(Ordering::Acquire)
}

pub fn stop() {
    GENERATION.fetch_add(1, Ordering::AcqRel);
}

/// Une sonnerie ne s'intercale ni dans la dictée ni dans la réponse.
pub(super) fn try_audio() -> Option<std::sync::MutexGuard<'static, ()>> {
    AUDIO.try_lock().ok()
}

#[derive(Default)]
struct Dictation {
    text: String,
    uncertain: bool,
    last_result: Option<Duration>,
    speaking: bool,
}

impl Dictation {
    fn append(&mut self, phrase: &str, uncertain: bool, at: Duration) -> Result<()> {
        let phrase = phrase.trim();
        ensure!(!phrase.is_empty(), "Aucune phrase reconnue. Réessayez.");
        if !self.text.is_empty() {
            self.text.push(' ');
        }
        self.text.push_str(phrase);
        ensure!(
            self.text.chars().count() <= MAX_DICTATION,
            "La dictée est trop longue. Reprenez-la avec des phrases plus courtes."
        );
        self.uncertain |= uncertain;
        self.last_result = Some(at);
        Ok(())
    }

    fn result(&self, elapsed: Duration, finished: bool) -> Result<Option<Value>> {
        ensure!(
            elapsed < MAX_LISTEN,
            "Durée de dictée dépassée. Aucune commande n’a été envoyée."
        );
        if let Some(last) = self.last_result {
            if finished || (!self.speaking && elapsed.saturating_sub(last) >= PAUSE) {
                return Ok(Some(json!({"text":self.text,"uncertain":self.uncertain})));
            }
        } else if finished || (!self.speaking && elapsed >= INITIAL_SILENCE) {
            return Ok(Some(json!({"text":"","timeout":true})));
        }
        Ok(None)
    }
}

struct Speech<'a> {
    text: &'a str,
    volume: u16,
    rate: i32,
}

impl<'a> Speech<'a> {
    fn from_request(req: &'a Value) -> Result<Self> {
        let text = req["text"].as_str().unwrap_or_default().trim();
        ensure!(
            !text.is_empty() && !text.contains('\0') && text.chars().count() <= MAX_SPEECH,
            "La lecture attend un texte de 1 à {MAX_SPEECH} caractères."
        );
        Ok(Self {
            text,
            volume: req["volume"].as_i64().unwrap_or(100).clamp(0, 100) as u16,
            rate: req["rate"].as_i64().unwrap_or(0).clamp(-5, 5) as i32,
        })
    }
}

pub fn status() -> Value {
    let input = sapi::Engine::Input.installed();
    let output = sapi::Engine::Output.installed();
    json!({
        "input":input.is_some(), "output":output.is_some(),
        "inputName":input.as_ref().map(|t| &t.name),
        "outputName":output.as_ref().map(|t| &t.name),
        "help":if input.is_some() && output.is_some() {
            "Modules français Windows détectés. Le microphone ne s’active que sur votre demande."
        } else { HELP }
    })
}

/// Appel bloquant réservé au thread de travail. Le test de présence et
/// l’annulation restent disponibles sans attendre la fin d’une lecture.
pub fn run(req: &Value, diagnostic: bool) -> Result<Value> {
    let op = req["op"].as_str().unwrap_or_default();
    match op {
        "voiceStatus" => return Ok(status()),
        "voiceStop" => {
            stop();
            return Ok(json!({"cancelled":true}));
        }
        "listen" | "speak" => {}
        _ => bail!("Action vocale inconnue."),
    }
    ensure!(
        !diagnostic,
        "Le diagnostic ne déclenche ni le microphone ni les haut-parleurs."
    );
    let expected = req["voiceEpoch"].as_u64().unwrap_or_else(epoch);
    let cancelled = || expected != epoch();
    let _audio = AUDIO.lock().unwrap_or_else(|e| e.into_inner());
    if cancelled() {
        return Ok(json!({"cancelled":true}));
    }
    let _com = sapi::Apartment::new().context("Le service vocal Windows ne répond pas.")?;
    let result = if op == "listen" {
        sapi::listen(cancelled)
    } else {
        sapi::speak(Speech::from_request(req)?, cancelled)
    };
    if cancelled() {
        return Ok(json!({"cancelled":true}));
    }
    result
}

#[cfg(test)]
mod tests;
