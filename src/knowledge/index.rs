//! J'indexe les termes des passages, pas les réponses du modèle. La copie
//! originale reste indispensable au moment de justifier un résultat.
use super::{Entry, Passage, store::Store};
use crate::{policy, search};
use anyhow::{Result, ensure};
use rusqlite::{Connection, params};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    ops::Range,
    path::Path,
    sync::LazyLock,
};
use tokio_util::sync::CancellationToken;

pub(super) struct Index {
    db: Connection,
    pub updated: usize,
}

fn fold(c: char) -> char {
    match c {
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'î' | 'ï' => 'i',
        'ô' | 'ö' => 'o',
        'à' | 'â' | 'ä' => 'a',
        'û' | 'ü' | 'ù' => 'u',
        'ç' => 'c',
        _ => c,
    }
}

fn base(word: &str) -> &str {
    if matches!(word, "windows" | "linux" | "macos" | "ios") {
        return word;
    }
    let w = if word.len() >= 5 && !word.ends_with("ss") {
        word.strip_suffix('s').unwrap_or(word)
    } else {
        word
    };
    match w {
        "combien" | "quantite" | "dosage" | "dose" | "proportion" => "quantite",
        "four" | "cuisson" | "cuire" | "cuit" | "enfourner" => "cuisson",
        "degre" | "chauffer" | "chaleur" | "temperature" => "temperature",
        "duree" | "temps" | "longtemps" | "minute" | "delai" => "duree",
        "or" | "prix" | "budget" | "cout" | "depense" | "coute" | "tarif" => "budget",
        "somme" | "total" => "total",
        "gramme" | "grammes" | "masse" | "poids" | "pese" => "masse",
        "fabrication" | "fabriquer" | "production" | "produire" => "production",
        "reference" | "ref" | "article" => "reference",
        "procedure" | "consigne" | "protocole" | "instruction" => "procedure",
        "reglage" | "parametre" | "configurer" | "configuration" => "reglage",
        "sauvegarder" | "backup" | "sauvegarde" => "sauvegarde",
        "entretien" | "maintenance" | "entretenir" => "entretien",
        "controle" | "verification" | "verifier" => "controle",
        "melanger" | "melange" | "mixer" => "melange",
        "ingredient" | "composition" | "recette" => "recette",
        "league" | "ligue" => "ligue",
        "patch" | "version" | "correctif" => "version",
        "perso" | "personnage" | "character" | "build" => "personnage",
        "town" | "ville" | "city" => "ville",
        "ameliore" | "ameliorer" | "optimiser" => "ameliorer",
        "skill" | "competence" => "competence",
        "damage" | "degat" => "degat",
        _ => w,
    }
}
pub(super) fn tokens(text: &str) -> BTreeSet<String> {
    static STOP: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
        "a ai au aux avec bien cette cet ces ce cela de des dans donne donner du elle en est et eux il ils ici je la le les leur lui la ma me mes mon nos notre nous on par pas pour qu que quel quels quelle quelles quoi qui sa se ses son sur sans suis ta tes toi ton tu un une vos votre vous y apres comme alors selon donc moi faut faire utilise utiliser veux peut peux puis plus moins mot mots peux dis dit sont avoir avez merci info infos information informations comment pour quoi pourquoi besoin voudrais trouve retrouver cherche indique explique reponds reponse phrase phrases donnez demande savoir uniquement aussi partir ligne lignes source sources note notes memoire permanente personnel personnelle personnelles dossier dossiers fichier fichiers document documents fiche fiches dans web internet maintenant ainsi autre autres tout tous toutes mon quand combien where what the and how for this".split_whitespace().collect()
    });
    let mut result = BTreeSet::new();
    for word in text.split(|c: char| !c.is_alphanumeric()) {
        if word.is_empty()
            || word.len() > 96
            || word.len() < 2 && !word.as_bytes()[0].is_ascii_digit()
        {
            continue;
        }
        let mut key = word.to_lowercase().chars().map(fold).collect::<String>();
        if STOP.contains(key.as_str()) {
            continue;
        }
        if key == "poe" || key == "poe2" {
            result.extend(["path".to_owned(), "exile".to_owned()]);
        }
        let stem = base(&key);
        if stem != key {
            key = stem.to_owned()
        }
        result.insert(key);
    }
    result
}

fn term_string(text: &str) -> String {
    tokens(text).into_iter().collect::<Vec<_>>().join(" ")
}

struct Block {
    bytes: Range<usize>,
    start: usize,
    end: usize,
    section: String,
}

fn blocks(text: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut section = String::new();
    let mut start = 0;
    let mut pos = 0;
    let mut line = 1;
    let mut first = 1;
    let mut previous_empty = false;
    for raw in text.split_inclusive('\n') {
        let trimmed = raw.trim_start_matches('\u{feff}').trim();
        let heading = trimmed.starts_with('#') && trimmed.trim_start_matches('#').starts_with(' ');
        let version_boundary =
            trimmed.to_lowercase().starts_with("version ") && !search::versions(trimmed).is_empty();
        if pos > start
            && (heading
                || version_boundary
                || pos - start + raw.len() > 1400
                || previous_empty && pos - start >= 830)
        {
            blocks.push(Block {
                bytes: start..pos,
                start: first,
                end: line - 1,
                section: section.clone(),
            });
            first = line;
            start = pos;
        }
        if heading {
            section = trimmed
                .trim_start_matches('#')
                .trim()
                .chars()
                .take(180)
                .collect()
        }
        previous_empty = trimmed.is_empty();
        pos += raw.len();
        while pos - start > 1550 {
            let mut end = text.floor_char_boundary(start + 1380);
            if let Some((i, c)) = text[start..end]
                .char_indices()
                .rev()
                .take(85)
                .find(|(_, c)| c.is_whitespace())
            {
                end = start + i + c.len_utf8()
            }
            blocks.push(Block {
                bytes: start..end,
                start: first,
                end: line,
                section: section.clone(),
            });
            start = end;
            first = line;
        }
        line += 1;
    }
    if start < pos {
        blocks.push(Block {
            bytes: start..pos,
            start: first,
            end: line - 1,
            section,
        })
    }
    blocks
}

impl Index {
    fn initialize(db: Connection) -> Result<Self> {
        db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA secure_delete=ON;
                PRAGMA synchronous=NORMAL; PRAGMA temp_store=MEMORY;
                CREATE TABLE IF NOT EXISTS docs(id TEXT PRIMARY KEY, rev TEXT, path TEXT, lo INTEGER, hi INTEGER);
                CREATE VIRTUAL TABLE IF NOT EXISTS passages USING fts5(
                label, terms, fid UNINDEXED, first UNINDEXED, last UNINDEXED,
                a UNINDEXED,b UNINDEXED, versions UNINDEXED, section UNINDEXED,
                tokenize='unicode61 remove_diacritics 2');")?;
        Ok(Self { db, updated: 0 })
    }

    pub fn open(root: &Path) -> Result<Self> {
        let path = policy::safe_join(root, "memoire-recherche.sqlite3")?;
        for suffix in ["", "-journal", "-wal", "-shm"] {
            super::store::check_regular(&root.join(format!("memoire-recherche.sqlite3{suffix}")))?;
        }
        let init = |db: Connection| -> Result<Self> {
            db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA journal_mode=WAL;")?;
            Self::initialize(db)
        };
        match Connection::open(&path)
            .map_err(anyhow::Error::from)
            .and_then(init)
        {
            Ok(i) => Ok(i),
            Err(error) => {
                // Seule la base de recherche est remplaçable. Une erreur de
                // droits ou un verrou ne doit jamais provoquer de renommage.
                if error
                    .downcast_ref::<rusqlite::Error>()
                    .and_then(|e| e.sqlite_error_code())
                    .is_some_and(|c| {
                        matches!(
                            c,
                            rusqlite::ErrorCode::DatabaseCorrupt
                                | rusqlite::ErrorCode::NotADatabase
                        )
                    })
                {
                    std::fs::rename(
                        &path,
                        root.join(format!("index-invalide-{}.bak", crate::platform::id())),
                    )?;
                    init(Connection::open(path)?)
                } else {
                    Err(error)
                }
            }
        }
    }

    pub fn temporary(path: &Path) -> Result<Self> {
        let db = Connection::open(path)?;
        db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA journal_mode=DELETE;")?;
        Self::initialize(db)
    }

    // Seule la copie de travail reçoit la commande spéciale d'intégrité FTS.
    // L'index de service reste strictement en lecture pendant une inspection.
    pub fn verify(
        &self,
        entries: &[Entry],
        cancel: &CancellationToken,
        staged: bool,
    ) -> Result<(usize, usize)> {
        ensure!(!cancel.is_cancelled(), "Contrôle de l’index annulé.");
        let result: String = self
            .db
            .query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
        ensure!(
            result == "ok",
            "L’intégrité de l’index n’a pas pu être confirmée."
        );
        if staged {
            self.db.execute(
                "INSERT INTO passages(passages) VALUES('integrity-check')",
                [],
            )?;
        }
        let mut current: HashMap<_, _> = entries
            .iter()
            .filter(|e| !e.dir && e.rules.enabled && e.error.is_empty())
            .map(|e| (e.id.as_str(), (e.rev.as_str(), e.path.as_str())))
            .collect();
        let docs = current.len();
        let mut statement = self.db.prepare("SELECT id,rev,path FROM docs")?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            ensure!(!cancel.is_cancelled(), "Contrôle de l’index annulé.");
            let id: String = row.get(0)?;
            let rev: String = row.get(1)?;
            let path: String = row.get(2)?;
            ensure!(
                current.remove(id.as_str()) == Some((rev.as_str(), path.as_str())),
                "Révisions à actualiser."
            );
        }
        ensure!(current.is_empty(), "Des fiches restent à indexer.");
        let count: i64 = self
            .db
            .query_row("SELECT count(*) FROM passages", [], |row| row.get(0))?;
        Ok((docs, usize::try_from(count)?))
    }

    pub fn sync(
        &mut self,
        store: &Store,
        entries: &[Entry],
        cancel: &CancellationToken,
        progress: &mut dyn FnMut(usize, usize),
    ) -> Result<()> {
        self.updated = 0;
        let mut old: HashMap<String, (String, String, i64, i64)> = self
            .db
            .prepare("SELECT id,rev,path,lo,hi FROM docs")?
            .query_map([], |r| {
                Ok((r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let mut changed = Vec::new();
        for f in entries
            .iter()
            .filter(|e| !e.dir && e.error.is_empty() && e.rules.enabled)
        {
            let previous = old.remove(&f.id);
            if !previous
                .as_ref()
                .is_some_and(|(r, p, _, _)| r == &f.rev && p == &f.path)
            {
                changed.push((f, previous))
            }
        }
        if !old.is_empty() {
            let tx = self.db.transaction()?;
            for (id, (_, _, lo, hi)) in old {
                tx.execute(
                    "DELETE FROM passages WHERE rowid BETWEEN ?1 AND ?2",
                    params![lo, hi],
                )?;
                tx.execute("DELETE FROM docs WHERE id=?1", [id])?;
            }
            tx.commit()?;
        }
        if !changed.is_empty() {
            progress(0, changed.len())
        }
        for group in changed.chunks(64) {
            let tx = self.db.transaction()?;
            let mut insert = tx.prepare_cached(
                "INSERT INTO passages(label,terms,fid,first,last,a,b,versions,section)
                VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            )?;
            for (f, previous) in group {
                ensure!(!cancel.is_cancelled(), "Indexation annulée.");
                let body = store.read_current(&f.id, &f.rev)?;
                // L'ancienne révision reste complète si la lecture ou la
                // transaction de remplacement est interrompue.
                if let Some((_, _, lo, hi)) = previous {
                    tx.execute(
                        "DELETE FROM passages WHERE rowid BETWEEN ?1 AND ?2",
                        params![lo, hi],
                    )?;
                    tx.execute("DELETE FROM docs WHERE id=?1", [&f.id])?;
                }
                let mut lo = 0;
                let mut hi = -1;
                let name = f.path.rsplit_once('.').map_or(f.path.as_str(), |v| v.0);
                let file_versions = search::versions(name);
                let mut active = file_versions.clone();
                for b in blocks(&body) {
                    ensure!(!cancel.is_cancelled(), "Indexation annulée.");
                    let part = &body[b.bytes.clone()];
                    if part.trim().is_empty() {
                        continue;
                    }
                    let mut vs = search::versions(part);
                    if vs.is_empty() {
                        vs = search::versions(&b.section)
                    }
                    if vs.is_empty() {
                        vs = active.clone()
                    } else {
                        active.clone_from(&vs)
                    }
                    if !file_versions.is_empty() && vs.iter().any(|v| !file_versions.contains(v)) {
                        continue;
                    }
                    let label = term_string(&format!("{name} {}", b.section));
                    insert.execute(params![
                        label,
                        term_string(part),
                        f.id,
                        b.start as i64,
                        b.end as i64,
                        b.bytes.start as i64,
                        b.bytes.end as i64,
                        vs.join(" "),
                        b.section
                    ])?;
                    hi = tx.last_insert_rowid();
                    if lo == 0 {
                        lo = hi
                    }
                }
                tx.execute(
                    "INSERT INTO docs VALUES(?,?,?,?,?)",
                    params![f.id, f.rev, f.path, lo, hi],
                )?;
                self.updated += 1;
            }
            drop(insert);
            tx.commit()?;
            progress(self.updated, changed.len());
        }
        Ok(())
    }

    pub fn field_documents(
        &self,
        field: &str,
        cancel: &CancellationToken,
    ) -> Result<HashSet<String>> {
        let query = tokens(field)
            .into_iter()
            .map(|term| format!("terms:\"{term}\""))
            .collect::<Vec<_>>()
            .join(" OR ");
        let mut ids = HashSet::new();
        if !query.is_empty() {
            let mut stmt = self
                .db
                .prepare_cached("SELECT DISTINCT fid FROM passages WHERE passages MATCH ?")?;
            let mut rows = stmt.query([query])?;
            while let Some(row) = rows.next()? {
                ensure!(!cancel.is_cancelled(), "Demande annulée.");
                ids.insert(row.get(0)?);
            }
        }
        Ok(ids)
    }

    pub fn find(
        &self,
        source: &str,
        allowed: &HashMap<&str, &Entry>,
        prefer: &[String],
        limit: usize,
        cancel: &CancellationToken,
    ) -> Result<Vec<Passage>> {
        let versions = search::versions(source);
        let requested = search::product_versions(source, "", &versions);
        let mut words = tokens(&search::without_versions(source));
        if !versions.is_empty() {
            words.remove("version");
        }
        let specifics = words.iter().filter(|w| !generic(w)).count();
        let query = words
            .iter()
            .filter(|w| specifics == 0 || !generic(w))
            .take(40)
            .map(|w| format!("\"{w}\""))
            .collect::<Vec<_>>();
        let mut matches = Vec::new();
        if query.is_empty() && prefer.is_empty() {
            return Ok(vec![]);
        }
        // La liste d'identifiants autorisés est vérifiée avant le score et
        // avant toute limitation. Pas de BM25 dépendant des dossiers masqués.
        let mut visit = |row: &rusqlite::Row, from_previous: bool| -> Result<()> {
            ensure!(!cancel.is_cancelled(), "Recherche annulée.");
            let id: String = row.get(0)?;
            let Some(entry) = allowed.get(id.as_str()) else {
                return Ok(());
            };
            let vs: String = row.get(1)?;
            let found = vs.split_whitespace().collect::<Vec<_>>();
            if !versions.is_empty() && (found.len() != 1 || !versions.iter().any(|v| v == found[0]))
            {
                return Ok(());
            }
            let label: String = row.get(2)?;
            let terms: String = row.get(3)?;
            let mut score = 0i32;
            let mut hit = 0;
            let mut body_hit = false;
            for k in label.split_whitespace().chain(terms.split_whitespace()) {
                if !words.contains(k) {
                    continue;
                }
                if !generic(k) {
                    hit += 1
                }
                score += if generic(k) { 1 } else { 5 };
            }
            for k in label.split_whitespace() {
                if words.contains(k) {
                    score += 3
                }
            }
            for k in terms.split_whitespace() {
                if words.contains(k) {
                    body_hit = true;
                    break;
                }
            }
            if !from_previous
                && (score == 0 || (specifics > 0 && hit == 0) || (!body_hit && hit == 0))
            {
                return Ok(());
            }
            let product = if requested.is_empty() {
                None
            } else {
                let Some(i) = requested.iter().position(|pair| {
                    pair.version == vs && product_matches(&pair.product, &label, &terms)
                }) else {
                    return Ok(());
                };
                Some(i)
            };
            if !body_hit {
                score -= 2
            }
            if prefer.contains(&id) {
                score += 12
            }
            score += match entry.rules.priority.as_str() {
                "high" => 5,
                "extra" => -2,
                _ => 0,
            };
            let start = row.get::<_, u32>(4)? as usize;
            let section: String = row.get(8)?;
            let title = if section.is_empty() {
                entry.path.clone()
            } else {
                format!("{} · {section}", entry.path)
            };
            matches.push((
                score,
                product,
                Passage {
                    id,
                    rev: entry.rev.clone(),
                    start,
                    end: row.get::<_, u32>(5)? as usize,
                    first_byte: row.get::<_, u32>(6)? as usize,
                    last_byte: row.get::<_, u32>(7)? as usize,
                    priority: entry.rules.priority.clone(),
                    title,
                    ..Default::default()
                },
            ));
            Ok(())
        };
        let columns = "SELECT fid,versions,label,terms,first,last,a,b,section FROM passages";
        if !query.is_empty() {
            let mut stmt = self
                .db
                .prepare_cached(&format!("{columns} WHERE passages MATCH ?"))?;
            let mut rows = stmt.query([query.join(" OR ")])?;
            while let Some(row) = rows.next()? {
                visit(row, false)?;
            }
        }
        for id in prefer.iter().take(3) {
            let mut stmt=self.db.prepare_cached(&format!("{columns} WHERE rowid BETWEEN (SELECT lo FROM docs WHERE id=?1) AND (SELECT hi FROM docs WHERE id=?1) LIMIT 3"))?;
            let mut rows = stmt.query([id])?;
            while let Some(row) = rows.next()? {
                visit(row, true)?;
            }
        }
        matches.sort_unstable_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.2.title.cmp(&b.2.title))
                .then_with(|| a.2.first_byte.cmp(&b.2.first_byte))
        });
        let mut distinct = HashSet::new();
        let mut out = Vec::new();
        // Chaque version demandée et chaque autre fiche pertinente a sa chance
        // avant de reprendre plusieurs extraits d'un même document.
        for index in 0..requested.len() {
            if let Some((_, _, m)) = matches.iter().find(|(_, v, _)| *v == Some(index)) {
                distinct.insert(m.id.clone());
                out.push(m.clone());
            }
        }
        for (_, _, m) in &matches {
            if out.len() >= limit {
                break;
            }
            if distinct.insert(m.id.clone()) {
                out.push(m.clone());
            }
        }
        for (_, _, m) in matches {
            if out.len() >= limit {
                break;
            }
            if !out
                .iter()
                .any(|p| p.id == m.id && p.first_byte == m.first_byte)
            {
                out.push(m);
            }
        }
        out.truncate(limit);
        Ok(out)
    }
}

fn generic(w: &str) -> bool {
    matches!(
        w,
        "quantite"
            | "version"
            | "budget"
            | "duree"
            | "reglage"
            | "reference"
            | "procedure"
            | "information"
            | "utiliser"
            | "contenir"
            | "valeur"
            | "ameliorer"
            | "jeu"
            | "recette"
            | "production"
            | "masse"
            | "nom"
    )
}

fn product_matches(product: &str, label: &str, body: &str) -> bool {
    if product.is_empty() {
        return true;
    }
    let contains = |term: &str| {
        label
            .split_whitespace()
            .chain(body.split_whitespace())
            .any(|w| w == term)
    };
    match product {
        "Path of Exile 2" => {
            contains("poe2") || contains("path") && contains("exile") && contains("2")
        }
        "Path of Exile" => contains("path") && contains("exile") && !contains("poe2"),
        name => contains(name),
    }
}
