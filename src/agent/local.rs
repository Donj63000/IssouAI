//! Je fournis les fiches seulement aux appels locaux de rédaction et de
//! vérification. La tâche d'un outil ne voit jamais ces extraits.
use super::*;
use crate::knowledge::{Passage, revalidate};

pub(super) fn private_turn(t: &Turn) -> bool {
    t.local_only || !t.memory.is_empty() || !t.proposal.is_null()
}

// Une demande « sans Internet » reste utilisable dans le dialogue de ce fil.
// Les fiches, pièces jointes et propositions gardent leur exclusion propre.
pub(super) fn offline_dialogue(t: &Turn) -> bool {
    t.local_only
        && !search::web_allowed(true, &t.input)
        && t.memory.is_empty()
        && t.proposal.is_null()
        && t.attachments.is_empty()
        && t.checkpoint.project.is_empty()
        && t.sources.is_empty()
        && !t.answer.contains("[M")
}

pub(super) fn prepare_resume(t: &mut Turn) {
    if t.checkpoint.parent.is_empty() {
        return;
    }
    let c = &mut t.checkpoint;
    // Une ancienne suggestion ne bénéficie jamais d'un droit nouvellement
    // accordé. Les requêtes déjà parties restent comptabilisées.
    if t.local_only || !t.memory.is_empty() || c.proofs.iter().any(|p| p.contains("[M")) {
        c.next_query.clear();
        c.web_subject.clear();
        c.memo.clear();
        c.gap.clear();
        for (done, proof) in c.done.iter_mut().zip(&mut c.proofs) {
            if proof.contains("[M") {
                *done = false;
                proof.clear();
            }
        }
    }
}

pub(super) fn validate(root: &Path, turn: &Turn) -> Result<()> {
    ensure!(
        turn.memory.is_empty() || revalidate(root, turn),
        "Une fiche ou ses autorisations ont changé. Relance la demande pour utiliser la version actuelle."
    );
    Ok(())
}

// Une reformulation peut employer un nom commun ou une année appartenant
// aussi à une fiche privée. Je ne les conserve que si la vue publique les
// fournit indépendamment (message, sujet de relance ou mots autorisés).
pub(super) fn public_query(t: &Turn, subject: &str, query: String) -> Option<String> {
    if t.memory.is_empty() {
        return Some(query);
    }
    fn tokens(text: &str) -> impl Iterator<Item = String> + '_ {
        text.split(|c: char| !c.is_alphanumeric())
            .filter(|s| !s.is_empty())
            .map(str::to_lowercase)
    }
    let allowed: HashSet<_> = tokens(subject).collect();
    let mut deny: HashSet<_> = tokens(&query)
        .filter(|word| !allowed.contains(word))
        .collect();
    if deny.is_empty() {
        return Some(query);
    }
    let mut blocked = HashSet::new();
    for passage in &t.memory {
        for token in tokens(&passage.title).chain(tokens(&passage.excerpt)) {
            if deny.remove(&token) {
                blocked.insert(token);
            }
        }
        if deny.is_empty() {
            break;
        }
    }
    let filtered = query
        .split_whitespace()
        .filter(|word| !tokens(word).any(|s| blocked.contains(&s)))
        .collect::<Vec<_>>()
        .join(" ");
    search::validate_query(&filtered).ok()
}

// Je conserve l'ordre du classement et la numérotation fournie à l'interface.
// En contexte réduit, seul le premier passage peut être raccourci. Le contrôle
// des preuves voit alors exactement la même portion que le modèle.
pub(super) fn passages(items: &[Passage], chars: usize) -> (String, Vec<Passage>) {
    let mut buffer = String::new();
    let mut kept = Vec::new();
    let mut free = chars;
    for (i, (item, active)) in items.iter().zip(reports::applicable(items)).enumerate() {
        if !active {
            // Une fiche remplacée garde sa position pour ne jamais renuméroter
            // les preuves qui la suivent, mais elle ne nourrit pas la réponse.
            let mut hidden = item.clone();
            hidden.excerpt.clear();
            kept.push(hidden);
            continue;
        }
        let priority = match item.priority.as_str() {
            "high" => "haute",
            "extra" => "complémentaire",
            _ => "normale",
        };
        let label = format!("Priorité {priority} · [M{}] ", i + 1);
        let max = free.saturating_sub(label.len() + 2);
        let length = item.excerpt.chars().count();
        if length == 0 || length > max && (!buffer.is_empty() || max < 40) {
            break;
        }
        let mut selected = item.clone();
        if length > max {
            selected.excerpt = compact(&item.excerpt, max).replace("\n[… extrait …]\n", " […] ");
        }
        buffer.push_str(&label);
        buffer.push_str(&selected.excerpt);
        buffer.push_str("\n\n");
        free = max.saturating_sub(length);
        kept.push(selected);
    }
    (buffer, kept)
}

impl<B: Brain> Agent<'_, B> {
    pub(super) fn check_memory(&mut self) -> Result<()> {
        if let Err(e) = validate(self.root, self.turn) {
            self.turn.answer.clear();
            self.turn.checkpoint.composed = false;
            return Err(e);
        }
        Ok(())
    }

    pub(crate) fn has_memory(&self) -> bool {
        !self.turn.memory.is_empty()
    }

    pub(super) fn set_passages(&mut self, selected: Vec<Passage>) {
        if let Some(trace) = self.turn.checkpoint.gm_trace.as_mut() {
            trace.sent_passages = Some(selected.iter().filter(|p| !p.excerpt.is_empty()).count());
        }
        if selected.len() < self.turn.memory.len()
            || selected
                .iter()
                .zip(&self.turn.memory)
                .any(|(a, b)| !a.excerpt.is_empty() && a.excerpt != b.excerpt)
        {
            self.note("Contexte réduit. Seuls les passages locaux fournis au modèle ont pu être vérifiés.");
        }
        self.local = selected;
    }
}
