//! Mesure de bout en bout sur le modèle de développement. Les quatre cas
//! passent par le même serveur chaud et par un fil vierge à chaque demande.
use super::*;
use crate::{
    agent::Agent,
    bridge, model,
    runtime::Engine,
    storage::{Mode, Storage, Turn},
};
use anyhow::{Result, ensure};
use serde_json::json;
use std::{
    sync::{Arc, OnceLock},
    time::Instant,
};
use tokio_util::sync::CancellationToken;

#[tokio::test]
#[ignore = "Mesure Vulkan sur le modèle local installé, vingt demandes et une chauffe"]
async fn cout_memoire_9b() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Storage::open(dir.path())?;
    let lib = Library::new(dir.path(), db.clone());
    let mut cases = vec![Selection {
        mode: "off".into(),
        ids: vec![],
    }];
    for (name, doc) in [
        ("Vide", ""),
        ("Sans résultat", "La compote contient 120 g de sucre."),
        ("Utile", "Un centimètre correspond à 10 millimètres."),
    ] {
        command(&lib, &json!({"op":"mkdir","path":name}))?;
        let e = lib.with(false, |c| {
            Ok(c.entries.iter().find(|e| e.path == name).unwrap().clone())
        })?;
        cases.push(Selection {
            mode: "custom".into(),
            ids: vec![e.id],
        });
        if !doc.is_empty() {
            command(
                &lib,
                &json!({"op":"save","path":format!("{name}/fiche.md"),"text":doc}),
            )?;
        }
    }
    let cancel = CancellationToken::new();
    let mut engine = Engine::default();
    let mp = model::discover()?;
    ensure!(mp.model == model::Model::Small, "Sélectionner le 9B.");
    let load = Instant::now();
    let server = engine
        .ready_for(&mp, 8192, 8192, false, &cancel, Arc::new(|_| {}))
        .await?;
    println!(
        "{}",
        json!({"chargement_ms":load.elapsed().as_millis(),"contexte":server.context})
    );
    let mut times: [Vec<u128>; 4] = Default::default();
    let mut misses = Vec::new();
    for round in 0..=5 {
        for j in 0..4 {
            let i = if round % 2 == 0 { 3 - j } else { j };
            if round == 0 && i != 3 {
                continue;
            }
            let mut t=Turn::new("".into(),"Combien de millimètres vaut un centimètre ? Réponds avec un nombre en chiffres et l’unité, en une phrase.".into(),Mode::Chat,mp.model);
            t.checkpoint.preferences = Some(db.profiles(None)?.snapshot(mp.model, t.mode, false));
            lib.select_thread(&t.thread, &cases[i])?;
            db.begin(&t, "")?;
            let first = Arc::new(OnceLock::new());
            let stamp = first.clone();
            let mut b = bridge::mock();
            let start = Instant::now();
            b.emit = Arc::new(move |event| {
                if event["type"] == "delta"
                    && event["text"].as_str().is_some_and(|s| !s.trim().is_empty())
                {
                    let _ = stamp.set(start.elapsed().as_millis());
                }
            });
            ensure!(
                !lib.prepare(&mut t, &cancel)? && t.memory.len() == usize::from(i == 3),
                "Sélection inattendue pour le scénario {i}"
            );
            let local = start.elapsed().as_micros();
            let mut agent =
                Agent::new(server, &mut t, &cancel, &db, &b, dir.path(), String::new())?;
            agent.chat().await?;
            let good = t
                .answer
                .split(|c: char| !c.is_ascii_digit())
                .any(|n| n == "10")
                && (t.answer.contains("mm") || t.answer.contains("millimètre"))
                && (i != 3 || t.answer.contains("[M1]"));
            println!(
                "{}",
                json!({"serie":round,"cas":i,"local_us":local,"premier_ms":first.get(),"total_ms":start.elapsed().as_millis(),"appels":t.checkpoint.calls,"sortie":t.checkpoint.generated_tokens,"correct":good,"chiffre":t.answer.contains("10"),"renvoi":t.answer.contains("[M1]"),"unite":t.answer.contains("mm")||t.answer.contains("millimètre")})
            );
            if !good || first.get().is_none() {
                misses.push((round, i))
            }
            if round > 0 {
                times[i].push(first.get().copied().unwrap_or(u128::MAX))
            }
            t.status = "done".into();
            db.update(&t)?;
        }
    }
    let medians = times.map(|mut v| {
        v.sort_unstable();
        v[2]
    });
    println!("{}", json!({"medianes_ms":medians}));
    ensure!(
        misses.is_empty(),
        "Réponses incomplètes (série, scénario) · {misses:?}"
    );
    ensure!(
        medians[2] <= medians[0] + 300.max(medians[0] / 10),
        "Surcoût sans résultat à examiner."
    );
    Ok(())
}
