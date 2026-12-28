use super::*;

// Ces mesures sont limitées aux trois questions publiques du test, sur un profil vierge.
struct Observation<'a>(&'a Server);
impl Brain for Observation<'_> {
    fn context(&self) -> u32 {
        self.0.context()
    }
    async fn generate(
        &self,
        p: &Prompt,
        c: &CancellationToken,
        chunk: impl FnMut(&str) + Send,
    ) -> Result<Answer> {
        let start = Instant::now();
        let reply = self.0.ask(p, c, chunk).await?;
        println!(
            "{}",
            json!({"modele_ms":start.elapsed().as_millis(),"sortie":reply.tokens,
            "entree":reply.prompt_tokens,"jetons_s":reply.per_second,"texte_public":shorten(&reply.text,280)})
        );
        Ok(reply)
    }
}

// Je limite si nécessaire les appels réels avec ISSOU_WEB_TOURS=1 ou 2.
// Les relances reprennent le même fil dans une base vierge et temporaire.
#[tokio::test]
#[ignore = "Modèle local 9B et recherches Exa réelles, jusqu’à trois tours"]
async fn chat_version_reelle() -> Result<()> {
    let d = tempfile::tempdir()?;
    let db = Storage::open(d.path())?;
    let cancel = CancellationToken::new();
    let mut engine = Engine::default();
    let mp = model::discover()?;
    ensure!(mp.model == model::Model::Small, "Sélectionner le 9B");
    let count = std::env::var("ISSOU_WEB_TOURS")
        .unwrap_or_else(|_| "3".into())
        .parse::<usize>()?;
    ensure!(
        (1..=3).contains(&count),
        "ISSOU_WEB_TOURS doit valoir 1, 2 ou 3"
    );
    let load = Instant::now();
    let server = engine
        .ready_for(&mp, 0, 16384, false, &cancel, Arc::new(|_| {}))
        .await?;
    println!(
        "{}",
        json!({"chargement_ms":load.elapsed().as_millis(),"contexte":server.context()})
    );
    let mut thread = String::new();
    let mut failures = Vec::new();
    let cases = [
        (
            "Quel est le nom anglais de la ligue introduite dans Path of Exile 3.25.0 ? Réponds en une phrase.",
            "3.25.0",
            "settlers of kalguur",
        ),
        (
            "Et quel est le nom anglais de la ville à développer dans cette ligue ? Réponds en une phrase.",
            "3.25.0",
            "kingsmarch",
        ),
        (
            "Et pour la version 3.24.0, quel est le nom anglais de la ligue de Path of Exile ? Réponds en une phrase.",
            "3.24.0",
            "necropolis",
        ),
    ];
    for (i, (question, version, fact)) in cases.into_iter().take(count).enumerate() {
        let mut t = Turn::new(thread.clone(), question.into(), Mode::Chat, mp.model);
        t.web = true;
        t.checkpoint.preferences = Some(db.profiles(None)?.snapshot(mp.model, t.mode, false));
        db.begin(&t, &thread)?;
        thread = t.thread.clone();
        let first = Arc::new(std::sync::OnceLock::new());
        let stamp = first.clone();
        let mut b = bridge::mock();
        let start = Instant::now();
        b.emit = Arc::new(move |e| {
            assert_ne!(e["type"], "permission", "Demande d’autorisation inattendue");
            if e["type"] == "delta"
                && e["text"]
                    .as_str()
                    .is_some_and(|s| s.to_lowercase().contains(fact) && s.contains(']'))
            {
                let _ = stamp.set(start.elapsed().as_millis());
            }
        });
        let observer = Observation(server);
        let mut agent = Agent::new(&observer, &mut t, &cancel, &db, &b, d.path(), String::new())?;
        // J'observe l'appel normal à Exa et les lectures associées sans
        // modifier les requêtes, les délais ou les résultats de l'agent.
        let fetch = agent.fetch.clone();
        agent.fetch = Arc::new(move |query, cancel| {
            let fetch = fetch.clone();
            Box::pin(async move {
                let begin = Instant::now();
                let result = fetch(query.clone(), cancel).await;
                println!(
                    "{}",
                    json!({"termes_publics":query, "erreur":result.as_ref().err().map(ToString::to_string)})
                );
                let pages = result
                    .as_ref()
                    .map(|list| list.iter().filter(|s| s.read).count())
                    .ok();
                println!(
                    "{}",
                    json!({"tour":i+1, "appel_web_ms":begin.elapsed().as_millis(),
                    "pages_lues":pages, "resultats":result.as_ref().ok().map(Vec::len)})
                );
                result
            })
        });
        tokio::time::timeout(Duration::from_secs(180), agent.chat()).await??;
        drop(agent);
        let elapsed = start.elapsed().as_millis();
        t.status = (if t.info.is_empty() { "done" } else { "partial" }).into();
        db.update(&t)?;
        let quota = t.info.contains("Quota gratuit d’Exa atteint")
            || t.info.contains("Quota de recherche gratuit atteint");
        let mut confirmed = false;
        let mut sites = HashSet::new();
        let mut passages = Vec::new();
        for (n, s) in t.sources.iter().enumerate() {
            let url = search::public_url(&s.url)?;
            if s.read {
                sites.insert(search::site_key(&s.url));
            }
            if t.answer.contains(&format!("[{}]", n + 1)) {
                let visible = format!("{} {}", s.title, s.excerpt);
                let exact = search::matches_version(&visible, version);
                let found = visible.to_lowercase().contains(fact);
                confirmed |= exact && found;
                passages.push(json!({"ref":n+1,"site":url.host_str(),"lu":s.read,
                    "caracteres":s.excerpt.chars().count(),"version":exact,"fait":found}));
            }
        }
        let cp = &t.checkpoint;
        let scoped = !cp.queries.is_empty()
            && cp
                .queries
                .iter()
                .all(|q| search::matches_version(q, version));
        let correct = t.answer.to_lowercase().contains(fact);
        if !correct || !confirmed {
            for (idx, s) in t.sources.iter().enumerate() {
                println!(
                    "{}",
                    json!({"ref":idx+1,"titre":s.title,"lu":s.read,
                    "fait_dans_passage":s.excerpt.to_lowercase().contains(fact)})
                );
            }
            println!("{}", json!({"reponse":t.answer,"remarque":t.info}));
        }
        // Je journalise les indicateurs publics, sans historique ni corps de pages.
        println!(
            "{}",
            json!({"tour":i+1,"version":version,"premier_fait_cite_ms":first.get(),
            "total_ms":elapsed,"recherche_lecture_ms":cp.web_elapsed_ms,"recherches":cp.queries.len(),
            "version_dans_requetes":scoped,"appels_modele":cp.calls,"jetons":cp.generated_tokens,
            "sites_lus":sites.len(),"passages":t.sources.len(),"cites":passages,
            "quota":quota,"arret_web":cp.web_stopped,"fait_attendu":fact,"fait_repondu":correct,"preuve":confirmed})
        );
        ensure!(!quota, "Quota épuisé au tour {}", i + 1);
        if !scoped || !confirmed || !correct || first.get().is_none() || b.pending_test().is_some()
        {
            failures.push(i + 1);
        }
    }
    ensure!(failures.is_empty(), "Tours à examiner : {failures:?}");
    Ok(())
}

// La sortie brute peut contenir des données privées. Je ne publie que
// la présence du fait attendu et le type de citation avant vérification.
struct Verification<'a> {
    server: &'a Server,
    tour: usize,
    attendu: &'static str,
    draft: Mutex<String>,
}
impl Brain for Verification<'_> {
    fn context(&self) -> u32 {
        self.server.context()
    }
    async fn generate(
        &self,
        p: &Prompt,
        c: &CancellationToken,
        chunk: impl FnMut(&str) + Send,
    ) -> Result<Answer> {
        let reply = self.server.ask(p, c, chunk).await?;
        if p.schema.is_none() {
            self.draft.lock().unwrap().clone_from(&reply.text);
            let refs = reports::citations(&reply.text);
            let visible = p.messages[1]["content"]
                .as_str()
                .is_some_and(|s| s.to_lowercase().contains(self.attendu));
            println!(
                "{}",
                json!({"tour":self.tour,"fait_visible_modele":visible,
                "fait_genere":reply.text.to_lowercase().contains(self.attendu),
                "renvoi_local":refs.iter().any(|r|matches!(r,reports::Citation::Local(_))),
                "renvoi_web":refs.iter().any(|r|matches!(r,reports::Citation::Web(_))),
                "entree":reply.prompt_tokens,"sortie":reply.tokens})
            );
        }
        Ok(reply)
    }
}

// Une liste fermée de mots de la question et des relations publiques
// attendues. Les éléments marqués absents ne sont jamais journalisés bruts.
fn fragment_public(text: &str, expected: &str) -> Option<String> {
    let allowed:HashSet<_>="path of exile settlers kalguur kingsmarch necropolis \
        développement développer ville ligue anglais nom dans la le une cette est de du à s appelle \
        name english town city settlement league introduced added challenge establish build develop \
        called named known as the this is in a new".split_whitespace().collect();
    let normalized = text.to_lowercase();
    let words: Vec<_> = normalized
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let expected: Vec<_> = expected.split_whitespace().collect();
    let start = words
        .windows(expected.len())
        .position(|w| w == expected.as_slice())?;
    let fragment = &words[start.saturating_sub(10)..(start + expected.len() + 8).min(words.len())];
    Some(
        fragment
            .iter()
            .map(|w| if allowed.contains(*w) { *w } else { "…" })
            .collect::<Vec<_>>()
            .join(" "),
    )
}

#[test]
fn la_trace_des_issues_ne_livre_que_les_mots_publics() {
    let masked = fragment_public(
        "MarqueurPrive 42 C:/EssaiPrive/texte.md. The town of Kingsmarch 2027 [M1].",
        "kingsmarch",
    )
    .unwrap();
    assert!(masked.contains("the town of kingsmarch"));
    assert!(
        masked
            .split_whitespace()
            .all(|w| matches!(w, "…" | "the" | "town" | "of" | "kingsmarch"))
    );
    assert!(fragment_public("Le nom est absent.", "kingsmarch").is_none());
}

#[tokio::test]
#[ignore = "9B et recherches Exa réelles, avec deux fiches temporaires"]
async fn chat_version_memoire_reelle() -> Result<()> {
    scenario_memoire(true).await
}

#[tokio::test]
#[ignore = "9B local et extraits synthétiques fixes, sans service de recherche"]
async fn chat_version_memoire_hors_reseau() -> Result<()> {
    scenario_memoire(false).await
}

// Je peux rejouer les trois questions avec le même moteur et les mêmes
// contrôles lorsque le fournisseur est indisponible. Les extraits sont
// rédigés pour ce test, sur des domaines réservés et sans appel externe.
fn pages_temoin(version: &str) -> Vec<Source> {
    let subject = if version == "3.25.0" {
        "Settlers of Kalguur challenge league. Build the town of Kingsmarch."
    } else {
        "Necropolis challenge league. Explore the graveyard."
    };
    ["example.org", "example.net"]
        .into_iter()
        .map(|host| Source {
            title: "Path of Exile · Test de version".into(),
            url: format!("https://{host}/release/{version}"),
            excerpt: format!(
                "Content Update {version} · Path of Exile […] Content Update {version} … {subject}"
            ),
            read: true,
            provider: "test".into(),
        })
        .collect()
}

async fn scenario_memoire(internet: bool) -> Result<()> {
    use crate::knowledge::{Library, command, revalidate};
    use crate::reports::Citation;
    println!("{}", json!({"recherche_reelle":internet}));
    let d = tempfile::tempdir()?;
    let db = Storage::open(d.path())?;
    let lib = Library::new(d.path(), db.clone());
    let cancel = CancellationToken::new();
    let list = command(&lib, &json!({"op":"mkdir","path":"EssaiPrive"}))?;
    let folder = list["entries"]
        .as_array()
        .context("Catalogue absent")?
        .iter()
        .find(|e| e["path"] == "EssaiPrive")
        .context("Dossier absent")?;
    command(
        &lib,
        &json!({"op":"rules","id":folder["id"],"rules":{
            "web":true,"keywords":["Path of Exile","3.25.0","3.24.0"]
        }}),
    )?;
    for (version, amount) in [("3.25.0", 35), ("3.24.0", 42)] {
        let body = format!(
            "Path of Exile {version} · ligue et ville à développer.\nBudget personnel de {amount} divines. Personnage MarqueurPrive."
        );
        command(
            &lib,
            &json!({"op":"save","origin":"user","path":format!("EssaiPrive/Partie-{version}.md"),"text":body}),
        )?;
    }
    let mp = model::discover()?;
    ensure!(mp.model == model::Model::Small, "Sélectionner le 9B");
    let mut engine = Engine::default();
    let server = engine
        .ready_for(&mp, 0, 16384, false, &cancel, Arc::new(|_| {}))
        .await?;
    let mut thread = String::new();
    let mut failures = Vec::new();
    let cases = [
        (
            "Quel est le nom anglais de la ligue introduite dans Path of Exile 3.25.0 ? Réponds en une phrase.",
            "3.25.0",
            "settlers of kalguur",
        ),
        (
            "Et quel est le nom anglais de la ville à développer dans cette ligue ? Réponds en une phrase.",
            "3.25.0",
            "kingsmarch",
        ),
        (
            "Et pour la version 3.24.0, quel est le nom anglais de la ligue de Path of Exile ? Réponds en une phrase.",
            "3.24.0",
            "necropolis",
        ),
    ];
    let target = std::env::var("ISSOU_MEMOIRE_TOUR")
        .ok()
        .filter(|_| internet)
        .map(|s| s.parse::<usize>())
        .transpose()?;
    ensure!(
        target.is_none_or(|n| (1..=cases.len()).contains(&n)),
        "ISSOU_MEMOIRE_TOUR doit valoir 1, 2 ou 3."
    );
    for (i, (question, version, fact)) in cases.into_iter().enumerate() {
        let n = i + 1;
        if target.is_some_and(|k| k < n) {
            break;
        }
        let mut turn = Turn::new(thread.clone(), question.into(), Mode::Chat, mp.model);
        turn.web = true;
        turn.checkpoint.preferences = Some(db.profiles(None)?.snapshot(mp.model, turn.mode, false));
        db.begin(&turn, &thread)?;
        thread = turn.thread.clone();
        let start = Instant::now();
        ensure!(
            !lib.prepare(&mut turn, &cancel)? && !turn.local_only,
            "Sélection interrompue au tour {n}"
        );
        if target.is_some_and(|k| k > n) {
            // J'amorce le fil avec le vrai classement de la question
            // précédente, sans inventer de réponse ni contacter Exa.
            turn.status = "done".into();
            db.update(&turn)?;
            continue;
        }
        ensure!(
            !turn.memory.is_empty()
                && turn
                    .memory
                    .iter()
                    .all(|p| !p.id.is_empty() && search::matches_version(&p.excerpt, version))
                && turn.memory_terms.iter().any(|w| w == version)
                && turn
                    .memory_terms
                    .iter()
                    .any(|w| w.eq_ignore_ascii_case("Path of Exile"))
                && revalidate(d.path(), &turn),
            "Fiche ou droits non confirmés au tour {n}"
        );
        let local_ms = start.elapsed().as_millis();
        let first = Arc::new(std::sync::OnceLock::new());
        let stamp = first.clone();
        let mut b = bridge::mock();
        b.emit = Arc::new(move |e| {
            assert_ne!(e["type"], "permission", "Autorisation inattendue");
            if e["type"] == "delta"
                && e["text"]
                    .as_str()
                    .is_some_and(|s| s.to_lowercase().contains(fact) && s.contains(']'))
            {
                let _ = stamp.set(start.elapsed().as_millis());
            }
        });
        let observer = Verification {
            server,
            tour: n,
            attendu: fact,
            draft: Mutex::new(String::new()),
        };
        let mut agent = Agent::new(
            &observer,
            &mut turn,
            &cancel,
            &db,
            &b,
            d.path(),
            String::new(),
        )?;
        let fetch = agent.fetch.clone();
        let calls = Arc::new(AtomicUsize::new(0));
        let total = calls.clone();
        // Je bloque une erreur de confidentialité avant l'appel réseau. Les
        // erreurs et les traces ne reproduisent jamais le texte contrôlé.
        agent.fetch = Arc::new(move |query, token| {
            let q = query.to_lowercase();
            assert!(
                search::versions(&q) == [version],
                "Version de requête incorrecte au tour {n}"
            );
            assert!(
                ![
                    "essaiprive",
                    "marqueurprive",
                    "partie-",
                    "budget",
                    "35",
                    "42",
                    "divine",
                    "personnage",
                    "personnel",
                    "[m"
                ]
                .iter()
                .any(|needle| q.contains(needle)),
                "Terme privé bloqué au tour {n}"
            );
            total.fetch_add(1, Ordering::SeqCst);
            let terms: HashSet<_> = q.split_whitespace().collect();
            println!(
                "{}",
                json!({"tour":n,"produit":q.contains("path of exile"),
                "ligue":(["ligue","league"].iter().any(|w|terms.contains(w))),
                "ville":(["ville","city","town","settlement"].iter().any(|w|terms.contains(w)))})
            );
            if internet {
                fetch(query, token)
            } else {
                Box::pin(async move { Ok(pages_temoin(version)) })
            }
        });
        tokio::time::timeout(Duration::from_secs(180), agent.chat()).await??;
        drop(agent);
        ensure!(revalidate(d.path(), &turn), "Accès retiré au tour {n}");
        let draft = observer.draft.lock().unwrap();
        if let Some(fragment) = fragment_public(&draft, fact) {
            let reasons = reports::diagnose(&draft, &turn.sources, &turn.memory, version, fact);
            println!(
                "{}",
                json!({"tour":n,"affirmation_publique_masquee":fragment,"controle":reasons})
            );
        }
        for (i, source) in turn.sources.iter().enumerate() {
            if search::matches_version(&format!("{} {}", source.title, source.excerpt), version)
                && let Some(part) = fragment_public(&source.excerpt, fact)
            {
                println!(
                    "{}",
                    json!({"tour":n,"page":i+1,"lue":source.read,"passage_public_masque":part,
                       "versions_distinctes":search::versions(&format!("{} {}",source.title,source.excerpt)).len(),
                       "titre_exact":search::versions(&source.title)==[version],
                       "nom_et_version":source.excerpt.split(" […] ").any(|s|s.to_lowercase().contains(fact) && search::versions(s)==[version])})
                );
            }
        }
        drop(draft);
        let refs = reports::citations(&turn.answer);
        let verified = !refs.is_empty()
            && refs.iter().all(|id| match *id {
                Citation::Web(k) => turn.sources.get(k - 1).is_some_and(|s| {
                    let page = format!("{} {}", s.title, s.excerpt);
                    search::matches_version(&page, version) && page.to_lowercase().contains(fact)
                }),
                Citation::Local(_) => false,
            });
        let cp = &turn.checkpoint;
        let checked = calls.load(Ordering::SeqCst);
        let quota = turn.info.to_lowercase().contains("quota");
        let correct = turn.answer.to_lowercase().contains(fact);
        let available = turn
            .sources
            .iter()
            .filter(|s| {
                let page = format!("{} {}", s.title, s.excerpt);
                search::matches_version(&page, version) && page.to_lowercase().contains(fact)
            })
            .count();
        println!(
            "{}",
            json!({"tour":n,"version":version,"local_ms":local_ms,"fiches":turn.memory.len(),
            "passages_avec_fait":available,"affirmations_ecartees":turn.info.contains("écartées"),
            "requetes_controlees":checked,"recherche_lecture_ms":cp.web_elapsed_ms,"pages":turn.sources.len(),
            "reponse_attendue":correct,"preuve":verified,"premier_fait_cite_ms":first.get(),
            "total_ms":start.elapsed().as_millis(),"quota":quota})
        );
        ensure!(!quota, "Quota épuisé au tour {n}");
        if !correct
            || !verified
            || first.get().is_none()
            || checked == 0
            || checked != cp.queries.len()
            || b.pending_test().is_some()
        {
            failures.push(n);
        }
        turn.status = "done".into();
        db.update(&turn)?;
    }
    ensure!(failures.is_empty(), "Tours à examiner : {failures:?}");
    Ok(())
}
