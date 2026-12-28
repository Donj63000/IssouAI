use super::*;
use crate::{knowledge::Rules, search};
use regex::Regex;

fn personal(s: &str) -> bool {
    static LOCAL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:(?:mes|nos|les|tes|ma|mon|notre|ta|ton|cette|la|une|les)\s+(?:notes?|fiches?|mémoire|memoire|documents?|recettes?|entreprise|société|procédures?|dossiers?|fichiers?)|(?:ma|mon|notre|mes|nos)\s+(?:budget|stock|clients?|factures?|atelier|planning|équipe|composition|tarifs?|données|projet|adresses?|commande|préférences?)|internes?|confidentiell?e?s?|en mémoire|mémoire permanente|hors ligne|sans internet|sans le web|uniquement en local)\b").unwrap()
    });
    LOCAL.is_match(s)
}
fn explicit_local(s: &str) -> bool {
    static ONLY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:d['’]apr[eè]s|selon|consulte|dans|utilise|uniquement|[aà] partir de)\s+(?:les?|la|mes?|nos?|tes?|ta|ma|mon|ton|notre|cette)\s+(?:notes?|fiches?|m[eé]moire|documents?|recettes?|dossiers?|fichiers?|archives?)\b|\bm[ée]moire permanente\b").unwrap()
    });
    ONLY.is_match(s)
}
fn mixed(s: &str) -> bool {
    static ONLINE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:internet|en ligne|web|officiell?e?s?|publics?|publiques?|path of exile|poe2?|blender|minecraft|python|wiki|correctifs?|patchs?|mises? à jour|actualité)\b").unwrap()
    });
    ONLINE.is_match(s)
        && ![
            "sans internet",
            "sans le web",
            "sans web",
            "hors ligne",
            "uniquement",
            "seulement",
        ]
        .iter()
        .any(|w| s.contains(w))
}
fn business(s: &str) -> bool {
    static RECORD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:devis|bons? de (?:commande|livraison)|commandes?|lots?|factures?|atelier|procédure interne|clients?|fournisseurs?|référence interne|contrats?|employés?|paie|salaires?|stocks?|inventaire|identifiants?|matricules?|numéro de série)\b").unwrap()
    });
    RECORD.is_match(s)
}

fn public_terms(r: &Rules, text: &str) -> Vec<String> {
    if !r.web {
        return vec![];
    }
    let mut result = Vec::new();
    if let Some(keys) = &r.keywords {
        let body = text.to_lowercase();
        for word in keys {
            let needle = word.trim().to_lowercase();
            if search::versions(&needle)
                .iter()
                .any(|v| !search::matches_version(text, v))
            {
                continue;
            }
            // Une sous-chaîne d'un mot confidentiel n'est pas une occurrence.
            if body.match_indices(&needle).any(|(i, _)| {
                !body[..i]
                    .chars()
                    .next_back()
                    .is_some_and(char::is_alphanumeric)
                    && !body[i + needle.len()..]
                        .chars()
                        .next()
                        .is_some_and(char::is_alphanumeric)
            }) {
                if search::versions(&needle) == [needle.as_str()] {
                    result.push(needle)
                } else if let Ok(q) = search::validate_query(word.trim()) {
                    result.push(q)
                }
            }
        }
    } else {
        static SECRET: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?i)[/\\@_\x60]|\b(?:client|code|prénom|nom|mot de passe|secret|budget|confidentiel|clé|identifiant|adresse|email|courriel|contact|jeton|token|matricule|prix|interne|privé)\b").unwrap()
        });
        for line in text.lines().filter(|s| !SECRET.is_match(s)) {
            let topic = search::public_topic(&format!("mon dossier {line}"));
            for word in topic.split_whitespace() {
                if matches!(word.to_lowercase().as_str(), "mon" | "dossier")
                    || word.chars().all(|c| c.is_ascii_digit())
                {
                    continue;
                }
                if !search::versions(word).is_empty()
                    && !line.to_lowercase().contains("version")
                    && !line.to_lowercase().contains("patch")
                {
                    continue;
                }
                if !result.iter().any(|s| s.eq_ignore_ascii_case(word)) {
                    result.push(word.to_owned())
                }
                if result.len() >= 10 {
                    return result;
                }
            }
        }
    }
    result
}

fn previous(db: &Storage, t: &Turn) -> Result<Option<Turn>> {
    let s = t.input.to_lowercase();
    let follow = [
        "et ",
        "quid ",
        "combien alors",
        "avec ",
        "pour cette ",
        "sur la version ",
        "pareil",
        "la même ",
        "celui-ci",
        "celle-ci",
    ]
    .iter()
    .any(|q| s.starts_with(q));
    if !follow || t.thread.is_empty() {
        return Ok(None);
    }
    Ok(db
        .history(&t.thread, 3)?
        .into_iter()
        .rev()
        .find(|p| {
            p.id != t.id && p.status == "done" && p.checkpoint.project == t.checkpoint.project
        })
        .filter(|p| !p.memory.is_empty()))
}

fn rank(
    c: &Core,
    t: &Turn,
    allowed: &HashMap<&str, &Entry>,
    previous: Option<&Turn>,
    cancel: &CancellationToken,
) -> Result<Vec<crate::knowledge::Passage>> {
    let mut prefer = vec![];
    let mut query = t.input.clone();
    if let Some(last) = previous {
        for p in &last.memory {
            if let Some(e) = allowed.get(p.id.as_str())
                && e.rev == p.rev
                && policy_tag(e) == p.policy
            {
                prefer.push(p.id.clone());
            }
        }
        // Une relance réduite au numéro peut viser un autre fichier du
        // même produit. Ces mots ne quittent jamais la recherche locale.
        if !prefer.is_empty() {
            if search::versions(&query).is_empty() {
                query.push(' ');
                query.push_str(&search::versions(&last.input).join(" "));
            } else if crate::knowledge::index::tokens(&search::without_versions(&query))
                .iter()
                .all(|w| matches!(w.as_str(), "version" | "meme" | "chose" | "pareil" | "quid"))
            {
                query.push(' ');
                query.push_str(&search::without_versions(&last.input));
            }
        }
    }
    let limit = t.checkpoint.gm_limits.passages(t);
    c.index
        .as_ref()
        .context("Index à actualiser.")?
        .find(&query, allowed, &prefer, limit, cancel)
}

impl Library {
    pub(crate) fn diagnose(&self, t: &Turn, cancel: &CancellationToken) -> Result<Value> {
        ensure!(!cancel.is_cancelled(), "Simulation annulée.");
        // Je n'appelle ici ni prepare, qui peut écrire, ni with, qui peut
        // réconcilier le catalogue et appliquer les règles de rétention.
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| anyhow::anyhow!("Catalogue occupé."))?;
        let c = guard
            .as_mut()
            .context("Ouvre la mémoire pour actualiser l’index.")?;
        c.ensure_current()?;
        let (origin, selection) = c.effective_selection(t)?;
        let scope = c.selected_scope(&selection);
        let allowed: HashMap<_, _> = c
            .entries
            .iter()
            .filter(|e| !e.dir && scope.permits(e))
            .map(|e| (e.id.as_str(), e))
            .collect();
        let disabled = c
            .entries
            .iter()
            .filter(|e| !e.dir && (!e.rules.enabled || !e.error.is_empty()))
            .count();
        let excluded = c.entries.iter().filter(|e| !e.dir).count() - allowed.len() - disabled;
        let mut ranked = Vec::new();
        if !allowed.is_empty() {
            ensure!(
                !c.rebuild,
                "Index à actualiser. Relance l’indexation de la mémoire."
            );
            let prior = previous(&c.db, t)?;
            let results = rank(c, t, &allowed, prior.as_ref(), cancel)?;
            for (i, p) in results.into_iter().enumerate() {
                ensure!(!cancel.is_cancelled(), "Simulation annulée.");
                let e = allowed[p.id.as_str()];
                // La section indexée peut contenir le texte d'une fiche.
                // Je ne retourne que le titre autorisé, vérifié sur l'original.
                let current = c.store.read_current(&e.id, &p.rev)?;
                ensure!(
                    current.get(p.first_byte..p.last_byte).is_some(),
                    "Index à actualiser."
                );
                ranked.push(json!({"rank":i+1, "title":e.path, "start":p.start,"end":p.end,"priority":p.priority}));
            }
        }
        let count = allowed.len();
        c.ensure_current()?;
        ensure!(
            c.effective_selection(t)? == (origin, selection.clone()),
            "Sélection modifiée, réessaie."
        );
        Ok(
            json!({"scope":origin, "mode":selection.mode, "allowed":count, "disabled":disabled, "excluded":excluded,
            "limit":t.checkpoint.gm_limits.passages(t), "passages":ranked.len(),"ranked":ranked}),
        )
    }
}

pub(in crate::knowledge) fn prepare(
    lib: &Library,
    t: &mut Turn,
    cancel: &CancellationToken,
) -> Result<bool> {
    let s = t.input.to_lowercase();
    let local = explicit_local(&s)
        || [
            "mes notes",
            "mes fiches",
            "ma mémoire",
            "ma recette",
            "nos fiches",
            "notre procédure",
        ]
        .iter()
        .any(|w| s.contains(w));
    let public = mixed(&s);
    let old = std::mem::take(&mut t.memory);
    t.memory_terms.clear();
    t.local_only = local && !public
        || !search::web_allowed(true, &s)
        || search::attachment_only(&s, !t.attachments.is_empty());
    ensure!(!cancel.is_cancelled(), "Demande annulée.");
    if super::writing::write_request(t) {
        t.local_only = true;
        return lib
            .with(true, |c| writing::write_from_chat(c, t, cancel))
            .map(|_| true);
    }
    let previous = previous(&lib.db, t)?;
    if previous.as_ref().is_some_and(|last| last.local_only) && !public {
        t.local_only = true;
    }
    let result = lib.with(false, |c| {
        let scope = c.scope(t)?;
        if !c.entries.iter().any(|e| !e.dir && scope.permits(e)) {
            return Ok(vec![]);
        }
        c.sync(cancel)?;
        let allowed: HashMap<_, _> = c
            .entries
            .iter()
            .filter(|e| !e.dir && scope.permits(e))
            .map(|e| (e.id.as_str(), e))
            .collect();
        let mut passages = rank(c, t, &allowed, previous.as_ref(), cancel)?;
        let mut files = HashMap::new();
        for p in &mut passages {
            let e = allowed[p.id.as_str()];
            if !files.contains_key(&e.id) {
                files.insert(&e.id, c.store.read_current(&e.id, &p.rev)?);
            }
            p.excerpt = files[&e.id]
                .get(p.first_byte..p.last_byte)
                .context("Fiche modifiée pendant la recherche.")?
                .to_owned();
            p.policy = policy_tag(e);
            if t.web && !t.local_only && e.rules.web && !e.pending {
                for term in public_terms(&e.rules, &p.excerpt) {
                    if t.memory_terms.len() < 12 && !t.memory_terms.contains(&term) {
                        t.memory_terms.push(term)
                    }
                }
            }
        }
        Ok(passages)
    });
    match result {
        Ok(items) => t.memory = items,
        Err(e) if local || t.local_only || !old.is_empty() || cancel.is_cancelled() => {
            return Err(e);
        }
        Err(_) => {
            t.memory_terms.clear();
            t.steps
                .push("Mémoire permanente indisponible. Réponse préparée sans ses fiches.".into());
            if personal(&s) || business(&s) {
                t.local_only = true
            }
        }
    }
    if !old.is_empty() {
        ensure!(
            old.len() == t.memory.len()
                && old.iter().zip(&t.memory).all(|(p, m)| p.id == m.id
                    && p.rev == m.rev
                    && p.policy == m.policy
                    && p.first_byte == m.first_byte),
            "Les fiches de la mission ont changé. Relance la demande avec les versions actuelles."
        );
    }
    if !t.memory.is_empty() {
        if !public
            && (personal(&s)
                || business(&s)
                || t.memory_terms.is_empty()
                    && ["mon personnage", "mon build", "ma partie"]
                        .iter()
                        .any(|v| s.contains(v)))
        {
            t.local_only = true;
        }
        if t.local_only {
            t.memory_terms.clear()
        }
        t.steps.push(format!(
            "Mémoire permanente · {} passage(s) pertinent(s)",
            t.memory.len()
        ));
    } else if t.local_only && (local || previous.is_some()) && t.attachments.is_empty() {
        t.answer="Je n’ai trouvé aucune fiche accessible qui confirme cette information. Vérifie les dossiers sélectionnés, le sujet et la version demandée.".to_owned();
        return Ok(true);
    }
    Ok(false)
}
