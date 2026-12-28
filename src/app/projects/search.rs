//! La recherche travaille uniquement sur les fichiers autorisés enregistrés.
//! Je renvoie un extrait par ligne, sans envoyer les sources au modèle.
use super::*;

const LIMIT: usize = 60;

fn validate(query: &str) -> Result<()> {
    ensure!(
        !query.trim().is_empty()
            && query.chars().count() <= 80
            && !query.chars().any(char::is_control),
        "Indique un texte de 1 à 80 caractères sur une seule ligne."
    );
    Ok(())
}

fn matches_in(project: &Project, query: &str, cancel: &CancellationToken) -> Result<Value> {
    validate(query)?;
    let sources = studio::extended::searchable_sources(project, cancel)?;
    let mut hits = Vec::new();
    for (path, body) in sources {
        ensure!(!cancel.is_cancelled(), "Recherche annulée.");
        // Les numéros doivent correspondre à l'éditeur qui normalise aussi les CR isolés.
        let normalized = body.replace("\r\n", "\n").replace('\r', "\n");
        for (i, line) in normalized.split('\n').enumerate() {
            let Some(pos) = line.find(query) else {
                continue;
            };
            if hits.len() == LIMIT {
                return Ok(json!({"hits":hits,"truncated":true}));
            }
            let start = line[..pos]
                .char_indices()
                .rev()
                .nth(39)
                .map_or(0, |(index, _)| index);
            let excerpt = format!(
                "{}{}",
                if start == 0 { "" } else { "…" },
                shorten(&line[start..], 160)
            );
            hits.push(json!({"path":path,"line":i+1,"excerpt":excerpt}));
        }
    }
    Ok(json!({"hits":hits,"truncated":false}))
}

pub(super) fn start(
    state: &Arc<State>,
    project: Project,
    query: &str,
    key: String,
    mut evt: Value,
) -> Result<()> {
    validate(query)?;
    let thread = field(&evt, "thread")?.to_owned();
    let token = state.reserve(&key, &thread)?;
    let state = state.clone();
    let query = query.to_owned();
    tokio::spawn(async move {
        let owner = state.clone();
        let result = tokio::task::spawn_blocking(move || -> Result<Value> {
            let found = matches_in(&project, &query, &token)?;
            ensure!(
                !token.is_cancelled() && owner.check_selection(&thread, &project.id)? == project,
                "Droits modifiés ou recherche annulée."
            );
            Ok(found)
        })
        .await
        .context("La recherche a été interrompue.")
        .and_then(|v| v);
        state.release(&key);
        match result {
            Ok(found) => {
                evt["success"] = json!(true);
                evt["results"] = found;
            }
            Err(e) => {
                evt["success"] = json!(false);
                evt["error"] = json!(format!("{e:#}"));
            }
        }
        state.bridge.send(evt);
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn recherche_litterale_sur_disque_et_droits() -> Result<()> {
        let d = tempfile::tempdir()?;
        let profile = d.path().join("Profil");
        let project = d.path().join("Premier/Atelier");
        let other = d.path().join("Second/Atelier");
        for p in [&profile, &project, &other] {
            fs::create_dir_all(p)?;
        }
        let mut p = Project::open(&profile, &project)?;
        let second = Project::open(&profile, &other)?;
        assert_ne!(p.id, second.id);
        let token = CancellationToken::new();
        fs::create_dir_all(project.join("src/outils"))?;
        fs::write(
            project.join("src/outils/é.rs"),
            format!("abc\r\nligne\rligne\n{}é.[123] fin", "ô".repeat(850)),
        )?;
        fs::write(project.join(".env"), "é.[123]")?;
        fs::write(
            project.join("trop-long.rs"),
            format!("é.[123]{}", "x".repeat(1_048_576)),
        )?;
        fs::write(other.join("autre.rs"), "é.[123]")?;
        let hits = matches_in(&p, "é.[123]", &token)?;
        assert_eq!(hits["hits"].as_array().unwrap().len(), 1);
        assert_eq!(hits["hits"][0]["line"], 4);
        assert_eq!(hits["hits"][0]["path"], "src/outils/é.rs");
        let excerpt = hits["hits"][0]["excerpt"].as_str().unwrap();
        assert!(excerpt.contains("é.[123]") && excerpt.chars().count() < 170);
        assert!(
            matches_in(&p, "É.[123]", &token)?["hits"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        p.grant(&profile, &other)?;
        let hits = matches_in(&p, "é.[123]", &token)?;
        assert_eq!(hits["hits"].as_array().unwrap().len(), 2);
        assert_eq!(hits["hits"][0]["path"], format!("@{}/autre.rs", second.id));
        let outdated = p.clone();
        p.revoke(&profile, &second.id)?;
        assert!(matches_in(&outdated, "é.[123]", &token).is_err());
        assert_eq!(
            matches_in(&p, "é.[123]", &token)?["hits"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        fs::rename(&project, d.path().join("deplace"))?;
        assert!(matches_in(&p, "é.[123]", &token).is_err());
        Ok(())
    }

    #[test]
    fn recherche_bornee_annulable_et_validation() -> Result<()> {
        let d = tempfile::tempdir()?;
        let profile = d.path().join("Profil");
        let project = d.path().join("Dossier");
        fs::create_dir(&profile)?;
        fs::create_dir(&project)?;
        let p = Project::open(&profile, &project)?;
        let token = CancellationToken::new();
        for n in [60, 61] {
            fs::write(project.join("a.rs"), "foo foo\n".repeat(n))?;
            let result = matches_in(&p, "foo", &token)?;
            assert_eq!(result["hits"].as_array().unwrap().len(), 60);
            assert_eq!(result["truncated"], n == 61);
        }
        for query in ["", "  ", "abc\n", "abc\t", &"a".repeat(81)] {
            assert!(matches_in(&p, query, &token).is_err());
        }
        token.cancel();
        assert!(matches_in(&p, "foo", &token).is_err());
        Ok(())
    }
}
