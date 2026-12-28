use super::*;
use std::time::Duration;

#[test]
fn diagnostic_sans_micro_ni_son_et_statut_sans_ouverture() -> Result<()> {
    let status = run(&json!({"op":"voiceStatus"}), true)?;
    for (flag, name) in [("input", "inputName"), ("output", "outputName")] {
        assert_eq!(status[flag].as_bool(), Some(status[name].is_string()));
    }
    assert!(!status["help"].as_str().unwrap().is_empty());
    for op in ["listen", "speak", "indéfini"] {
        assert!(run(&json!({"op":op,"text":"Bonjour"}), true).is_err());
    }
    Ok(())
}

#[test]
fn un_arret_invalide_les_demandes_en_file_sans_ouvrir_l_audio() -> Result<()> {
    let before = epoch();
    assert_eq!(run(&json!({"op":"voiceStop"}), false)?["cancelled"], true);
    for op in ["listen", "speak"] {
        assert_eq!(
            run(
                &json!({"op":op,"text":"Bonjour","voiceEpoch":before}),
                false
            )?,
            json!({"cancelled":true})
        );
    }
    Ok(())
}

#[test]
fn la_dictée_n_envoie_pas_une_phrase_incomplète() -> Result<()> {
    let mut dictation = Dictation::default();
    assert_eq!(
        dictation.result(INITIAL_SILENCE, false)?.unwrap()["timeout"],
        true
    );
    dictation.speaking = true;
    assert_eq!(dictation.result(INITIAL_SILENCE, false)?, None);
    dictation.append(" Décale le rendez-vous ", false, Duration::from_secs(9))?;
    assert_eq!(dictation.result(Duration::from_secs(10), false)?, None);
    dictation.append("à quinze heures", true, Duration::from_secs(11))?;
    dictation.speaking = false;
    assert_eq!(dictation.result(Duration::from_secs(11), false)?, None);
    assert_eq!(
        dictation.result(Duration::from_secs(11) + PAUSE, false)?,
        Some(json!({"text":"Décale le rendez-vous à quinze heures","uncertain":true}))
    );
    assert!(dictation.result(MAX_LISTEN, false).is_err());
    assert!(dictation.append("", false, PAUSE).is_err());
    assert!(
        dictation
            .append(&"x".repeat(MAX_DICTATION), false, PAUSE)
            .is_err()
    );
    Ok(())
}

#[test]
fn une_phrase_nette_reste_valide_et_les_paramètres_sont_bornés() -> Result<()> {
    let mut dictation = Dictation::default();
    dictation.append("Quelle heure est-il ?", false, Duration::ZERO)?;
    let result = dictation.result(Duration::ZERO, true)?.unwrap();
    assert_eq!(result["uncertain"], false);
    let request = json!({"text":"  À 14 h  ","volume":150,"rate":-80});
    let speech = Speech::from_request(&request)?;
    assert_eq!(speech.text, "À 14 h");
    assert_eq!((speech.volume, speech.rate), (100, -5));
    for text in [
        " ".to_owned(),
        "x\0y".to_owned(),
        "é".repeat(MAX_SPEECH + 1),
    ] {
        assert!(Speech::from_request(&json!({"text":text})).is_err());
    }
    Ok(())
}
