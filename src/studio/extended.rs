//! Je conserve le même espace de noms pour l'arbre, les patchs et les tests.
//! Une extension reste sous @identifiant dans la copie, sans chemin absolu.
use super::*;

const MAX_ENTRIES: usize = 6_000;
const LIMIT_BYTES: usize = 24 * 1024 * 1024;

#[derive(Default)]
struct Budget {
    entries: usize,
    bytes: usize,
}

impl Budget {
    fn count(&mut self, n: usize) -> Result<()> {
        self.entries = self.entries.saturating_add(n);
        ensure!(
            self.entries <= MAX_ENTRIES,
            "Les dossiers autorisés dépassent ensemble 6 000 entrées. Sélectionne des sous-dossiers plus précis."
        );
        Ok(())
    }

    fn content(&mut self, n: usize) -> Result<()> {
        self.bytes = self.bytes.saturating_add(n);
        ensure!(
            self.bytes < LIMIT_BYTES,
            "L'ensemble du projet et de ses extensions atteint 24 Mio de sources. Réduis le périmètre."
        );
        Ok(())
    }

    // scan renvoie uniquement les textes. Les répertoires vides et les
    // fichiers visibles comptent aussi dans le budget d'exploration.
    // Ce second parcours de métadonnées n'est utile qu'en mode étendu.
    fn account_tree(&mut self, p: &Project, root: &str, token: &CancellationToken) -> Result<()> {
        let mut pending = vec![root.to_owned()];
        while let Some(folder) = pending.pop() {
            let mut offset = 0;
            loop {
                ensure!(!token.is_cancelled(), "Analyse interrompue.");
                let page = p.list(&folder, offset)?;
                let entries = page["entries"]
                    .as_array()
                    .context("Index de dossier illisible.")?;
                self.count(entries.len())?;
                for item in entries {
                    if item["dir"] == true {
                        pending.push(
                            item["path"]
                                .as_str()
                                .context("Dossier sans chemin.")?
                                .to_owned(),
                        );
                    }
                }
                if page["more"] != true {
                    break;
                }
                ensure!(!entries.is_empty(), "Pagination du dossier interrompue.");
                offset += entries.len();
            }
        }
        Ok(())
    }
}

fn compatible(path: &str, root: &str) -> Result<()> {
    if root.is_empty() {
        ensure!(!path.starts_with('@'), "Chemin réservé aux extensions.");
    } else {
        ensure!(
            path.strip_prefix(root).is_some_and(|s| s.starts_with('/')),
            "Chemin étranger au dossier supplémentaire autorisé."
        );
    }
    // C'est la même règle que Stage::create et safe_join, préfixe compris.
    // Un refus explicite vaut mieux qu'un essai sur une copie incomplète.
    policy::relative(path).with_context(||format!("Chemin incompatible avec la copie d'essai (12 composants, 360 octets au maximum) : {path}"))
}

pub(crate) fn project_sources(p: &Project, token: &CancellationToken) -> Result<Sources> {
    collect(p, token, Scan::Revision)
}

pub(crate) fn searchable_sources(p: &Project, token: &CancellationToken) -> Result<Sources> {
    collect(p, token, Scan::Search)
}

fn collect(p: &Project, token: &CancellationToken, purpose: Scan) -> Result<Sources> {
    ensure!(!token.is_cancelled(), "Analyse interrompue.");
    let mut sources = scan(p, "", token, purpose)?;
    let extended = p.level == "extended" && !p.grants.is_empty();
    let mut budget = Budget::default();
    for (path, content) in &sources {
        compatible(path, "")?;
        budget.content(content.len())?;
    }
    if extended {
        budget.account_tree(p, "", token)?;
        for grant in &p.grants {
            ensure!(
                crate::storage::valid_id(&grant.id),
                "Identifiant d'extension incorrect."
            );
            let root = format!("@{}", grant.id);
            budget.account_tree(p, &root, token).with_context(|| {
                format!(
                    "Vérifie le dossier autorisé « {} » ou retire son accès.",
                    grant.name
                )
            })?;
            let extra = scan(p, &root, token, purpose)?;
            for (path, content) in extra {
                ensure!(!token.is_cancelled(), "Analyse interrompue.");
                compatible(&path, &root)?;
                budget.content(content.len())?;
                ensure!(
                    sources.insert(path, content).is_none(),
                    "Deux sources partagent le même chemin."
                );
                ensure!(
                    sources.len() <= MAX_ENTRIES,
                    "Le projet a dépassé 6 000 fichiers pendant la lecture."
                );
            }
        }
    }
    // Un retrait de droit durant le dernier lot doit aussi invalider une
    // recherche qui aurait écarté le dernier fichier devenu inaccessible.
    if extended || matches!(purpose, Scan::Search) {
        p.list("", 0)?;
    }
    ensure!(!token.is_cancelled(), "Analyse interrompue.");
    Ok(sources)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cumul_et_chemins_de_la_copie() -> Result<()> {
        let root = "@0123456789abcdef01234567";
        compatible(&format!("{root}/src/été.rs"), root)?;
        assert!(compatible(&format!("{root}/src/été.rs"), "").is_err());
        assert!(compatible(&format!("{root}a/test.rs"), root).is_err());
        assert!(compatible(&format!("{root}/../test.rs"), root).is_err());
        assert!(compatible(&format!("{root}/{}f.rs", "a/".repeat(11)), root).is_err());
        let mut budget = Budget::default();
        budget.count(5980)?;
        budget.count(20)?;
        assert!(budget.count(1).is_err());
        budget.content(16 * 1024 * 1024)?;
        budget.content(8 * 1024 * 1024 - 1)?;
        assert!(budget.content(1).is_err());
        Ok(())
    }

    #[test]
    fn projets_etendus_sans_confusion_de_racine() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let data = tmp.path().join("Profil");
        let primary = tmp.path().join("Projet");
        let docs = tmp.path().join("Compléments");
        let lib = tmp.path().join("Librairie");
        fs::create_dir(&data)?;
        for (root, texte) in [
            (&primary, "principal"),
            (&docs, "notes"),
            (&lib, "fonction"),
        ] {
            fs::create_dir_all(root.join("src"))?;
            fs::write(root.join("src/été.rs"), texte)?;
        }
        fs::write(docs.join(".env"), "privé")?;
        let mut p = Project::open(&data, &primary)?;
        let token = CancellationToken::new();
        let initial = project_sources(&p, &token)?;
        assert_eq!(initial.len(), 1);
        p.grant(&data, &docs)?;
        p.grant(&data, &lib)?;
        let first = p.grants[0].id.clone();
        let note = format!("@{first}/src/été.rs");
        let source = format!("@{}/src/été.rs", p.grants[1].id);
        let all = project_sources(&p, &token)?;
        assert_eq!(all.len(), 3);
        assert_eq!(all["src/été.rs"], "principal");
        assert_eq!(all[&note], "notes");
        assert_eq!(all[&source], "fonction");
        let copy = Stage::create(&data, &all)?;
        let target = policy::safe_join(&copy.dir, &note)?;
        assert_eq!(fs::read_to_string(&target)?, "notes");
        fs::write(&target, "uniquement dans la copie")?;
        assert_eq!(fs::read_to_string(docs.join("src/été.rs"))?, "notes");
        let stale = p.clone();
        p.revoke(&data, &first)?;
        assert!(project_sources(&stale, &token).is_err());
        assert!(!project_sources(&p, &token)?.contains_key(&note));
        p.set_level(&data, "project")?;
        assert_eq!(project_sources(&p, &token)?, initial);
        p.set_level(&data, "extended")?;
        fs::rename(&lib, tmp.path().join("Ancien"))?;
        fs::create_dir(&lib)?;
        assert!(project_sources(&p, &token).is_err());
        token.cancel();
        assert!(project_sources(&p, &token).is_err());
        Ok(())
    }
}
