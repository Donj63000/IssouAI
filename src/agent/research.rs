//! Je prépare les recherches localement. Seuls les termes publics contrôlés
//! sortent du poste, y compris lors d'une relance et d'une reprise.
use super::*;
use crate::gm_inspect::{WebDepth, WebStop};
use regex::Regex;
use std::sync::LazyLock;

pub(super) fn is_follow_up(input: &str) -> bool {
    static FOLLOW: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)^\s*(?:et\b|quid\b|pareil\b|même chose\b|pour cette\b|avec un budget\b|avec combien\b|pour les\b|sur la version\b)|\b(?:ce jeu|cette version|ce produit|ce logiciel|cette mise à jour|les mêmes|celui-ci|celle-ci|dans ce cas)\b"
    ).unwrap()
    });
    FOLLOW.is_match(input)
}

// Une question purement documentaire en Dev ne doit jamais lancer un programme.
pub(crate) fn documentary(input: &str) -> bool {
    documentary_or_local(input, false)
}

pub(super) fn documentary_or_local(input: &str, local: bool) -> bool {
    if crate::studio::read_only(input) {
        return true;
    }
    static QUESTION: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)^\s*(?:qu(?:els?|elles?|oi|and|i|e)|o[ùu]|combien|comment|pourquoi|explique|décris|compare|liste|présente|résume|recherche|cherche|trouve|donne[- ]moi (?:des |les )?(?:infos|informations|détails)|est-ce|what|who|how|why|tell me)\b"
    ).unwrap()
    });
    static ACTION: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)\b(?:puis|ensuite|et)\s+(?:crée|développe|écris|implémente|ajoute|corrige|modifie|programme|installe|répare|lance|teste|exécute|compile)\b|^\s*(?:crée|développe|écris|implémente|ajoute|corrige|modifie|programme|installe|répare|lance|teste|exécute|compile)\b"
    ).unwrap()
    });
    !crate::studio::development_order(input)
        && !ACTION.is_match(input)
        && (local || QUESTION.is_match(input) || input.trim_end().ends_with('?'))
}

pub(super) struct Plan {
    pub(super) required: bool,
    pub(super) versions: Vec<String>,
    pub(super) subject: String,
    targets: Vec<search::ProductVersion>,
    previous: String,
    depth: WebDepth,
    max_queries: usize,
    max_sources: usize,
    timeout: Duration,
}

impl Plan {
    pub(super) fn for_turn(t: &mut Turn) -> Self {
        if search::attachment_only(&t.input, !t.attachments.is_empty()) {
            t.local_only = true;
        }
        let allowed_terms = if t.memory.is_empty() || t.local_only {
            String::new()
        } else {
            t.memory_terms.join(" ")
        };
        let required = t.web
            && !t.local_only
            && !(t.mode == Mode::Dev
                && crate::studio::project_request(&t.input)
                && !search::external_request(&t.input))
            && (search::needs_assessment(&t.input, t.mode == Mode::Dev)
                || !allowed_terms.is_empty() && (t.mode != Mode::Dev || documentary(&t.input)));
        let previous = if required && is_follow_up(&t.input) && !allowed_terms.is_empty() {
            // Je reconstruis le sujet de la relance depuis les droits de ce
            // tour uniquement, sans revenir au texte d'une ancienne fiche.
            allowed_terms.clone()
        } else if required {
            t.checkpoint.web_subject.clone()
        } else {
            String::new()
        };
        let mut versions = if required || !t.memory.is_empty() {
            search::public_versions(&t.input)
        } else {
            Vec::new()
        };
        if required && versions.is_empty() && !allowed_terms.is_empty() {
            versions = search::public_versions(&allowed_terms);
        }
        if versions.is_empty() && !previous.is_empty() {
            versions = search::versions(&previous);
        }
        let topic = if required {
            search::public_topic(&t.input)
        } else {
            String::new()
        };
        let subject = if required {
            let mut terms: Vec<_> = allowed_terms
                .split_whitespace()
                .chain(previous.split_whitespace())
                .filter(|w| search::versions(w).is_empty())
                .collect();
            terms.extend(
                topic
                    .split_whitespace()
                    .filter(|w| search::versions(w).is_empty()),
            );
            let mut seen = HashSet::new();
            let words = terms
                .into_iter()
                .filter(|w| seen.insert(w.to_lowercase()))
                .take(10)
                .collect::<Vec<_>>()
                .join(" ");
            format!("{words} {}", versions.join(" ")).trim().to_owned()
        } else {
            String::new()
        };
        let targets = search::product_versions(&topic, &subject, &versions);
        let lower = t.input.to_lowercase();
        let detailed = [
            "approfond",
            "exhausti",
            "en détail",
            "rapport complet",
            "étude complète",
            "comparatif complet",
            "guide complet",
        ]
        .iter()
        .any(|w| lower.contains(w))
            || targets.len() > 1;
        let compare = !versions.is_empty()
            || [
                "compar",
                "différence",
                "avantages",
                "meilleur",
                "versus",
                "analyse",
            ]
            .iter()
            .any(|w| lower.contains(w));
        let automatic = if detailed {
            WebDepth::Deep
        } else if compare {
            WebDepth::Comparison
        } else {
            WebDepth::Short
        };
        let budget = t.checkpoint.gm_limits.web(automatic);
        let plan = Self {
            required,
            versions,
            targets,
            subject,
            previous,
            depth: budget.depth,
            max_queries: budget.queries,
            max_sources: budget.sources,
            timeout: Duration::from_secs(budget.seconds),
        };
        if let Some(trace) = t.checkpoint.gm_trace.as_mut() {
            trace.budget = Some(budget);
            trace.versions = plan.targets.len();
            trace.missing_versions = plan.missing(&t.sources);
        }
        plan
    }

    // Je conserve les noms du sujet d'origine. Une relance sur les archers
    // ne doit pas faire accepter un autre jeu qui mentionne aussi des archers.
    fn names(&self) -> Vec<&str> {
        let topic = if self.previous.is_empty() {
            &self.subject
        } else {
            &self.previous
        };
        let terms: Vec<_> = topic
            .split_whitespace()
            .filter(|w| {
                w.len() >= 3
                    && w.chars().any(char::is_alphabetic)
                    && !matches!(
                        w.to_lowercase().as_str(),
                        "version"
                            | "patch"
                            | "notes"
                            | "officiel"
                            | "officielle"
                            | "les"
                            | "des"
                            | "pour"
                            | "sur"
                            | "avec"
                            | "dans"
                            | "guide"
                            | "nouveautés"
                            | "changements"
                            | "anglais"
                            | "ligue"
                            | "nom"
                            | "introduite"
                            | "correctifs"
                            | "documentation"
                            | "mises"
                            | "jour"
                            | "compétences"
                            | "changent"
                    )
            })
            .collect();
        let names: Vec<_> = terms
            .iter()
            .copied()
            .filter(|w| w.starts_with(char::is_uppercase))
            .collect();
        if names.is_empty() { terms } else { names }
    }

    fn query(&self, input: &str, suggestion: &str, version: Option<&str>) -> Option<String> {
        let origin = if self.previous.is_empty() {
            input.to_owned()
        } else {
            format!("{} {input}", self.previous)
        };
        let mut q = search::safe_query(&origin, suggestion)?;
        let names = self.names();
        if (!self.previous.is_empty() || version.is_some())
            && !names.is_empty()
            && !names.iter().any(|w| search::word_in(&q, w))
        {
            let topic = if self.previous.is_empty() {
                &self.subject
            } else {
                &self.previous
            };
            let prefix = search::without_versions(topic);
            q = search::safe_query(&origin, &format!("{prefix} {q}"))?;
        }
        if let Some(version) = version {
            // Le planificateur peut avoir raccourci le numéro ou proposé la dernière version.
            let words = q
                .split_whitespace()
                .filter(|w| search::versions(w).is_empty())
                .take(14)
                .collect::<Vec<_>>()
                .join(" ");
            q = format!("{words} {version}");
        }
        search::validate_query(&q).ok()
    }

    fn accepts(&self, s: &Source) -> bool {
        self.targets.is_empty() || self.targets.iter().any(|pair| self.confirms(s, pair))
    }

    fn confirms(&self, source: &Source, pair: &search::ProductVersion) -> bool {
        let names = self.names();
        pair.supported_by(source, &names)
    }

    fn missing(&self, sources: &[Source]) -> usize {
        self.targets
            .iter()
            .filter(|pair| !sources.iter().any(|s| self.confirms(s, pair)))
            .count()
    }

    // Pour une question simple sur un nom, le sujet public suffit pour
    // construire la piste précise. Je ne fournis aucune date implicite.
    fn name_query(&self, input: &str) -> Option<String> {
        let [pair] = self.targets.as_slice() else {
            return None;
        };
        if pair.product.is_empty() || self.depth != WebDepth::Comparison || !requested_name(input) {
            return None;
        }
        let topic = search::public_topic(input).to_lowercase();
        let kind = topic.split_whitespace().find_map(|term| match term {
            "ville" | "town" | "city" => Some("city town"),
            "ligue" | "league" => Some("league"),
            _ => None,
        })?;
        let lang = if topic
            .split_whitespace()
            .any(|w| matches!(w, "anglais" | "english"))
        {
            "English "
        } else {
            ""
        };
        let clue = format!("{} {kind} {lang}name {}", pair.product, pair.version);
        self.query(&self.subject, &clue, Some(&pair.version))
    }

    fn query_for(&self, pair: &search::ProductVersion) -> String {
        let topic =
            if pair.product.is_empty() || self.targets.iter().all(|p| p.product == pair.product) {
                search::without_versions(&self.subject)
            } else {
                pair.product.clone()
            };
        format!("{} {}", topic.trim(), pair.version)
    }
}

impl<B: Brain> Agent<'_, B> {
    pub(crate) fn needs_documentation(&self) -> bool {
        self.web.required || self.has_memory()
    }
    pub(super) fn needs_sources(&self) -> bool {
        !self.turn.local_only
            && (self.web.required
                || (working::requires_sources(&self.turn.input)
                    && search::web_allowed(true, &self.turn.input)))
    }
    fn web_time_left(&self) -> Duration {
        self.web
            .timeout
            .saturating_sub(Duration::from_millis(self.turn.checkpoint.web_elapsed_ms))
            .min(self.deadline.saturating_duration_since(Instant::now()))
    }
    pub(super) fn can_research(&self) -> bool {
        self.turn.web
            && !self.turn.local_only
            && !self.web_stopped
            && self.queries.len() < self.web.max_queries
            && self.turn.sources.len() < self.web.max_sources
            && !self.web_time_left().is_zero()
    }
    fn diversity(&self) -> usize {
        self.turn
            .sources
            .iter()
            .filter(|s| s.read)
            .map(|s| search::site_key(&s.url))
            .collect::<HashSet<_>>()
            .len()
    }
    fn missing_version(&self) -> bool {
        self.web.missing(&self.turn.sources) > 0
    }
    pub fn evidence(&self) -> String {
        self.passages(self.brain.context() as usize * 3 / 4)
    }
    pub(super) fn passages(&self, chars: usize) -> String {
        let sources = &self.turn.sources;
        if sources.is_empty() {
            return "Aucune source Internet consultée pour ce message.".into();
        }
        let mut pages = Vec::new();
        let mut free = chars;
        for (i, s) in sources.iter().enumerate() {
            let head = format!(
                "[{}] {} · {}\n",
                i + 1,
                shorten(&s.title, 90),
                if s.read {
                    "page lue"
                } else {
                    "extrait de recherche"
                }
            );
            let n = (free / (sources.len() - i)).saturating_sub(head.chars().count() + 2);
            if n < 36 {
                continue;
            }
            let block = format!("{head}{}", compact(&s.excerpt, n.min(8000)));
            free = free.saturating_sub(block.chars().count() + 2);
            pages.push(block);
        }
        pages.join("\n\n")
    }
    pub(super) async fn research(&mut self, suggestion: &str) -> Result<usize> {
        self.check()?;
        if !self.can_research() || suggestion.trim().is_empty() {
            return Ok(0);
        }
        let version = self
            .web
            .versions
            .iter()
            .find(|v| search::matches_version(suggestion, v))
            .or_else(|| self.web.versions.first())
            .map(String::as_str);
        let origin = if self.has_memory() {
            &self.web.subject
        } else {
            &self.turn.input
        };
        let Some(query) = self
            .web
            .query(origin, suggestion, version)
            .and_then(|q| local::public_query(self.turn, &self.web.subject, q))
        else {
            return Ok(0);
        };
        let mut key = search::query_key(&query);
        if self.has_memory() {
            // Je peux comparer une piste à la reprise sans sauvegarder les
            // termes déduits d'un droit qui aura peut-être été révoqué.
            use sha2::{Digest, Sha256};
            key = format!("{:x}", Sha256::digest(key.as_bytes()));
        }
        if !self.queries.insert(key.clone()) {
            return Ok(0);
        }
        // Je valide l'envoi en base avant l'appel. Une coupure ne doit pas le rejouer.
        self.turn.checkpoint.queries.push(key);
        self.turn.checkpoint.pending_query = true;
        if self.queries.len() == 1 && !self.has_memory() {
            self.turn.checkpoint.web_subject = search::safe_query(
                &format!("{} {}", self.web.previous, self.turn.input),
                &self.web.subject,
            )
            .unwrap_or_else(|| query.clone());
        }
        self.activity(
            "Chercheur",
            "search",
            self.queries.len(),
            if self.has_memory() {
                "Recherche avec les termes publics autorisés".to_owned()
            } else {
                format!("Recherche · {query}")
            },
        )?;
        self.check_memory()?;
        let start = Instant::now();
        let result = tokio::time::timeout(
            self.web_time_left(),
            (self.fetch)(query, self.cancel.clone()),
        )
        .await;
        self.check()?;
        self.turn.checkpoint.web_elapsed_ms = self
            .turn
            .checkpoint
            .web_elapsed_ms
            .saturating_add(start.elapsed().as_millis() as u64);
        self.turn.checkpoint.pending_query = false;
        let items = match result {
            Ok(Ok(items)) => items,
            Ok(Err(err)) if !search::is_terminal_error(&err) => {
                if let Some(trace) = self.turn.checkpoint.gm_trace.as_mut() {
                    trace.web_stop = Some(WebStop::Empty);
                }
                self.step("Piste sans résultat exploitable")?;
                return Ok(0);
            }
            other => {
                self.web_stopped = true;
                self.turn.checkpoint.web_stopped = true;
                if let Some(trace) = self.turn.checkpoint.gm_trace.as_mut() {
                    trace.web_stop = Some(match &other {
                        Ok(Err(e)) => WebStop::from_error(e),
                        _ => WebStop::Timeout,
                    });
                }
                let reason = match other {
                    Ok(Err(e)) => e.to_string(),
                    _ => "Temps de recherche atteint.".into(),
                };
                self.note(format!(
                    "{reason} Vérification limitée aux éléments recueillis."
                ));
                self.step("Lecture web indisponible")?;
                return Ok(0);
            }
        };
        let before = self.turn.sources.len();
        let mut candidates = items
            .into_iter()
            .filter(|s| {
                !s.excerpt.trim().is_empty()
                    && search::public_url(&s.url).is_ok()
                    && self.web.accepts(s)
            })
            .collect::<Vec<_>>();
        // Je privilégie une page lue d'un nouveau site, sans déplacer un indice déjà cité.
        let mut sites = self
            .turn
            .sources
            .iter()
            .map(|s| search::site_key(&s.url))
            .collect::<HashSet<_>>();
        while !candidates.is_empty() && self.turn.sources.len() < self.web.max_sources {
            let best = candidates
                .iter()
                .enumerate()
                .min_by_key(|(_, s)| (!s.read, sites.contains(&search::site_key(&s.url))))
                .unwrap()
                .0;
            let mut item = candidates.remove(best);
            if let Some(old) = self
                .turn
                .sources
                .iter_mut()
                .find(|s| s.url.split('#').next() == item.url.split('#').next())
            {
                // Une deuxième piste peut retrouver un passage différent sur la
                // même page. Je garde son numéro et privilégie la lecture directe.
                if item.read && !old.read {
                    *old = item;
                } else if old.read == item.read && old.excerpt != item.excerpt {
                    let mut parts = Vec::new();
                    for part in item
                        .excerpt
                        .split(" […] ")
                        .chain(old.excerpt.split(" […] "))
                    {
                        if !parts.contains(&part) {
                            parts.push(part)
                        }
                    }
                    old.excerpt = compact(&parts.join(" […] "), 8000);
                }
                continue;
            }
            if self
                .turn
                .sources
                .iter()
                .any(|s| s.excerpt.len() > 100 && s.excerpt.trim() == item.excerpt.trim())
            {
                continue;
            }
            sites.insert(search::site_key(&item.url));
            item.excerpt = compact(&item.excerpt, 8000);
            self.turn.sources.push(item);
        }
        let n = self.turn.sources.len() - before;
        if let Some(trace) = self.turn.checkpoint.gm_trace.as_mut() {
            trace.web_stop = self.turn.sources.is_empty().then_some(WebStop::Empty);
            trace.missing_versions = self.web.missing(&self.turn.sources);
        }
        let pages = self.turn.sources[before..]
            .iter()
            .filter(|s| s.read)
            .count();
        self.step(format!(
            "{pages} page(s) lue(s) · {} extrait(s) supplémentaire(s)",
            n - pages
        ))?;
        Ok(n)
    }

    // Le premier appel local peut proposer plusieurs pistes. Je n'utilise pas ses
    // termes confidentiels et ne lui confie ni l'historique brut ni les documents.
    pub async fn initial_research(&mut self) -> Result<()> {
        if !self.web.required || !self.can_research() || !self.queries.is_empty() {
            return Ok(());
        }
        self.check_memory()?;
        let direct = self.web.name_query(&self.turn.input);
        self.activity(
            "Planificateur",
            if direct.is_some() { "work" } else { "model" },
            1,
            "Préparation des recherches publiques",
        )?;
        let planned = direct.is_none();
        let raw = if let Some(clue) = direct {
            clue
        } else {
            let prompt = if self.web.versions.is_empty() {
                format!(
                    "Date : {}. Sujet public : {}.",
                    prompt_date(),
                    self.web.subject
                )
            } else {
                format!(
                    "Sujet public et versions à conserver : {}. Recherche le détail demandé, sans ajouter de date.",
                    self.web.subject
                )
            };
            let query = self.structured("Prépare dans requete les mots-clés d'une recherche publique. Préserve le nom du produit et la version intégrale. Pour une question complexe propose plusieurs recherches complémentaires en français ou en anglais, séparées par |, au plus quatre, avec un sujet par piste. Priorité aux références officielles. Aucun chemin, donnée personnelle, contact, secret, identifiant ni URL.",&prompt,fields(json!({"requete":{"type":"string","maxLength":600}})),260,false,true).await;
            self.check()?;
            query
                .ok()
                .and_then(|v| v["requete"].as_str().map(str::to_owned))
                .unwrap_or_default()
        };
        let mut pending = Vec::new();
        if self.web.targets.len() > 1 {
            for pair in &self.web.targets {
                pending.push(self.web.query_for(pair));
            }
        }
        // Pour une version précise, je cherche d’abord la référence de publication.
        // Cette piste reste utile si le modèle oublie le nom ou traduit le titre.
        if self.web.targets.len() == 1 {
            let topic = if self.web.previous.is_empty() {
                &self.web.subject
            } else {
                &self.web.previous
            };
            let names = self.web.names();
            let name = topic
                .split_whitespace()
                .filter(|w| names.contains(w) || matches!(*w, "of" | "the" | "de"))
                .collect::<Vec<_>>()
                .join(" ");
            if !name.is_empty() && name.len() < 80 {
                pending.push(format!("{name} {} patch notes", self.web.versions[0]));
            }
        }
        // La piste générale de publication ne suffit pas toujours à retrouver
        // un détail d'une relance. Je garde son sujet et la nouvelle précision
        // dans une même piste, même si le planificateur répète la première.
        if self.has_memory()
            && is_follow_up(&self.turn.input)
            && !self.web.previous.is_empty()
            && planned
        {
            let topic = search::public_topic(&self.turn.input);
            let lower = topic.to_lowercase();
            let terms: HashSet<_> = lower.split_whitespace().collect();
            let focus = if terms.contains("ville") {
                "city town name"
            } else if terms.contains("ligue") && terms.contains("nom") {
                "league name"
            } else {
                &topic
            };
            if !focus.is_empty() {
                pending.push(format!(
                    "{} {focus} {}",
                    search::without_versions(&self.web.previous),
                    self.web.versions.join(" ")
                ));
            }
        }
        pending.extend(
            raw.split('|')
                .map(str::trim)
                .filter(|q| !q.is_empty())
                .map(str::to_owned),
        );
        let mut tried = 0;
        for q in pending {
            if !self.can_research() {
                break;
            }
            if self.diversity() >= 2
                && !self.missing_version()
                && (self.web.depth == WebDepth::Short
                    || self.web.depth == WebDepth::Comparison
                        && !self.web.versions.is_empty()
                        && tried >= 2)
            {
                break;
            }
            self.research(&q).await?;
            tried += 1;
        }
        if self.queries.is_empty() || self.diversity() < 2 || self.missing_version() {
            self.fill_gap().await?;
        }
        if self.queries.is_empty() {
            self.note("Aucune requête publique sûre. Les données privées restent sur ce PC.");
        } else if tried > 0 && self.diversity() < 2 && !self.turn.sources.is_empty() {
            self.step("Recoupement limité · moins de deux sites lus")?;
        }
        Ok(())
    }

    async fn fill_gap(&mut self) -> Result<()> {
        let subject = self.web.subject.clone();
        if subject.trim().is_empty() {
            return Ok(());
        }
        let mut variants = Vec::new();
        if self.web.targets.len() > 1 {
            for pair in &self.web.targets {
                if !self.turn.sources.iter().any(|s| self.web.confirms(s, pair)) {
                    let query = self.web.query_for(pair);
                    variants.extend([query.clone(), format!("{query} documentation officielle")]);
                }
            }
        }
        variants.extend([
            subject.clone(),
            format!("{subject} documentation officielle"),
            format!("{subject} guide"),
        ]);
        if !self.web.versions.is_empty() {
            variants.push(format!("{subject} patch notes"));
        }
        let first = self.queries.len();
        for q in variants {
            if !self.can_research() || (self.diversity() >= 2 && !self.missing_version()) {
                break;
            }
            self.research(&q).await?;
            // Si le sujet est déjà documenté, je réserve le budget restant aux lacunes précises.
            if first > 0
                && self.queries.len() > first
                && !self.turn.sources.is_empty()
                && !self.missing_version()
            {
                break;
            }
        }
        Ok(())
    }

    pub(super) async fn goal_research(&mut self, next: &str) -> Result<usize> {
        if !self.web.required || !self.can_research() {
            return Ok(0);
        }
        let before = self.turn.sources.len();
        self.research(next).await?;
        if self.queries.is_empty()
            || self.turn.sources.is_empty()
            || self.missing_version()
            || (self.turn.checkpoint.goals.len() <= 1
                && self.queries.len() == 1
                && self.diversity() < 2)
        {
            self.fill_gap().await?;
        }
        Ok(self.turn.sources.len() - before)
    }
}
