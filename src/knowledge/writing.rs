//! Les documents consultés ne peuvent pas déclencher une écriture. Je pars
//! exclusivement d'une consigne directe et de valeurs données dans le message.
use super::{
    Entry,
    service::{Core, field, policy_tag},
};
use crate::storage::{Mode, Turn};
use anyhow::{Context, Result, ensure};
use regex::Regex;
use serde_json::json;
use std::sync::LazyLock;
use tokio_util::sync::CancellationToken;

const MAX_EDIT: usize = 60_000;
static ACTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\s*(?:(?:peux[- ]tu|tu peux|merci de|veuillez)\s+)?(?P<verb>m[ée]morise[r]?|retiens|garde en m[ée]moire|enregistre[r]?|cr[ée]e[r]?|ajoute[r]?|note[r]?|modifie[r]?|mets?(?: [aà] jour)?|mettre [aà] jour|remplace[r]?|actualise[r]?)\s+").unwrap()
});
static FILE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\.(?:md|txt)\b").unwrap());
static FIELD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:le |la |mon |ma |les |l['’])?([\pL][\pL \-’']{0,55}?)\s*(?:\s+[aà]\s+|\s*=\s*|\s*:\s*)([^\r\n]+)$").unwrap()
});

pub(super) fn write_request(t: &Turn) -> bool {
    let Some(c) = ACTION.captures(&t.input) else {
        return false;
    };
    let cmd = c["verb"].to_lowercase();
    let lower = t.input.to_lowercase();
    let memory = [
        "mémoire permanente",
        "memoire permanente",
        "dans ta mémoire",
        "dans ma mémoire",
        "dans mes notes",
        "dans la mémoire",
        "dans la fiche",
        "une fiche",
        "la fiche ",
    ]
    .iter()
    .any(|k| lower.contains(k));
    memory
        || t.mode != Mode::Dev
            && (FILE.is_match(&lower)
                || cmd.starts_with("mémoris")
                || cmd.starts_with("memoris")
                || cmd == "retiens"
                || cmd.starts_with("garde en")
                || (cmd.starts_with("met")
                    || cmd.starts_with("actualis")
                    || cmd.starts_with("modifi"))
                    && FIELD.is_match(&t.input[c.get(0).unwrap().end()..])
                    && [
                        "budget",
                        "dosage",
                        "quantité",
                        "prix",
                        "recette",
                        "stock",
                        "personnage",
                        "température",
                        "ma fiche",
                        "mon profil",
                    ]
                    .iter()
                    .any(|w| lower.contains(w)))
}

fn path_in(input: &str, end: usize) -> String {
    let mut name = input[..end].trim();
    for word in [
        "dans la mémoire permanente ",
        "dans ta mémoire permanente ",
        "dans ma mémoire permanente ",
        "dans ",
        "une fiche ",
        "la fiche ",
        "ma fiche ",
        "le fichier ",
        "la mémoire permanente ",
        "mémoire permanente ",
        "la fiche ",
        "dans ",
    ] {
        if name
            .get(..word.len())
            .is_some_and(|s| s.to_lowercase() == word)
        {
            name = name[word.len()..].trim_start()
        }
    }
    name.trim_matches(['"', '«', '»', '\x60', ' '])
        .replace('\\', "/")
}
struct Update<'a> {
    key: &'a str,
    entity: Option<&'a str>,
    value: &'a str,
}

impl<'a> Update<'a> {
    fn parse(body: &'a str) -> Option<Self> {
        static OWNER: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"(?i)\s+(?:de\s+|d['’])").unwrap());
        let fields = FIELD.captures(body)?;
        let label = fields.get(1)?.as_str().trim();
        let (key, entity) = match OWNER.find(label) {
            Some(m) => (label[..m.start()].trim(), Some(label[m.end()..].trim())),
            None => (label, None),
        };
        Some(Self {
            key,
            entity,
            value: fields.get(2)?.as_str().trim().trim_end_matches(['.', '!']),
        })
    }

    fn targets(&self, path: &str) -> bool {
        self.entity.is_none_or(|name| {
            std::path::Path::new(path)
                .file_stem()
                .is_some_and(|stem| stem.to_string_lossy().to_lowercase() == name.to_lowercase())
        })
    }

    fn replace(&self, before: &str, path: &str) -> Option<String> {
        // Je valide la ligne entière pour ne couper ni les milliers ni l'unité.
        // Je garde les chiffres tels qu'ils ont été saisis, sans arrondi flottant.
        static MEASURE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"^([+-]?(?:[0-9]{1,3}(?:[ \x{a0}\x{202f}][0-9]{3})+|[0-9]+)(?:[.,][0-9]+)?)(?:[\p{Zs}\t]*([€$£%°\pLµ²³/]+(?:[ ]+\pL+)*))?$").unwrap()
        });
        if !self.targets(path) {
            return None;
        }
        let pattern = Regex::new(&format!(
            r"(?im)^[\u{{feff}} \t]*(?:[-*]\s+)?{}\b[ \t]*(?:(?:est|vaut)(?: de)?[ \t]+|[:=][ \t]*)?([^\r\n]*)",
            regex::escape(self.key)
        )).ok()?;
        let mut lines = pattern.captures_iter(before);
        let at = lines.next()?.get(1)?;
        if lines.next().is_some() {
            return None;
        }
        let measure = at.as_str().trim_end().trim_end_matches('.');
        let old = MEASURE.captures(measure)?;
        let new = MEASURE.captures(self.value)?;
        let old_unit = old.get(2).map_or("", |m| m.as_str());
        let new_unit = new.get(2).map_or("", |m| m.as_str());
        let mut result = before.to_owned();
        if new_unit.is_empty() || old_unit == new_unit {
            result.replace_range(at.start()..at.start() + old[1].len(), &new[1]);
        } else {
            // Une longueur peut être réécrite dans l'unité explicitement donnée.
            // Pour deux unités sans équivalence certaine je demande une précision.
            let length = |s: &str| matches!(s, "mm" | "cm" | "dm" | "m" | "km");
            if !(length(old_unit) && length(new_unit)
                || old_unit.is_empty() && !new_unit.contains(' '))
            {
                return None;
            }
            result.replace_range(at.start()..at.start() + measure.len(), self.value);
        }
        Some(result)
    }
}

fn operation(t: &Turn) -> &str {
    if !t.checkpoint.origin.is_empty() {
        &t.checkpoint.origin
    } else if !t.checkpoint.parent.is_empty() {
        &t.checkpoint.parent
    } else {
        &t.id
    }
}

// Le reçu fait foi même si la fiche a changé depuis. Je ne révèle son nom
// que si la sélection actuelle permet encore d'y accéder.
pub(super) fn completed(c: &Core, t: &mut Turn) -> Result<bool> {
    let Some((id, rev)) = c.store.receipt(operation(t))? else {
        return Ok(false);
    };
    let scope = c.scope(t)?;
    let path = c
        .entries
        .iter()
        .find(|e| e.id == id && scope.permits(e))
        .map_or("", |e| e.path.as_str());
    t.proposal = json!({"status":"applied","path":path,"id":id,"rev":rev});
    t.answer = "Cette modification a déjà été enregistrée. Je ne la répète pas.".into();
    Ok(true)
}

const READ_ONLY: &str = "Ta demande contient aussi une consigne de lecture seule. Aucune fiche modifiée. Si tu souhaites enregistrer un changement, précise la fiche et le texte dans une nouvelle demande.";

// Je respecte la même interdiction qu'en Dev, même si la mémoire traite
// la demande avant le projet. Un reçu déjà enregistré reste prioritaire.
fn refuse_write(t: &mut Turn) -> bool {
    if !crate::studio::read_only(&t.input) {
        return false;
    }
    t.proposal = serde_json::Value::Null;
    t.answer = READ_ONLY.into();
    true
}

pub(super) fn write_from_chat(
    c: &mut Core,
    t: &mut Turn,
    cancel: &CancellationToken,
) -> Result<()> {
    if completed(c, t)? || refuse_write(t) {
        return Ok(());
    }
    t.proposal = serde_json::Value::Null;
    propose(c, t, cancel, false)
}

// La réouverture d'un fil ne rejoue jamais une opération d'écriture.
pub(super) fn reload(c: &mut Core, t: &mut Turn) -> Result<()> {
    if completed(c, t)? || refuse_write(t) {
        return Ok(());
    }
    let original = std::mem::take(&mut t.proposal);
    propose(c, t, &CancellationToken::new(), true)?;
    ensure!(
        ["status", "id", "rev", "path", "policy"]
            .iter()
            .all(|key| original[*key] == t.proposal[*key]),
        "Proposition périmée."
    );
    Ok(())
}

fn propose(c: &mut Core, t: &mut Turn, cancel: &CancellationToken, preview: bool) -> Result<()> {
    let scope = c.scope(t)?;
    let cmd = ACTION.captures(&t.input).context("Consigne incomplète.")?;
    let verb = cmd["verb"].to_lowercase();
    let input = &t.input[cmd.get(0).unwrap().end()..];
    let direct = FILE.find(input);
    let mut path = direct.map(|m| path_in(input, m.end())).unwrap_or_default();
    let root_only = path.starts_with("./");
    if root_only {
        path.drain(..2);
    }
    let body = direct
        .map(|m| input[m.end()..].trim_start_matches(['"', '»', '\x60', ' ', ':', '\n', '\r']))
        .unwrap_or(input)
        .trim();
    let add = verb.starts_with("ajout")
        || verb.starts_with("note")
        || verb.starts_with("mémoris")
        || verb.starts_with("memoris")
        || verb.starts_with("retiens")
        || verb.starts_with("garde");
    let new = add || verb.starts_with("cr") || verb.starts_with("enregistr");
    let update = Update::parse(body);
    let mut matches = vec![];
    if !path.is_empty() {
        for e in c.entries.iter().filter(|e| !e.dir && scope.permits(e)) {
            if e.path.to_lowercase() == path.to_lowercase()
                || !root_only
                    && !path.contains('/')
                    && e.path.rsplit('/').next().unwrap().to_lowercase() == path.to_lowercase()
            {
                matches.push(e)
            }
        }
    } else if !new && let Some(update) = &update {
        let key = update.key.to_lowercase();
        // La mise à jour sans chemin exige une cible unique. Je n'applique
        // jamais une modification au premier résultat d'un classement tronqué.
        c.sync(cancel)?;
        let ids = c.index.as_ref().unwrap().field_documents(&key, cancel)?;
        for e in c.entries.iter().filter(|e| {
            ids.contains(&e.id) && !e.dir && scope.permits(e) && update.targets(&e.path)
        }) {
            ensure!(!cancel.is_cancelled(), "Demande annulée.");
            if c.store
                .read_current(&e.id, &e.rev)?
                .to_lowercase()
                .contains(&key)
            {
                matches.push(e)
            }
            if matches.len() > 3 {
                break;
            }
        }
    }
    if matches.len() > 1 || matches.is_empty() && (path.is_empty() || !new) {
        t.answer = "Quelle fiche dois-je modifier ? Précise le dossier et le nom de la fiche dans une nouvelle consigne. Aucune fiche modifiée.".into();
        if !new
            && !verb.starts_with("remplac")
            && let Some(change) = &update
        {
            // Je n'imprime que les cibles accessibles. Un nom seul ne donne
            // aucune autorisation d'écriture sur un tour ultérieur.
            let paths = matches
                .iter()
                .filter(|e| e.rules.write != "read" && !e.pending)
                .take(3)
                .map(|e| {
                    if e.path.contains('/') {
                        e.path.clone()
                    } else {
                        format!("./{}", e.path)
                    }
                })
                .collect::<Vec<_>>();
            if paths.is_empty() {
                let name = change.entity.unwrap_or("Personnage");
                t.answer.push_str(&format!("\n\nExemple à compléter avec le bon dossier\n\n- « Mets à jour Dossier/{name}.md : {} = {} »", change.key, change.value));
            } else {
                for choice in paths {
                    t.answer.push_str(&format!(
                        "\n\n- « Mets à jour {choice} : {} = {} »",
                        change.key, change.value
                    ));
                }
            }
        }
        return Ok(());
    }
    let (entry, id, rev, before) = if let Some(e) = matches.first() {
        if verb.starts_with("cr") {
            t.answer =
                "Une fiche porte déjà ce nom. Choisis un autre nom ou demande sa mise à jour."
                    .into();
            return Ok(());
        }
        path = e.path.clone();
        ensure!(
            e.size <= MAX_EDIT as u64,
            "Fiche trop longue pour une modification dans le fil. Ouvre-la dans le gestionnaire."
        );
        (
            *e,
            e.id.clone(),
            e.rev.clone(),
            c.store.read_current(&e.id, &e.rev)?,
        )
    } else {
        crate::policy::relative(&path)?;
        let folder = path.rsplit_once('/').map_or("", |v| v.0);
        let Some(dir) = c
            .entries
            .iter()
            .find(|e| e.dir && e.path == folder && scope.permits(e))
        else {
            t.answer="Le dossier choisi est absent ou exclu de ce fil. Vérifie la sélection dans Mémoire permanente.".into();
            return Ok(());
        };
        (dir, String::new(), String::new(), String::new())
    };
    if entry.rules.write == "read" || entry.pending {
        t.answer="Cette fiche ou son dossier est en lecture seule pour IssouAI. Tu peux modifier les droits dans Paramètres → Mémoire et accès → Gérer la mémoire permanente.".into();
        return Ok(());
    }
    let after = if body.is_empty() {
        None
    } else if before.is_empty() && new {
        Some(body.to_owned())
    } else if add {
        Some(format!(
            "{}{}{}",
            before,
            if before.ends_with('\n') { "" } else { "\n" },
            body
        ))
    } else if verb.starts_with("remplac") {
        body.split_once(" par ")
            .filter(|(a, b)| !a.is_empty() && !b.is_empty() && before.matches(*a).count() == 1)
            .map(|(a, b)| before.replacen(a, b, 1))
    } else {
        update.and_then(|change| change.replace(&before, &path))
    };
    let Some(after) = after else {
        t.answer="Je n’ai pas identifié un changement unique. Indique la valeur à remplacer, par exemple « Remplace Jeux/Personnage.md : 25 Divine Orbs par 35 Divine Orbs ». Aucune modification effectuée.".into();
        return Ok(());
    };
    ensure!(
        after.len() <= MAX_EDIT,
        "Texte trop long pour le fil. Utilise le gestionnaire de mémoire."
    );
    ensure!(!cancel.is_cancelled(), "Demande annulée.");
    let proposal = json!({"status":"pending","path":path,"id":id,"rev":rev,"policy":policy_tag(entry),"before":before,"after":after});
    if !preview && t.mode != Mode::Chat {
        c.store.reserve_target(operation(t), &proposal)?;
    }
    t.proposal = proposal;
    if entry.rules.write == "auto" && !preview {
        commit(c, t, &after, false)?;
    } else {
        t.answer =
            "Voici la modification proposée. Tu peux l’ajuster, la valider ou l’ignorer ici."
                .into();
    }
    Ok(())
}

pub(super) fn commit(c: &mut Core, t: &mut Turn, text: &str, approved: bool) -> Result<()> {
    // Une ancienne proposition peut être validée sans repasser par l'aperçu.
    ensure!(!crate::studio::read_only(&t.input), "{READ_ONLY}");
    ensure!(
        text.len() <= MAX_EDIT && !text.trim().is_empty(),
        "Contenu vide ou trop volumineux."
    );
    let proposal = &t.proposal;
    let (id, rev, path) = (
        field(proposal, "id")?,
        field(proposal, "rev")?,
        field(proposal, "path")?,
    );
    let scope = c.scope(t)?;
    let folder = path.rsplit_once('/').map_or("", |v| v.0);
    let allowed = |e: &&Entry| {
        scope.permits(e)
            && if id.is_empty() {
                e.dir && e.path == folder
            } else {
                !e.dir && e.id == id && e.path == path
            }
    };
    let e = c
        .entries
        .iter()
        .find(allowed)
        .context("Cette cible est absente ou exclue de la sélection.")?;
    ensure!(
        policy_tag(e) == field(proposal, "policy")?,
        "Les droits ont changé. Renouvelle ta demande."
    );
    let saved=c.mutate(&json!({"op":"save","operation":operation(t),"origin":"assistant","approved":approved,"path":path,"id":id,"rev":rev,"text":text}))?;
    t.proposal = json!({"status":"applied","path":path,"id":saved["id"],"rev":saved["rev"]});
    t.answer = "La fiche est enregistrée dans la mémoire permanente.".into();
    Ok(())
}
