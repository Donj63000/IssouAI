//! Son d’interface très court, produit en mémoire. Le réglage de niveau agit
//! sur les échantillons de cette application et jamais sur le volume Windows.
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};
use windows::{
    Win32::Media::Audio::{PlaySoundW, SND_FLAGS, SND_MEMORY, SND_NODEFAULT},
    core::PCWSTR,
};

static GENERATION: AtomicU64 = AtomicU64::new(0);

fn wav(volume: u8, alarm: bool) -> Vec<u8> {
    const RATE: u32 = 16_000;
    let ms = if alarm { 780 } else { 260 };
    let samples = RATE * ms / 1000;
    let size = samples * 2;
    let mut buffer = Vec::with_capacity((44 + size) as usize);
    buffer.extend_from_slice(b"RIFF");
    buffer.extend_from_slice(&(36 + size).to_le_bytes());
    buffer.extend_from_slice(b"WAVEfmt ");
    buffer.extend_from_slice(&16u32.to_le_bytes());
    buffer.extend_from_slice(&1u16.to_le_bytes());
    buffer.extend_from_slice(&1u16.to_le_bytes());
    buffer.extend_from_slice(&RATE.to_le_bytes());
    buffer.extend_from_slice(&(2 * RATE).to_le_bytes());
    buffer.extend_from_slice(&2u16.to_le_bytes());
    buffer.extend_from_slice(&16u16.to_le_bytes());
    buffer.extend_from_slice(b"data");
    buffer.extend_from_slice(&size.to_le_bytes());
    for i in 0..samples {
        let t = (i % (RATE * 400 / 1000)) as f32 / RATE as f32;
        let gain = (t * 90.).min(1.) * (1. - t / 0.26).max(0.).powi(2);
        let tone = (t * std::f32::consts::TAU * 830.).sin();
        let sample = (tone * gain * volume.min(100) as f32 * 150.) as i16;
        buffer.extend_from_slice(&sample.to_le_bytes());
    }
    buffer
}

pub(super) fn ring(volume: u8, alarm: bool) {
    if volume == 0 {
        return;
    }
    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    let _ = std::thread::Builder::new()
        .name("planning-son".into())
        .spawn(move || {
            let Some(_audio) = crate::planning::voice::try_audio() else {
                return;
            };
            let bytes = wav(volume, alarm);
            if GENERATION.load(Ordering::SeqCst) != generation {
                return;
            }
            // Lecture synchrone dans ce fil uniquement. Le tampon reste donc
            // vivant jusqu’au retour de Windows, même en cas d’arrêt anticipé.
            unsafe {
                let _ = PlaySoundW(
                    PCWSTR(bytes.as_ptr().cast()),
                    None,
                    SND_MEMORY | SND_NODEFAULT,
                );
            }
            std::thread::sleep(Duration::from_millis(100));
        });
}

pub(super) fn stop() {
    GENERATION.fetch_add(1, Ordering::SeqCst);
    unsafe {
        let _ = PlaySoundW(PCWSTR::null(), None, SND_FLAGS(0));
    }
}

#[test]
fn les_tonalites_respectent_le_niveau_de_l_application() {
    let silence = wav(0, false);
    assert!(silence[44..].iter().all(|v| *v == 0));
    let amplitude = |volume| {
        wav(volume, false)[44..]
            .chunks_exact(2)
            .map(|pair| i16::from_le_bytes([pair[0], pair[1]]).unsigned_abs())
            .max()
            .unwrap()
    };
    assert!(amplitude(10) < amplitude(80));
    let alarm = wav(70, true);
    assert!(alarm.len() > silence.len());
    assert_eq!(&alarm[..4], b"RIFF");
    assert_eq!(
        u32::from_le_bytes(alarm[40..44].try_into().unwrap()) as usize,
        alarm.len() - 44
    );
}
