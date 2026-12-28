use super::*;

const PIECES: [&str; 3] = ["Éclairage.txt", "Matériaux.txt", "Caméra.txt"];
const DEBUT: &str = "# Rendus Blender\n\nLe rendu de la scène témoin dure 101 secondes [1].\n\nLe rendu de la dernière scène";
const FIN: &str = " dure 124 secondes [24].";
const FIN_LOCALE: &str =
    " dure 124 secondes [24].\n\nTon budget de rendu est de 180 secondes [M1].";

struct Redacteur {
    calls: AtomicUsize,
    local: bool,
}

impl Brain for Redacteur {
    fn context(&self) -> u32 {
        262_144
    }

    async fn generate(
        &self,
        p: &Prompt,
        _: &CancellationToken,
        mut chunk: impl FnMut(&str) + Send,
    ) -> Result<Answer> {
        let system = p.messages[0]["content"].as_str().unwrap();
        let task = p.messages[1]["content"].as_str().unwrap();
        let input = context::estimate(system) + context::estimate(task);
        assert!(input + p.max_tokens as usize + 128 <= self.context() as usize);
        let call = self.calls.fetch_add(1, Ordering::SeqCst);
        assert!(!task.contains("AtelierPrive"));
        assert_eq!(task.contains("180 secondes"), self.local && call > 0);
        if self.local && call > 0 {
            assert!(task.contains("[M1] Mon budget de rendu"));
        }
        let (text, truncated) = match call {
            0 => {
                assert!(p.schema.is_some());
                (r#"{"requete":"Blender documentation"}"#, false)
            }
            1 => {
                assert!(input > 131_072 && p.max_tokens >= 32_768);
                for (i, name) in PIECES.iter().enumerate() {
                    assert!(
                        task.contains(&format!("--- {} · {name}\n", i + 1)),
                        "Titre absent pour {name}"
                    );
                    assert!(
                        task.contains(&format!("Durées de rendu Blender au centre de {name}")),
                        "Passage central absent pour {name}"
                    );
                }
                for i in 1..=24 {
                    assert!(task.contains(&format!("[{i}] Mesure {i} ·")));
                    assert!(task.contains(&format!("dure {} secondes.", 100 + i)));
                }
                assert!(!task.contains("[25]"));
                (DEBUT, true)
            }
            2 => {
                assert!(task.contains(DEBUT));
                assert!(p.max_tokens > 0);
                (if self.local { FIN_LOCALE } else { FIN }, false)
            }
            _ => panic!("La rédaction devait s’arrêter à la fin de la suite"),
        };
        chunk(text);
        Ok(Answer {
            text: text.into(),
            truncated,
            ..Default::default()
        })
    }
}

#[tokio::test]
async fn grand_rapport_avec_trois_pieces_24_sources_et_suite() -> Result<()> {
    rapport(false).await
}

#[tokio::test]
async fn grand_rapport_avec_fiche_trois_pieces_24_sources_et_suite() -> Result<()> {
    rapport(true).await
}

async fn rapport(local: bool) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Storage::open(dir.path())?;
    let mut t = work();
    t.input =
        "Compare les durées de rendu Blender et cite les sources dans un rapport complet.".into();
    t.web = true;
    t.thinking = false;
    if local {
        t.input.push_str(" Rappelle aussi mon budget de rendu.");
        t.memory = vec![crate::knowledge::Passage {
            title: "AtelierPrive/recap.md".into(),
            start: 1,
            end: 1,
            priority: "smart".into(),
            excerpt: "Mon budget de rendu est de 180 secondes.".into(),
            ..Default::default()
        }];
    }
    t.attachments = PIECES.map(String::from).to_vec();
    db.begin(&t, "")?;
    let brain = Redacteur {
        calls: AtomicUsize::new(0),
        local,
    };
    let cancel = CancellationToken::new();
    let bridge = bridge::mock();
    let mut a = Agent::new(
        &brain,
        &mut t,
        &cancel,
        &db,
        &bridge,
        dir.path(),
        String::new(),
    )?;
    // Chaque pièce dépasse sa part de la fenêtre. La phrase utile se trouve loin des bords.
    let annexe = "Étalonnage de la lumière et de la géométrie.\n".repeat(1_500);
    let files = PIECES
        .iter()
        .map(|&name| {
            let text = format!("{annexe}Durées de rendu Blender au centre de {name}\n{annexe}");
            (name.into(), text)
        })
        .collect();
    a.prepare_documents(files).await?;
    // Je propose une page de trop pour vérifier le plafond et la stabilité des indices.
    a.fetch = Arc::new(|q, _| {
        assert!(!q.contains("AtelierPrive") && !q.contains("180"));
        Box::pin(async {
            let details = "Éclairage et réglages de la scène. ".repeat(215);
            Ok((1..=25)
                .map(|i| {
                    let scene = match i {
                        1 => "scène témoin",
                        24 => "dernière scène",
                        _ => "scène intermédiaire",
                    };
                    Source {
                        title: format!("Mesure {i}"),
                        url: format!("https://mesure{i}.org/rendu"),
                        excerpt: format!(
                            "Le rendu de la {scene} dure {} secondes. {details}",
                            100 + i
                        ),
                        read: true,
                        provider: "test".into(),
                    }
                })
                .collect())
        })
    });
    a.work(&[]).await?;
    assert_eq!(a.calls, 3);
    let saved = db.turn(&a.turn.id)?;
    assert!(saved.checkpoint.composed, "{}", saved.info);
    assert_eq!(saved.sources.len(), 24);
    let end = if local { FIN_LOCALE } else { FIN };
    assert_eq!(saved.answer, format!("{DEBUT}{end}"));
    assert_eq!(saved.memory.len(), usize::from(local));
    Ok(())
}
