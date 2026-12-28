//! Adaptateur SAPI natif. Aucun moteur de dictée Web, aucun fichier audio.
use super::{Dictation, HELP, Speech};
use crate::platform::wide;
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use windows::{
    Win32::{
        Foundation::S_OK,
        Media::Speech::*,
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
            CoTaskMemFree, CoUninitialize,
        },
    },
    core::{IUnknown, Interface, PCWSTR, PWSTR},
};
use winreg::{RegKey, enums::HKEY_LOCAL_MACHINE};

const TICK_MS: u32 = 40;
const MAX_SPEAK: Duration = Duration::from_secs(300);

pub(super) struct Apartment;

impl Apartment {
    pub(super) fn new() -> Result<Self> {
        // L’appel et le nettoyage se font sur le même thread bloquant.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

pub(super) enum Engine {
    Input,
    Output,
}

pub(super) struct Component {
    id: String,
    pub(super) name: String,
}

impl Engine {
    fn accepts(&self, vendor: &str, language: &str, class: &str) -> bool {
        // Je limite le choix aux moteurs de bureau Microsoft installés en local.
        // Une voix tierce inscrite dans SAPI pourrait utiliser un service distant.
        let expected = match self {
            Self::Input => "{DAC9F469-0C67-4643-9258-87EC128C5941}",
            Self::Output => "{179F3D56-1B0B-42B2-A962-59B7EF59FE1B}",
        };
        class.eq_ignore_ascii_case(expected)
            && vendor.eq_ignore_ascii_case("Microsoft")
            && language
                .split(';')
                .any(|id| u16::from_str_radix(id.trim(), 16) == Ok(0x040c))
    }

    pub(super) fn installed(&self) -> Option<Component> {
        let folder = match self {
            Self::Input => r"SOFTWARE\Microsoft\Speech\Recognizers\Tokens",
            Self::Output => r"SOFTWARE\Microsoft\Speech\Voices\Tokens",
        };
        let tokens = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey(folder)
            .ok()?;
        for id in tokens.enum_keys().flatten() {
            let Ok(key) = tokens.open_subkey(&id) else {
                continue;
            };
            let Ok(attrs) = key.open_subkey("Attributes") else {
                continue;
            };
            let get = |name| attrs.get_value::<String, _>(name).unwrap_or_default();
            let class = key.get_value::<String, _>("CLSID").unwrap_or_default();
            if self.accepts(&get("Vendor"), &get("Language"), &class) {
                return Some(Component {
                    name: key.get_value("").unwrap_or_else(|_| get("Name")),
                    id: format!(r"HKEY_LOCAL_MACHINE\{folder}\{id}"),
                });
            }
        }
        None
    }

    fn token(&self) -> Result<ISpObjectToken> {
        let component = self.installed().context(HELP)?;
        let id = wide(component.id);
        unsafe {
            let token: ISpObjectToken =
                CoCreateInstance(&SpObjectToken, None, CLSCTX_INPROC_SERVER)?;
            token.SetId(PCWSTR::null(), PCWSTR(id.as_ptr()), false)?;
            Ok(token)
        }
    }
}

fn speaker() -> Result<ISpVoice> {
    let token = Engine::Output.token()?;
    unsafe {
        let voice: ISpVoice = CoCreateInstance(&SpVoice, None, CLSCTX_INPROC_SERVER)?;
        voice.SetVoice(&token)?;
        Ok(voice)
    }
}

pub(super) fn speak(request: Speech<'_>, cancelled: impl Fn() -> bool) -> Result<Value> {
    let voice = speaker()?;
    let text = wide(request.text);
    unsafe {
        voice.SetRate(request.rate)?;
        voice.SetVolume(request.volume)?;
        if cancelled() {
            return Ok(json!({"cancelled":true}));
        }
        // Le texte de l’agenda ne doit pouvoir introduire ni SSML ni lien audio.
        voice
            .Speak(
                PCWSTR(text.as_ptr()),
                (SPF_ASYNC.0 | SPF_IS_NOT_XML.0) as u32,
                None,
            )
            .context("Lecture impossible. Vérifiez la sortie audio Windows.")?;
        let start = Instant::now();
        loop {
            if cancelled() || start.elapsed() >= MAX_SPEAK {
                voice.Speak(PCWSTR::null(), SPF_PURGEBEFORESPEAK.0 as u32, None)?;
                ensure!(cancelled(), "Durée de lecture dépassée.");
                return Ok(json!({"cancelled":true}));
            }
            // La projection Rust convertit S_FALSE en Ok(()). J’ai besoin de
            // distinguer l’expiration du délai de la fin réelle de la lecture.
            let status = (voice.vtable().WaitUntilDone)(voice.as_raw(), TICK_MS);
            status
                .ok()
                .context("La lecture vocale s’est interrompue.")?;
            if status == S_OK {
                return Ok(json!({"spoken":true}));
            }
        }
    }
}

pub(super) fn listen(cancelled: impl Fn() -> bool) -> Result<Value> {
    let token = Engine::Input.token()?;
    let microphone: ISpMMSysAudio =
        unsafe { CoCreateInstance(&SpMMAudioIn, None, CLSCTX_INPROC_SERVER) }
            .context("Aucun microphone accessible. Vérifiez les autorisations Windows.")?;
    recognize(&token, microphone.cast()?, cancelled)
}

fn recognize(
    token: &ISpObjectToken,
    input: IUnknown,
    cancelled: impl Fn() -> bool,
) -> Result<Value> {
    // Le moteur privé est détruit à la fin de chaque demande. Je n’active pas
    // le service partagé de Windows et je ne demande pas de copie des sons.
    unsafe {
        let engine: ISpRecognizer =
            CoCreateInstance(&SpInprocRecognizer, None, CLSCTX_INPROC_SERVER)?;
        engine.SetRecognizer(token).context(HELP)?;
        engine.SetRecoState(SPRST_INACTIVE)?;
        for property in [
            SPPROP_ADAPTATION_ON,
            SPPROP_PERSISTED_BACKGROUND_ADAPTATION,
            SPPROP_PERSISTED_LANGUAGE_MODEL_ADAPTATION,
        ] {
            // Des versions antérieures du moteur ignorent ces options.
            let _ = engine.SetPropertyNum(property, 0);
        }
        engine
            .SetInput(&input, true)
            .context("Impossible d’ouvrir l’entrée audio Windows.")?;
        let context = engine.CreateRecoContext()?;
        context.SetNotifyWin32Event()?;
        // Les deux bits réservés sont obligatoires dans le masque SPFEI de SAPI.
        let interest = [
            SPEI_RESERVED1,
            SPEI_RESERVED2,
            SPEI_PHRASE_START,
            SPEI_RECOGNITION,
            SPEI_FALSE_RECOGNITION,
            SPEI_END_SR_STREAM,
        ]
        .iter()
        .fold(0_u64, |bits, id| bits | (1_u64 << id.0));
        context.SetInterest(interest, interest)?;
        let grammar = context.CreateGrammar(1)?;
        grammar
            .LoadDictation(PCWSTR::null(), SPLO_STATIC)
            .context(HELP)?;
        if cancelled() {
            return Ok(json!({"cancelled":true}));
        }
        grammar.SetDictationState(SPRS_ACTIVE)?;
        engine.SetRecoState(SPRST_ACTIVE)
            .context("Microphone indisponible. Vérifiez son branchement et l’accès des applications de bureau dans Windows.")?;
        let result = read_utterance(&context, cancelled);
        let _ = engine.SetRecoState(SPRST_INACTIVE_WITH_PURGE);
        let _ = grammar.SetDictationState(SPRS_INACTIVE);
        result
    }
}

fn read_utterance(context: &ISpRecoContext, cancelled: impl Fn() -> bool) -> Result<Value> {
    let start = Instant::now();
    let mut sentence = Dictation::default();
    let mut finished = false;
    while !cancelled() {
        unsafe { context.WaitForNotifyEvent(TICK_MS)? };
        while let Some(event) = Event::next(context)? {
            match event.kind() {
                SPEI_PHRASE_START => sentence.speaking = true,
                SPEI_RECOGNITION => {
                    let (phrase, uncertain) = event.recognized()?;
                    sentence.speaking = false;
                    sentence.append(&phrase, uncertain, start.elapsed())?;
                }
                SPEI_FALSE_RECOGNITION => {
                    bail!("Je n’ai pas bien entendu. Répétez la demande ou écrivez-la.");
                }
                SPEI_END_SR_STREAM => {
                    // Si le périphérique s’arrête au milieu d’une phrase,
                    // aucune commande partielle ne peut être retenue.
                    ensure!(
                        !sentence.speaking && event.0.lParam.0 >= 0,
                        "Entrée audio interrompue. La dictée est annulée."
                    );
                    finished = true;
                }
                _ => {}
            }
        }
        if let Some(result) = sentence.result(start.elapsed(), finished)? {
            return Ok(result);
        }
    }
    Ok(json!({"cancelled":true}))
}

struct Event(SPEVENT);

// Une hésitation sur un seul petit mot (« je » dans « oui je confirme »,
// « à » devant l’heure) est fréquente même sur de l’audio propre. Je garde
// la relecture pour les chiffres, les noms, les actions et les négations.
fn minor_hesitation(phrase: f32, confidence: f32, word: &str) -> bool {
    (0.6..=1.).contains(&phrase)
        && (0.2..=1.).contains(&confidence)
        && matches!(
            word.trim().to_lowercase().as_str(),
            "je" | "à" | "le" | "la" | "les" | "du" | "de"
        )
}

impl Event {
    fn next(context: &ISpRecoContext) -> Result<Option<Self>> {
        let mut event = SPEVENT::default();
        let mut fetched = 0;
        unsafe { context.GetEvents(1, &mut event, &mut fetched)? };
        Ok((fetched == 1).then(|| Self(event)))
    }

    fn kind(&self) -> SPEVENTENUM {
        SPEVENTENUM(self.0._bitfield & 0xffff)
    }

    fn payload(&self) -> SPEVENTLPARAMTYPE {
        SPEVENTLPARAMTYPE(self.0._bitfield >> 16)
    }

    fn recognized(&self) -> Result<(String, bool)> {
        ensure!(
            self.kind() == SPEI_RECOGNITION && self.payload() == SPET_LPARAM_IS_OBJECT,
            "Résultat de dictée invalide."
        );
        let raw = self.0.lParam.0 as *mut std::ffi::c_void;
        unsafe {
            // La référence appartient à SPEVENT jusqu’à la fin de sa lecture.
            let result = ISpRecoResult::from_raw_borrowed(&raw).context("Résultat vocal vide.")?;
            let range = SPPR_ALL_ELEMENTS.0 as u32;
            let mut text = PWSTR::null();
            result.GetText(range, range, true, &mut text, None)?;
            ensure!(!text.is_null(), "Transcription vide.");
            let phrase = text.to_string();
            CoTaskMemFree(Some(text.0.cast()));
            let info = result.GetPhrase()?;
            let uncertain = if let Some(p) = info.as_ref() {
                let rule = &p.Base.Rule;
                let count = rule.ulCountOfElements as usize;
                // SAPI renvoie un bloc unique pour la règle et ses mots.
                let low = if rule.Confidence < 0
                    || p.Base.pElements.is_null()
                    || count == 0
                    || count > super::MAX_DICTATION
                {
                    true
                } else {
                    let mut weak = std::slice::from_raw_parts(p.Base.pElements, count)
                        .iter()
                        .filter(|word| word.ActualConfidence < 0);
                    weak.next().is_some_and(|word| {
                        count < 3
                            || weak.next().is_some()
                            || word.pszLexicalForm.is_null()
                            || !minor_hesitation(
                                rule.SREngineConfidence,
                                word.SREngineConfidence,
                                &word.pszLexicalForm.to_string().unwrap_or_default(),
                            )
                    })
                };
                CoTaskMemFree(Some(info.cast()));
                low
            } else {
                true
            };
            Ok((phrase?, uncertain))
        }
    }
}

impl Drop for Event {
    fn drop(&mut self) {
        // Même convention de propriété que SpClearEvent du SDK Windows.
        let raw = self.0.lParam.0 as *mut std::ffi::c_void;
        if !raw.is_null() {
            unsafe {
                match self.payload() {
                    SPET_LPARAM_IS_OBJECT | SPET_LPARAM_IS_TOKEN => drop(IUnknown::from_raw(raw)),
                    SPET_LPARAM_IS_STRING | SPET_LPARAM_IS_POINTER => CoTaskMemFree(Some(raw)),
                    _ => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composants_francais_de_bureau_uniquement() {
        let class = "{DAC9F469-0C67-4643-9258-87EC128C5941}";
        assert!(Engine::Input.accepts("Microsoft", "40C", class));
        assert!(Engine::Input.accepts("Microsoft", "409;040c", class));
        assert!(!Engine::Input.accepts("Microsoft", "409", class));
        assert!(!Engine::Output.accepts("Microsoft", "40C", class));
        assert!(!Engine::Input.accepts("Autre moteur", "40C", class));
        assert!(!Engine::Input.accepts("Microsoft", "40C", "Moteur inconnu"));
    }

    fn transcription_en_memoire(phrase: &str) -> Result<Value> {
        use windows::Win32::{
            Media::Audio::{WAVE_FORMAT_PCM, WAVEFORMATEX},
            System::Com::STREAM_SEEK_SET,
            UI::Shell::SHCreateMemStream,
        };
        use windows::core::GUID;
        const WAVE_FORMAT: GUID = GUID::from_u128(0xc31adbae_527f_4ff5_a230_f62bb61ff70c);
        // Je branche la synthèse directement sur un tampon PCM en mémoire.
        // Ni le micro ni les haut-parleurs ne servent de source ou de sortie.
        let stream: ISpStream = unsafe {
            let raw = SHCreateMemStream(None).context("Tampon PCM indisponible")?;
            let stream: ISpStream = CoCreateInstance(&SpStream, None, CLSCTX_INPROC_SERVER)?;
            let format = WAVEFORMATEX {
                wFormatTag: WAVE_FORMAT_PCM as u16,
                nChannels: 1,
                nSamplesPerSec: 16000,
                nAvgBytesPerSec: 32000,
                nBlockAlign: 2,
                wBitsPerSample: 16,
                cbSize: 0,
            };
            stream.SetBaseStream(&raw, &WAVE_FORMAT, &format)?;
            let voice = speaker()?;
            voice.SetOutput(&stream, false)?;
            let words = wide(phrase);
            voice.Speak(PCWSTR(words.as_ptr()), SPF_IS_NOT_XML.0 as u32, None)?;
            drop(voice);
            stream.Seek(0, STREAM_SEEK_SET, None)?;
            stream
        };
        recognize(&Engine::Input.token()?, stream.cast()?, || false)
    }

    #[test]
    #[ignore = "Nécessite la reconnaissance vocale et la voix françaises de bureau de Windows"]
    fn boucle_francaise_sapi_sans_peripherique() -> Result<()> {
        let _com = Apartment::new()?;
        let mut results = Vec::new();
        for phrase in [
            "Le rendez-vous est jeudi à quinze heures.",
            "Oui, je confirme.",
            "Mardi à dix heures trente.",
            "Le numéro est quarante-deux.",
        ] {
            let result = transcription_en_memoire(phrase);
            println!("{phrase} → {result:?}");
            results.push(result);
        }
        let mut texts = Vec::new();
        for result in results {
            let result = result?;
            assert!(result["uncertain"].is_boolean(), "{result}");
            texts.push(result["text"].as_str().unwrap_or("").to_lowercase());
        }
        let contains = |i: usize, variants: &[&str]| variants.iter().any(|v| texts[i].contains(v));
        assert!(
            contains(0, &["jeudi"]) && contains(0, &["quinze", "15"]),
            "{texts:?}"
        );
        assert!(contains(1, &["oui", "confirme"]), "{texts:?}");
        assert!(
            contains(2, &["dix", "10"]) && contains(2, &["trente", "30"]),
            "{texts:?}"
        );
        assert!(
            contains(3, &["quarante-deux", "quarante deux", "42"]),
            "{texts:?}"
        );
        Ok(())
    }

    #[test]
    fn les_mots_importants_restent_a_relire() {
        assert!(minor_hesitation(0.64, 0.26, "Je"));
        assert!(minor_hesitation(0.72, 0.32, "à"));
        assert!(!minor_hesitation(0.55, 0.32, "à"));
        assert!(!minor_hesitation(0.72, 0.06, "je"));
        for word in [
            "", "ne", "pas", "annule", "confirme", "42", "dix", "Marie", "et",
        ] {
            assert!(!minor_hesitation(0.72, 0.35, word));
        }
    }
}
