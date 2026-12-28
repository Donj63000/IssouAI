//! Qualification locale sur un profil jetable. Lancement séparé avec
//! cargo test --release performance_memoire -- --ignored --nocapture --test-threads=1
use super::{FOLDER, Library, MAX_BYTES, Selection};
use crate::{
    model::Model,
    platform,
    storage::{Mode, Storage, Turn},
};
use anyhow::{Context, Result, ensure};
use serde_json::json;
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};
use tokio_util::sync::CancellationToken;
use windows_sys::Win32::System::{
    ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
    Threading::{GetCurrentProcess, GetProcessIoCounters, IO_COUNTERS},
};

const COUNT: usize = 100;
const BYTES: usize = 10_486;
const INDEX: &str = "Mémoire interne/memoire-recherche.sqlite3";

fn metrics() -> Result<(u64, usize, usize)> {
    let mut memory = PROCESS_MEMORY_COUNTERS::default();
    let mut io = IO_COUNTERS::default();
    let size = std::mem::size_of_val(&memory) as u32;
    memory.cb = size;
    // Le pseudo-handle du processus courant reste valide durant les deux lectures.
    unsafe {
        let handle = GetCurrentProcess();
        if K32GetProcessMemoryInfo(handle, &mut memory, size) == 0
            || GetProcessIoCounters(handle, &mut io) == 0
        {
            return Err(std::io::Error::last_os_error().into());
        }
    }
    Ok((
        io.ReadTransferCount,
        memory.WorkingSetSize,
        memory.PeakWorkingSetSize,
    ))
}

fn sizes(dir: &Path) -> Result<u64> {
    let mut bytes = 0;
    for item in fs::read_dir(dir)? {
        let item = item?;
        let meta = item.metadata()?;
        bytes += if meta.is_dir() {
            sizes(&item.path())?
        } else {
            meta.len()
        };
    }
    Ok(bytes)
}

fn name(i: usize) -> String {
    format!(
        "Fiche{i:05}.{}",
        if i.is_multiple_of(2) { "md" } else { "txt" }
    )
}

fn dataset(folder: &Path, n: usize) -> Result<()> {
    fs::create_dir_all(folder)?;
    let detail = "Après l’étalonnage, le responsable contrôle les dimensions des pièces et renseigne le registre de fabrication. Une seconde vérification valide la série avant le conditionnement.\n".repeat(75);
    for i in 0..n {
        let mut text = format!(
            "# Produit{i:05}\nLe budget de Produit{i:05} est de {} euros. Lot{:03}.\n\n",
            1000 + i,
            i % 100
        );
        text.push_str(&detail);
        text.truncate(text.floor_char_boundary(BYTES));
        while text.len() < BYTES {
            text.push(' ')
        }
        fs::write(folder.join(name(i)), text)?;
    }
    Ok(())
}

fn query(lib: &Library, thread: &str, question: &str) -> Result<(Turn, Duration)> {
    let mut t = Turn::new(
        thread.to_owned(),
        question.to_owned(),
        Mode::Chat,
        Model::Small,
    );
    let cancel = CancellationToken::new();
    let start = Instant::now();
    lib.prepare(&mut t, &cancel)?;
    Ok((t, start.elapsed()))
}

fn updates(lib: &Library) -> Result<usize> {
    lib.with(false, |core| {
        Ok(core.index.as_ref().context("Index non chargé.")?.updated)
    })
}

fn warmed(lib: &Library, n: usize) -> Result<Duration> {
    let mut times = Vec::with_capacity(COUNT);
    for pass in 0..COUNT + 5 {
        let i = (pass * 2917 + 23) % n;
        let key = format!("Produit{i:05}");
        let group = format!("Lot{:03}", i % 100);
        let (question, expected) = match pass % 5 {
            0 => (format!("Quel est le budget de {key} ?"), key),
            1 => (format!("D’après mes fiches, quel tarif pour {key} ?"), key),
            2 => (format!("Quelle est la référence de {group} ?"), group),
            3 => (format!("Prix de {key} dans mes notes"), key),
            _ => (format!("Quelle somme pour {key} ?"), key),
        };
        let (turn, elapsed) = query(lib, "", &question)?;
        ensure!(
            turn.memory.iter().any(|p| p.excerpt.contains(&expected)),
            "Aucun passage attendu pour {question} parmi {n} fiches."
        );
        if pass >= 5 {
            times.push(elapsed);
        }
    }
    ensure!(
        updates(lib)? == 0,
        "Les fiches inchangées ont été réindexées."
    );
    times.sort_unstable();
    let median = (times[49] + times[50]) / 2;
    let p95 = times[94];
    println!(
        "MEMOIRE {}",
        json!({"fiches":n,"chauffe":5,"requetes":COUNT,
        "mediane_ms":median.as_secs_f64()*1000.0,"p95_ms":p95.as_secs_f64()*1000.0,
        "maximum_ms":times[99].as_secs_f64()*1000.0,
        "au_plus_500ms":times.iter().filter(|t|**t<=Duration::from_millis(500)).count()})
    );
    Ok(p95)
}

fn update_one(lib: &Library, folder: &Path) -> Result<()> {
    let src = folder.join(name(0));
    let end = folder.join("Nouveau tarif.md");
    let (before, _) = query(lib, "", "Budget de Produit00000")?;
    let old = before.memory.first().context("Fiche témoin absente.")?;
    fs::write(
        &src,
        "Le budget de Produit00000 est désormais de 875 euros.\n",
    )?;
    let (after, elapsed) = query(lib, "", "Budget de Produit00000")?;
    let changed = updates(lib)?;
    ensure!(
        changed == 1
            && after
                .memory
                .iter()
                .any(|p| p.id == old.id && p.rev != old.rev && p.excerpt.contains("875 euros")),
        "Modification mal détectée ({changed} fiches réindexées)."
    );
    fs::rename(&src, &end)?;
    let (renamed, delay) = query(lib, "", "Budget de Produit00000")?;
    let moved = updates(lib)?;
    ensure!(
        moved == 1
            && renamed
                .memory
                .iter()
                .any(|p| p.id == old.id && p.title.contains("Nouveau tarif.md")),
        "Renommage mal détecté ({moved} fiches réindexées)."
    );
    fs::remove_file(end)?;
    let (removed, expiry) = query(lib, "", "Budget de Produit00000")?;
    ensure!(
        !removed.memory.iter().any(|p| p.id == old.id),
        "La fiche retirée reste accessible."
    );
    println!(
        "MEMOIRE {}",
        json!({"modification_ms":elapsed.as_millis(),"reindexees":changed,
        "renommage_ms":delay.as_millis(),"reindexees_apres_renommage":moved,"retrait_ms":expiry.as_millis()})
    );
    Ok(())
}

fn isolation(lib: &Library, root: &Path, folder: &Path) -> Result<()> {
    let thread = platform::id();
    let id = lib.with(false, |c| {
        Ok(c.entries
            .iter()
            .find(|f| f.dir && f.path == "Atelier")
            .unwrap()
            .id
            .clone())
    })?;
    lib.select_thread(
        &thread,
        &Selection {
            mode: "custom".into(),
            ids: vec![id],
        },
    )?;
    for i in 1..=4 {
        fs::write(
            folder.join(format!("Menthe{i}.txt")),
            format!("Dosage de Menthebleue pour le dessert {i}."),
        )?;
    }
    let ask = || -> Result<Vec<(String, String, usize, usize)>> {
        let (t, _) = query(lib, &thread, "Quel dosage de Menthebleue ?")?;
        Ok(t.memory
            .into_iter()
            .map(|p| (p.id, p.rev, p.first_byte, p.last_byte))
            .collect())
    };
    let allowed = ask()?;
    ensure!(allowed.len() == 4, "Corpus de contrôle incomplet.");
    let outside = root.join(FOLDER).join("Hors sélection");
    fs::create_dir(&outside)?;
    for i in 0..2000 {
        fs::write(
            outside.join(format!("Menthebleue-{i}.md")),
            "# Dosage Menthebleue\nDosage Menthebleue, valeur confidentielle.",
        )?;
    }
    let observed = ask()?;
    ensure!(
        allowed == observed,
        "Les fiches exclues ont changé l'ordre des renvois autorisés."
    );
    ensure!(
        updates(lib)? == 2000,
        "Le corpus exclu du fil doit bien être présent dans l'index."
    );
    println!(
        "MEMOIRE {}",
        json!({"hors_selection":2000,"renvois_identiques":allowed.len()})
    );
    Ok(())
}

fn large_file(lib: &Library, folder: &Path) -> Result<()> {
    let mut body = "Échantillon de vérification.\n".repeat(36_000);
    body.truncate(body.floor_char_boundary(MAX_BYTES / 2));
    body.push_str("\n\nLe dosage de Coriandreviolette est de 45 grammes.\n\n");
    body.push_str(&"Annexe technique.\n".repeat(60_000));
    body.truncate(MAX_BYTES);
    ensure!(
        body.len() == MAX_BYTES,
        "Taille du fichier de qualification incorrecte."
    );
    fs::write(folder.join("Fiche volumineuse.txt"), body)?;
    let (turn, elapsed) = query(lib, "", "Quel dosage de Coriandreviolette ?")?;
    ensure!(
        updates(lib)? == 1
            && turn.memory.iter().any(|p| p.excerpt.contains("45 grammes")
                && p.first_byte < MAX_BYTES / 2 + 100
                && p.last_byte >= MAX_BYTES / 2),
        "Le passage central de la fiche de 2 Mo est absent."
    );
    println!(
        "MEMOIRE {}",
        json!({"octets_grosse_fiche":MAX_BYTES,"ajout_et_recherche_ms":elapsed.as_millis()})
    );
    Ok(())
}

#[test]
#[ignore = "Qualification séparée, profil temporaire d'environ 100 Mio de texte"]
fn performance_memoire() -> Result<()> {
    let mut worst = Duration::ZERO;
    for n in [100, 1000, 10_000] {
        let profile = tempfile::tempdir()?;
        let root = profile.path();
        let db = Storage::open(root)?;
        let folder = root.join(FOLDER).join("Atelier");
        dataset(&folder, n)?;
        let lib = Library::new(root, db.clone());
        let (read, _, _) = metrics()?;
        let (first, elapsed) = query(&lib, "", "Budget de Produit00000")?;
        let (total, ram, peak) = metrics()?;
        ensure!(
            updates(&lib)? == n && !first.memory.is_empty(),
            "Indexation initiale incomplète à {n} fiches."
        );
        println!(
            "MEMOIRE {}",
            json!({"fiches":n,"texte_octets":BYTES*n,"construction_et_premiere_recherche_ms":elapsed.as_millis(),
            "lectures_processus_octets":total.saturating_sub(read),"memoire_residente_octets":ram,"pic_processus_octets":peak,
            "stockage_interne_octets":sizes(&root.join("Mémoire interne"))?,"profil_octets":sizes(root)?})
        );
        worst = worst.max(warmed(&lib, n)?);
        if n == 10_000 {
            update_one(&lib, &folder)?;
            isolation(&lib, root, &folder)?;
            large_file(&lib, &folder)?;
            let (before, _) = query(&lib, "", "Quel dosage de Coriandreviolette ?")?;
            drop(lib);
            // Seul le fichier de recherche de ce profil jetable est retiré.
            fs::remove_file(root.join(INDEX))?;
            let reopened = Library::new(root, db);
            let (after, elapsed) = query(&reopened, "", "Quel dosage de Coriandreviolette ?")?;
            ensure!(
                before.memory == after.memory && !after.memory.is_empty(),
                "La reconstruction a altéré les références."
            );
            let rebuilt = updates(&reopened)?;
            ensure!(
                rebuilt == n + 2004,
                "Reconstruction incomplète ({rebuilt} fiches)."
            );
            println!(
                "MEMOIRE {}",
                json!({"reconstruction_ms":elapsed.as_millis(),"fiches_reconstruites":rebuilt})
            );
        }
    }
    ensure!(
        worst <= Duration::from_millis(500),
        "Objectif p95 dépassé : {worst:?}."
    );
    Ok(())
}
