//! Les commandes du gestionnaire désignent les fiches par identifiant.
//! Je ne déduis aucun droit à partir du texte reçu ou d'un nom de fichier.
use super::{
    journal::{Kind, Plan},
    *,
};

fn field<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    v[key]
        .as_str()
        .with_context(|| format!("Champ de mémoire manquant · {key}"))
}

fn validate_rules(r: &Rules) -> Result<()> {
    ensure!(
        matches!(r.priority.as_str(), "smart" | "high" | "extra"),
        "Priorité inconnue."
    );
    ensure!(
        matches!(r.write.as_str(), "read" | "confirm" | "auto"),
        "Mode d’écriture inconnu."
    );
    ensure!(
        (1..=1000).contains(&r.versions) && (1..=3650).contains(&r.days),
        "Conserve entre 1 et 1 000 versions et entre 1 et 3 650 jours de corbeille."
    );
    if let Some(words) = &r.keywords {
        ensure!(
            words.len() <= 500
                && words.iter().all(|w| !w.trim().is_empty()
                    && w.len() <= 150
                    && !w.chars().any(char::is_control)),
            "La liste de mots-clés contient des entrées vides, trop longues ou trop nombreuses."
        );
    }
    Ok(())
}

fn broader(old: &Rules, new: &Rules) -> bool {
    let level = |r: &Rules| match r.write.as_str() {
        "auto" => 2,
        "confirm" => 1,
        _ => 0,
    };
    level(new) > level(old)
        || new.web
            && (!old.web
                || match (&old.keywords, &new.keywords) {
                    (Some(_), None) => true,
                    (Some(a), Some(b)) => b.iter().any(|w| !a.contains(w)),
                    _ => false,
                })
}

fn preserve_format(old: &str, text: &str) -> String {
    let mut result = text.to_owned();
    if old.starts_with('\u{feff}') && !text.starts_with('\u{feff}') {
        result.insert(0, '\u{feff}');
    }
    // Une zone de texte HTML remet les fins de ligne à LF. Je rétablis
    // le format initial d'un fichier homogène avant de calculer sa révision.
    if !text.contains('\r') && old.contains('\r') {
        let newline = if !old.contains('\n') {
            Some("\r")
        } else if old.split("\r\n").all(|s| !s.contains(['\n', '\r'])) {
            Some("\r\n")
        } else {
            None
        };
        if let Some(newline) = newline {
            result = result.replace('\n', newline);
        }
    }
    result
}

impl Store {
    pub(in crate::knowledge) fn receipt(
        &self,
        operation: &str,
    ) -> Result<Option<(String, String)>> {
        Ok(self
            .db
            .query_row(
                "SELECT id,rev FROM receipts WHERE operation=?1",
                [operation],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?)
    }

    pub(in crate::knowledge) fn reserve_target(
        &self,
        operation: &str,
        proposal: &Value,
    ) -> Result<()> {
        ensure!(!operation.is_empty(), "Identifiant d’opération absent.");
        let rev = field(proposal, "rev")?;
        let target = sha(&serde_json::to_vec(&(
            field(proposal, "id")?,
            field(proposal, "path")?,
            field(proposal, "policy")?,
        ))?);
        self.db.execute(
            "INSERT INTO write_targets(operation,target,rev) VALUES(?1,?2,?3)
             ON CONFLICT(operation) DO NOTHING",
            params![operation, target, rev],
        )?;
        let same: bool = self.db.query_row(
            "SELECT target=?2 AND rev=?3 FROM write_targets WHERE operation=?1",
            params![operation, target, rev],
            |r| r.get(0),
        )?;
        ensure!(
            same,
            "La cible, sa révision ou ses droits ont changé. Vérifie la fiche et renouvelle la demande."
        );
        Ok(())
    }

    fn destination(&self, path: &str, dir: bool) -> Result<&Node> {
        policy::relative(path)?;
        ensure!(
            dir || disk::allowed(path),
            "Choisis une extension .txt ou .md."
        );
        let folder = self
            .tree
            .get(parent(path))
            .filter(|n| n.dir && n.error.is_empty())
            .context("Dossier de destination indisponible.")?;
        let _guards = self.lock_parents(path)?;
        ensure!(
            !disk::exists(&self.root.join(path))? && !self.tree.contains_key(path),
            "Ce nom existe déjà. Choisis un autre nom pour conserver les deux éléments."
        );
        Ok(folder)
    }

    fn branch(&self, n: &Node) -> Result<Vec<Node>> {
        ensure!(!n.path.is_empty(), "La racine de la mémoire est protégée.");
        let group = self
            .tree
            .values()
            .filter(|other| within(&other.path, &n.path))
            .cloned()
            .collect::<Vec<_>>();
        ensure!(
            group.iter().all(|n| n.error.is_empty()),
            "Le dossier contient des fichiers indisponibles. Actualise-le avant de continuer."
        );
        Ok(group)
    }

    fn save(&mut self, v: &Value) -> Result<Value> {
        let who = v["origin"].as_str().unwrap_or("user");
        ensure!(
            matches!(who, "user" | "assistant" | "import"),
            "Origine de sauvegarde inconnue."
        );
        let path = v["path"].as_str().unwrap_or("");
        let id = v["id"].as_str().unwrap_or("");
        let rev = v["rev"].as_str().unwrap_or("");
        let source = field(v, "text")?;
        disk::validate(source.as_bytes())?;
        let operation = v["operation"].as_str().unwrap_or("");
        ensure!(operation.len() <= 180, "Identifiant d’opération trop long.");
        let request = sha(&serde_json::to_vec(&(who, path, id, rev, source))?);
        if !operation.is_empty() {
            let receipt: Option<(String, String, String)> = self
                .db
                .query_row(
                    "SELECT request,id,rev FROM receipts WHERE operation=?1",
                    [operation],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?;
            if let Some((saved, target, version)) = receipt {
                ensure!(
                    request == saved,
                    "Cette opération a déjà été utilisée pour un autre contenu."
                );
                return Ok(json!({"id":target, "rev":version}));
            }
        }
        let (mut plan, text, rules) = if id.is_empty() {
            ensure!(
                rev.is_empty(),
                "Une création ne doit pas viser une ancienne version."
            );
            let dir = self.destination(path, false)?;
            let mut n = Node::new(path.to_owned(), false);
            n.pending = who == "import";
            (
                Plan::new(Kind::New, vec![], vec![n], who),
                source.to_owned(),
                effective(&self.tree, dir),
            )
        } else {
            let old = self.get(id)?;
            old.check(rev)?;
            ensure!(
                !old.dir && (path.is_empty() || path == old.path),
                "La fiche a été déplacée ou renommée."
            );
            ensure!(who != "import", "Un import ne peut pas écraser une fiche.");
            let rules = effective(&self.tree, old);
            let before = self.read_current(id, rev)?;
            let text = preserve_format(&before, source);
            (
                Plan::new(Kind::Save, vec![old.clone()], vec![old.clone()], who),
                text,
                rules,
            )
        };
        if who == "assistant" {
            ensure!(
                rules.enabled && matches!(rules.write.as_str(), "confirm" | "auto"),
                "L’IA ne peut pas écrire dans ce dossier ou cette fiche."
            );
            ensure!(
                rules.write == "auto" || v["approved"] == true,
                "Cette proposition attend ta validation."
            );
        }
        plan.operation = operation.to_owned();
        plan.request = request;
        self.execute(plan, Some(&text))
    }

    fn relocate(&mut self, v: &Value, copy: bool) -> Result<Value> {
        let n = self.get(field(v, "id")?)?;
        n.check(field(v, "rev")?)?;
        let path = field(v, "path")?;
        let destination = self.destination(path, n.dir)?;
        ensure!(
            !within(&path.to_lowercase(), &n.path.to_lowercase()),
            "Un dossier ne peut pas contenir sa propre copie."
        );
        let rules = effective(&self.tree, destination);
        let same_parent = parent(path) == parent(&n.path);
        let before = self.branch(n)?;
        let mut after = Vec::new();
        for old in &before {
            let mut new = old.clone();
            new.path = format!("{path}{}", &old.path[n.path.len()..]);
            policy::relative(&new.path)?;
            if copy {
                new.id = platform::id();
                new.rev = platform::id();
            }
            if !same_parent || copy {
                // La destination fournit les réglages. Un transfert ne vaut
                // jamais autorisation d'élargir les droits d'une fiche.
                new.rules = None;
                if !new.dir && broader(&effective(&self.tree, old), &rules) {
                    new.pending = true;
                }
            }
            after.push(new);
        }
        let kind = if copy { Kind::Copy } else { Kind::Move };
        self.execute(
            Plan::new(kind, before, after, if copy { "copy" } else { "user" }),
            None,
        )
    }

    fn restore(&mut self, v: &Value) -> Result<Value> {
        let id = field(v, "id")?;
        let rev = field(v, "rev")?;
        if let Ok(n) = self.get(id) {
            ensure!(!n.dir, "Sélectionne la version d’une fiche.");
            n.check(v["current"].as_str().unwrap_or(&n.rev))?;
            let text = catalog::body(&self.db, id, rev)?;
            // Une ancienne révision peut contenir des données qui n'ont jamais
            // été autorisées à contribuer au Web ou à être modifiées par l'IA.
            let mut restored = n.clone();
            restored.pending = true;
            return self.execute(
                Plan::new(Kind::Save, vec![n.clone()], vec![restored], "restore"),
                Some(&text),
            );
        }
        let mut after = catalog::trash_nodes(&self.db, id)?;
        let root = after
            .first()
            .context("Élément de la corbeille indisponible.")?;
        ensure!(
            root.id == id && root.rev == rev,
            "L’élément de la corbeille a changé."
        );
        self.destination(&root.path, root.dir)?;
        for n in &mut after {
            n.error.clear();
            n.rules = None;
            n.pending = !n.dir;
        }
        self.execute(Plan::new(Kind::Restore, Vec::new(), after, "restore"), None)
    }

    fn change_rules(&mut self, v: &Value) -> Result<()> {
        let mut n = self.get(field(v, "id")?)?.clone();
        ensure!(
            n.dir && n.error.is_empty(),
            "Les droits s’appliquent à un dossier disponible."
        );
        let value = v.get("rules").context("Réglages manquants.")?;
        let rules: Option<Rules> = serde_json::from_value(value.clone())?;
        if let Some(r) = &rules {
            validate_rules(r)?;
        }
        n.rules = rules;
        n.rev = platform::id();
        let mut next = self.tree.clone();
        next.insert(n.path.clone(), n.clone());
        let tx = self.db.transaction()?;
        catalog::put(&tx, &n)?;
        for item in next
            .values()
            .filter(|item| !item.dir && within(&item.path, &n.path))
        {
            let keep = effective(&next, item).versions;
            if effective(&self.tree, item).versions != keep {
                catalog::trim(&tx, &item.id, keep)?;
            }
        }
        tx.commit()?;
        self.tree = next;
        Ok(())
    }

    fn grant(&mut self, v: &Value) -> Result<()> {
        let ids = v["ids"].as_array().context("Sélection absente.")?;
        ensure!(!ids.is_empty(), "Sélectionne au moins une fiche.");
        let mut updated = Vec::new();
        for id in ids {
            let mut n = self
                .get(id.as_str().context("Identifiant de fiche invalide.")?)?
                .clone();
            ensure!(
                !n.dir && n.pending && n.error.is_empty(),
                "Fiche absente ou déjà autorisée."
            );
            if let Some(revisions) = v.get("revisions") {
                n.check(field(revisions, &n.id)?)?;
            }
            self.read_current(&n.id, &n.rev)?;
            n.pending = false;
            updated.push(n);
        }
        let tx = self.db.transaction()?;
        for n in &updated {
            catalog::put(&tx, n)?;
        }
        tx.commit()?;
        for n in updated {
            self.tree.insert(n.path.clone(), n);
        }
        Ok(())
    }

    fn purge(&mut self, id: &str) -> Result<()> {
        let tx = self.db.transaction()?;
        if let Some(path) = self.ids.get(id) {
            for n in self
                .tree
                .values()
                .filter(|n| !n.dir && within(&n.path, path))
            {
                tx.execute(
                    "DELETE FROM versions WHERE id=?1 AND rev<>?2",
                    params![n.id, n.rev],
                )?;
            }
        } else {
            catalog::purge_batch(&tx, id)?;
        }
        tx.commit()?;
        Ok(())
    }

    pub(in crate::knowledge) fn command(&mut self, v: &Value) -> Result<Value> {
        match field(v, "op")? {
            "mkdir" => {
                let path = field(v, "path")?;
                self.destination(path, true)?;
                let n = Node::new(path.to_owned(), true);
                return self.execute(Plan::new(Kind::New, vec![], vec![n], "user"), None);
            }
            "save" => return self.save(v),
            "move" => return self.relocate(v, false),
            "copy" => return self.relocate(v, true),
            "remove" => {
                let n = self.get(field(v, "id")?)?;
                n.check(field(v, "rev")?)?;
                let group = self.branch(n)?;
                return self.execute(Plan::new(Kind::Remove, group, vec![], "user"), None);
            }
            "rules" => self.change_rules(v)?,
            "grant" => self.grant(v)?,
            "history" => return self.history(field(v, "id")?),
            "trash" => return self.trash(),
            "restore" => return self.restore(v),
            "pin" => {
                let pinned = v["pinned"].as_bool().context("État d’épinglage absent.")?;
                let count = self.db.execute(
                    "UPDATE versions SET pinned=?1 WHERE id=?2 AND rev=?3",
                    params![pinned, field(v, "id")?, field(v, "rev")?],
                )?;
                ensure!(count == 1, "Version indisponible.");
            }
            "purge" => self.purge(field(v, "id")?)?,
            _ => bail!("Action de mémoire inconnue."),
        }
        Ok(json!({}))
    }
}
