//! Je relis les échanges d'origine. Une suppression ou un détachement prend
//! effet dès le prochain appel, sans index de résumés à purger à part.
use super::*;

impl Storage {
    pub(crate) fn visit_memory(&self, current: &Turn, mut visit: impl FnMut(Turn)) -> Result<()> {
        let project = &current.checkpoint.project;
        if !valid_id(&current.thread)
            || (!project.is_empty() && (!valid_id(project) || current.mode != Mode::Dev))
        {
            return Ok(());
        }
        let resume = &current.checkpoint.parent;
        let before = if resume.is_empty() {
            &current.id
        } else if current.checkpoint.origin.is_empty() {
            resume
        } else {
            &current.checkpoint.origin
        };
        let db = self.connect()?;
        // Une reprise n'absorbe pas les missions postérieures à sa demande.
        // Je vérifie aussi le rattachement actuel de chaque fil de projet.
        // Les corps JSON, parfois volumineux, sont lus un à un et dans l'ordre
        // inverse afin que la correction la plus récente l'emporte.
        let mut query = db.prepare(
            "SELECT id,thread,body,status FROM turns
             WHERE status IN ('done','partial')
               AND rowid < COALESCE((SELECT rowid FROM turns WHERE id=?1 AND thread=?2),?3)
               AND ((?4='' AND thread=?2) OR
                    (?4<>'' AND EXISTS (SELECT 1 FROM config WHERE key='project:'||?2 AND value=?4)
                     AND thread IN
                      (SELECT substr(key,9) FROM config WHERE key GLOB 'project:*' AND value=?4)))
             ORDER BY rowid DESC",
        )?;
        let missing = if resume.is_empty() { i64::MAX } else { 0 };
        let mut rows = query.query(params![before, current.thread, missing, project])?;
        while let Some(row) = rows.next()? {
            let t = Self::decode(row.get(2)?, row.get(3)?)?;
            if t.id == row.get::<_, String>(0)?
                && t.thread == row.get::<_, String>(1)?
                && t.checkpoint.project == *project
                && (project.is_empty() || t.mode == Mode::Dev)
                && valid_id(&t.id)
            {
                visit(t);
            }
        }
        Ok(())
    }
}
