//! Le catalogue fait autorité pour les révisions passées, jamais pour le
//! texte courant. Le texte de la version courante sert à restaurer une fiche
//! supprimée depuis Windows sans inventer des sauvegardes intermédiaires.
use super::*;

pub(super) fn open(dir: &Path) -> Result<Connection> {
    for suffix in ["", "-journal", "-wal", "-shm"] {
        disk::check_regular(&dir.join(format!("catalogue.sqlite3{suffix}")))?;
    }
    let mut db = Connection::open(dir.join("catalogue.sqlite3"))?;
    db.busy_timeout(std::time::Duration::from_secs(5))?;
    db.execute_batch(
        "PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL; PRAGMA secure_delete=ON;",
    )?;
    let tx = db.transaction()?;
    let version: u32 = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
    ensure!(
        version <= 1,
        "Le catalogue de mémoire nécessite une version plus récente d’IssouAI."
    );
    if version == 0 {
        tx.execute_batch(
            "CREATE TABLE nodes(id TEXT PRIMARY KEY, data TEXT NOT NULL);
             CREATE TABLE versions(seq INTEGER PRIMARY KEY, id TEXT NOT NULL, rev TEXT NOT NULL,
                path TEXT NOT NULL, stamp INTEGER NOT NULL, origin TEXT NOT NULL, hash TEXT NOT NULL,
                body BLOB NOT NULL, pinned INTEGER NOT NULL DEFAULT 0, UNIQUE(id,rev));
             CREATE INDEX versions_file ON versions(id,seq DESC);
             CREATE TABLE trash(id TEXT PRIMARY KEY, batch TEXT NOT NULL, data TEXT NOT NULL,
                stamp INTEGER NOT NULL, expires INTEGER NOT NULL, origin TEXT NOT NULL);
             CREATE INDEX trash_group ON trash(batch);
             CREATE INDEX trash_expiration ON trash(expires);
             CREATE TABLE journal(id INTEGER PRIMARY KEY CHECK(id=1), plan TEXT NOT NULL, done INTEGER NOT NULL);
             CREATE TABLE receipts(operation TEXT PRIMARY KEY, request TEXT NOT NULL, id TEXT NOT NULL, rev TEXT NOT NULL);
             PRAGMA user_version=1;"
        )?;
    }
    // Une réservation survit aussi à une coupure avant la création du journal.
    // Je ne duplique ni le texte de la demande ni celui de la fiche.
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS write_targets(
            operation TEXT PRIMARY KEY, target TEXT NOT NULL, rev TEXT NOT NULL
        );",
    )?;
    tx.commit()?;
    Ok(db)
}

pub(super) fn put(db: &Connection, node: &Node) -> Result<()> {
    db.prepare_cached(
        "INSERT INTO nodes(id,data) VALUES (?1,?2)
        ON CONFLICT(id) DO UPDATE SET data=excluded.data",
    )?
    .execute(params![node.id, serde_json::to_string(node)?])?;
    Ok(())
}

pub(super) fn version(
    db: &Connection,
    node: &Node,
    text: &str,
    stamp: i64,
    origin: &str,
) -> Result<()> {
    db.prepare_cached(
        "INSERT INTO versions(id,rev,path,stamp,origin,hash,body)
        VALUES(?1,?2,?3,?4,?5,?6,?7)",
    )?
    .execute(params![
        node.id,
        node.rev,
        node.path,
        stamp,
        origin,
        node.hash,
        text.as_bytes()
    ])?;
    Ok(())
}

pub(super) fn body(db: &Connection, id: &str, rev: &str) -> Result<String> {
    let (data, hash): (Vec<u8>, String) = db
        .query_row(
            "SELECT body,hash FROM versions WHERE id=?1 AND rev=?2",
            params![id, rev],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .context("Version indisponible.")?;
    ensure!(sha(&data) == hash, "La version conservée est endommagée.");
    disk::validate(&data)?;
    Ok(String::from_utf8(data)?)
}

pub(super) fn trim(db: &Connection, id: &str, keep: u32) -> Result<()> {
    db.prepare_cached(
        "DELETE FROM versions WHERE id=?1 AND pinned=0 AND seq NOT IN
        (SELECT seq FROM versions WHERE id=?1 ORDER BY seq DESC LIMIT ?2)",
    )?
    .execute(params![id, keep.max(1)])?;
    Ok(())
}

pub(super) fn discard(
    db: &Connection,
    node: &Node,
    batch: &str,
    now: i64,
    days: u32,
    origin: &str,
) -> Result<()> {
    db.prepare_cached("DELETE FROM nodes WHERE id=?1")?
        .execute([&node.id])?;
    // Une entrée incompatible jamais lue ne contient rien à restaurer.
    if node.dir || !node.hash.is_empty() {
        let expires = now + i64::from(days) * DAY_MS;
        db.prepare_cached(
            "INSERT INTO trash(id,batch,data,stamp,expires,origin) VALUES(?1,?2,?3,?4,?5,?6)",
        )?
        .execute(params![
            node.id,
            batch,
            serde_json::to_string(node)?,
            now,
            expires,
            origin
        ])?;
        // Lors d'un retrait Windows, je découvre le parent avant ses enfants.
        // La branche restaurable reste entière jusqu'au dernier délai demandé.
        if node.id != batch && origin == "windows" {
            db.prepare_cached("UPDATE trash SET expires=?2 WHERE id=?1 AND expires<?2")?
                .execute(params![batch, expires])?;
        }
    }
    Ok(())
}

pub(super) fn purge_batch(db: &Connection, batch: &str) -> Result<()> {
    db.execute(
        "DELETE FROM versions WHERE id IN (SELECT id FROM trash WHERE batch=?1)",
        [batch],
    )?;
    db.execute("DELETE FROM trash WHERE batch=?1", [batch])?;
    Ok(())
}

pub(super) fn expire(db: &Connection, now: i64) -> Result<()> {
    // Une branche restaurable reste entière si une de ses révisions est épinglée.
    let mut query = db.prepare(
        "SELECT t.batch FROM trash t WHERE t.id=t.batch AND t.expires<=?1
        AND NOT EXISTS (SELECT 1 FROM trash a JOIN versions v ON v.id=a.id
                        WHERE a.batch=t.batch AND v.pinned=1)",
    )?;
    let batches = query
        .query_map([now], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for batch in batches {
        purge_batch(db, &batch)?;
    }
    Ok(())
}

pub(super) fn trash_nodes(db: &Connection, batch: &str) -> Result<Vec<Node>> {
    let mut stmt = db.prepare("SELECT data FROM trash WHERE batch=?1")?;
    let mut nodes = Vec::new();
    for row in stmt.query_map([batch], |r| r.get::<_, String>(0))? {
        nodes.push(serde_json::from_str::<Node>(&row?)?);
    }
    nodes.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(nodes)
}

impl Store {
    pub(super) fn reload(&mut self) -> Result<()> {
        let mut stmt = self.db.prepare("SELECT data FROM nodes")?;
        let mut tree = Tree::new();
        for row in stmt.query_map([], |r| r.get::<_, String>(0))? {
            let node: Node = serde_json::from_str(&row?)?;
            ensure!(
                storage::valid_id(&node.id),
                "Identifiant de mémoire invalide."
            );
            if !node.path.is_empty() {
                policy::relative(&node.path)?;
            }
            ensure!(
                tree.insert(node.path.clone(), node).is_none(),
                "Doublon dans le catalogue de mémoire."
            );
        }
        self.ids = tree
            .values()
            .map(|n| (n.id.clone(), n.path.clone()))
            .collect();
        self.tree = tree;
        Ok(())
    }

    pub(super) fn history(&self, id: &str) -> Result<Value> {
        let mut stmt = self.db.prepare(
            "SELECT path,rev,stamp,origin,pinned FROM versions WHERE id=?1 ORDER BY seq DESC",
        )?;
        let items = stmt
            .query_map([id], |r| {
                Ok(json!({
                    "id":id, "path":r.get::<_,String>(0)?, "rev":r.get::<_,String>(1)?,
                    "stamp":r.get::<_,i64>(2)?, "origin":r.get::<_,String>(3)?,
                    "pinned":r.get::<_,bool>(4)?
                }))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(json!({"items":items}))
    }

    pub(super) fn trash(&self) -> Result<Value> {
        let mut stmt = self.db.prepare(
            "SELECT t.data, t.stamp, t.origin, t.expires,
             EXISTS(SELECT 1 FROM versions v JOIN trash child ON child.id=v.id
                    WHERE child.batch=t.batch AND v.pinned=1)
             FROM trash t WHERE t.batch=t.id ORDER BY t.stamp DESC, t.id",
        )?;
        let mut rows = stmt.query([])?;
        let mut items = Vec::new();
        while let Some(row) = rows.next()? {
            let n: Node = serde_json::from_str(&row.get::<_, String>(0)?)?;
            items.push(json!({"id":n.id, "path":n.path, "dir":n.dir, "rev":n.rev,
                "stamp":row.get::<_,i64>(1)?, "origin":row.get::<_,String>(2)?,
                "expires":row.get::<_,i64>(3)?, "pinned":row.get::<_,bool>(4)?}));
        }
        Ok(json!({"items":items}))
    }
}
