//! Je consulte uniquement le catalogue en mémoire. La reconstruction porte
//! sur toutes les fiches indexables, indépendamment de la sélection du fil.
use super::*;
use crate::{platform, policy};
use std::fs;

impl Core {
    pub(super) fn ensure_current(&mut self) -> Result<()> {
        // Si un événement survient pendant le classement, le prochain accès
        // normal devra réconcilier le catalogue avant de servir un résultat.
        match self.watch.as_mut().map(Watch::changes) {
            Some(Ok(paths)) => {
                for path in paths {
                    self.dirty = true;
                    self.store.invalidate(&path);
                }
            }
            _ => {
                self.store.invalidate("");
                self.dirty = true;
            }
        }
        ensure!(
            !self.dirty,
            "Catalogue à actualiser. Ouvre la mémoire puis relance l’indexation."
        );
        Ok(())
    }

    fn replace_index(&mut self, cancel: &CancellationToken) -> Result<(usize, usize)> {
        let root = self.root.join("Mémoire interne");
        let target = policy::safe_join(&root, "memoire-recherche.sqlite3")?;
        let staged = policy::safe_join(&root, &format!("index-{}.sqlite3", platform::id()))?;
        fs::File::create_new(&staged)?;
        let result = (|| {
            let mut fresh = Index::temporary(&staged)?;
            fresh.sync(&self.store, &self.entries, cancel, &mut |_, _| {})?;
            let counts = fresh.verify(&self.entries, cancel, true)?;
            drop(fresh);
            // Je relis les révisions originales après la construction, sans
            // ouvrir de transaction d'écriture sur le catalogue ni la corbeille.
            for e in self
                .entries
                .iter()
                .filter(|e| !e.dir && e.rules.enabled && e.error.is_empty())
            {
                ensure!(!cancel.is_cancelled(), "Reconstruction annulée.");
                self.store.read_current(&e.id, &e.rev)?;
            }
            self.ensure_current()?;
            super::super::store::check_regular(&staged)?;
            super::super::store::check_regular(&target)?;
            ensure!(!cancel.is_cancelled(), "Reconstruction annulée.");
            // Le dernier handle SQLite ferme le journal WAL. Si un autre
            // lecteur l'utilise encore, je garde l'ensemble en place.
            drop(self.index.take());
            self.rebuild = true;
            for suffix in ["-wal", "-shm", "-journal"] {
                ensure!(
                    !root
                        .join(format!("memoire-recherche.sqlite3{suffix}"))
                        .try_exists()?,
                    "Index occupé. L’ancien ensemble reste en place."
                );
            }
            self.ensure_current()?;
            ensure!(!cancel.is_cancelled(), "Reconstruction annulée.");
            // Les deux fichiers sont dans le même répertoire. Je ne supprime
            // jamais l'original avant le remplacement atomique de Windows.
            fs::rename(&staged, &target)
                .context("Impossible de remplacer l’index. Vérifie les accès et les verrous.")?;
            self.index = Some(Index::open(&root)?);
            self.rebuild = false;
            Ok(counts)
        })();
        if result.is_err() {
            let _ = fs::remove_file(staged);
        }
        result
    }
}

impl Library {
    // Une ancienne référence peut pointer sur une révision conservée, ou
    // sur une révision purgée. Je ne renvoie ni son nom, ni son contenu.
    pub(crate) fn unavailable(&self, t: &Turn, numbers: &[usize]) -> Option<usize> {
        if numbers.is_empty() {
            return Some(0);
        }
        let mut guard = self.inner.try_lock().ok()?;
        let c = guard.as_mut()?;
        c.ensure_current().ok()?;
        if c.db.project(&t.thread).ok()? != t.checkpoint.project {
            return None;
        }
        let selection = c.effective_selection(t).ok()?;
        let scope = c.selected_scope(&selection.1);
        let mut unavailable = 0;
        for &number in numbers {
            let p = t.memory.get(number.checked_sub(1)?)?;
            if !c
                .entries
                .iter()
                .any(|e| !e.dir && e.id == p.id && scope.permits(e))
                || !c
                    .store
                    .read(&p.id, &p.rev)
                    .is_ok_and(|text| text.get(p.first_byte..p.last_byte).is_some())
            {
                unavailable += 1;
            }
        }
        c.ensure_current().ok()?;
        if c.effective_selection(t).ok()? != selection
            || c.db.project(&t.thread).ok()? != t.checkpoint.project
        {
            return None;
        }
        Some(unavailable)
    }

    pub(crate) fn inspect_index(&self, cancel: &CancellationToken, rebuild: bool) -> Result<Value> {
        ensure!(!cancel.is_cancelled(), "Contrôle de l’index annulé.");
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| anyhow::anyhow!("Catalogue occupé."))?;
        let c = guard
            .as_mut()
            .context("Ouvre la mémoire pour actualiser son catalogue.")?;
        c.ensure_current()?;
        let (documents, passages) = if rebuild {
            c.replace_index(cancel)?
        } else if let Some(index) = c.index.as_ref().filter(|_| !c.rebuild) {
            index.verify(&c.entries, cancel, false)?
        } else if !c
            .entries
            .iter()
            .any(|e| !e.dir && e.rules.enabled && e.error.is_empty())
            && c.index.is_none()
        {
            (0, 0)
        } else {
            return Ok(
                json!({"ready":false,"rebuilt":false,"documents":null,"passages":null,
                "message":"Des fiches restent à indexer. Reprends l’indexation."}),
            );
        };
        c.ensure_current()?;
        Ok(json!({"ready":true, "documents":documents, "passages":passages, "rebuilt":rebuild}))
    }
}
