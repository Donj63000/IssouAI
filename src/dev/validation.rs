//! Je ne valide qu'une suite exécutée par le lanceur, jamais un message du programme.
use super::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(super) struct Case {
    id: String,
    state: String,
    digest: String,
    #[serde(default)]
    float_digest: String,
    checked: bool,
    called: bool,
    error: String,
    file: String,
    line: usize,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(super) struct Report {
    discovered: usize,
    pub run: usize,
    pub skipped: usize,
    errors: usize,
    failed: usize,
    unexpected: usize,
    expected: usize,
    cases: Vec<Case>,
}

impl Report {
    pub(super) fn observation(&self) -> String {
        let called = self.cases.iter().filter(|case| case.called).count();
        let checked = self
            .cases
            .iter()
            .filter(|case| case.called && case.checked)
            .count();
        format!(
            "{} exécuté(s) · {} ignoré(s) · {called} avec appel du projet · {checked} avec assertion liée à cet appel",
            self.run, self.skipped
        )
    }

    pub fn replacement(&self, before: &Check) -> Option<String> {
        let cases = &before.report.as_ref()?.cases;
        let old = cases.iter().find(|c| {
            !c.digest.is_empty()
                && c.state != "réussi"
                && self
                    .cases
                    .iter()
                    .any(|a| a.id == c.id && a.digest != c.digest && a.state == "réussi")
        })?;
        let reason = if before.summary.contains("__new__") {
            "initialisation réelle du constructeur"
        } else {
            "appel de la fonction et vérification de son résultat"
        };
        Some(format!("Test réparé · {} · {reason}", old.id))
    }
    pub fn passing(&self) -> BTreeSet<&str> {
        self.cases
            .iter()
            .filter(|c| c.state == "réussi" && c.checked && c.called)
            .map(|c| c.id.as_str())
            .collect()
    }
    fn changed_control(&self, old: &Self) -> Option<String> {
        for before in &old.cases {
            if before.digest.is_empty() {
                continue;
            }
            let Some(after) = self.cases.iter().find(|c| c.id == before.id) else {
                return Some(format!(
                    "Test supprimé · {}. Restaure ce contrôle.",
                    before.id
                ));
            };
            if before.digest != after.digest {
                if before.state == "échec"
                    && before.float_digest.len() == 64
                    && before.float_digest == after.digest
                    && after.state == "réussi"
                    && after.checked
                    && after.called
                {
                    continue;
                }
                // Les tests déjà valides et les assertions qui ont mis au jour une faute
                // du programme restent inchangés. Un test mal construit peut être réparé.
                if before.checked
                    && before.called
                    && matches!(before.state.as_str(), "réussi" | "échec")
                {
                    return Some(format!(
                        "Le contrôle {} a été modifié. Restaure son assertion et corrige le programme.",
                        before.id
                    ));
                }
            }
        }
        None
    }

    pub(super) fn issue(
        &self,
        code: u32,
        previous: Option<&Self>,
        files: &Files,
    ) -> Option<String> {
        if let Some(bad) = self.cases.iter().rev().find(|c| !c.error.is_empty()) {
            let fichier = if bad.file.is_empty() {
                String::new()
            } else {
                format!("{} ligne {} · ", bad.file, bad.line)
            };
            let contournement = !bad.called
                && files.get(&bad.file).is_some_and(|s| s.contains("__new__"))
                && bad.error.contains("AttributeError");
            let origine = if contournement {
                "Test incorrect · __new__ contourne __init__. Appelle le constructeur avec une dépendance contrôlée"
            } else if bad.file.starts_with("test") {
                "Contrôle en échec"
            } else {
                "Erreur du programme ou de son import"
            };
            return Some(format!(
                "{origine} · {} · {fichier}{}",
                bad.id,
                shorten(&bad.error, 450)
            ));
        }
        if self.discovered == 0 {
            return Some(
                "Aucun test découvert. Crée test_main.py avec au moins deux cas unittest.".into(),
            );
        }
        if self.skipped != 0 || self.expected != 0 || self.unexpected != 0 {
            return Some(format!(
                "Contrôles incomplets · {} ignoré(s), {} échec(s) attendu(s), {} réussite(s) inattendue(s).",
                self.skipped, self.expected, self.unexpected
            ));
        }
        if code != 0
            || self.discovered != self.run
            || self.cases.len() != self.run
            || self.errors != 0
            || self.failed != 0
            || self.run > 128
        {
            return Some("Exécution des tests interrompue ou bilan incohérent.".into());
        }
        if let Some(reason) = previous.and_then(|old| self.changed_control(old)) {
            return Some(reason);
        }
        if self.run < 2 {
            return Some("Un seul test exécuté. Ajoute au moins un cas limite.".into());
        }
        if let Some(case) = self
            .cases
            .iter()
            .find(|c| c.state != "réussi" || !c.checked || !c.called || c.digest.len() != 64)
        {
            let reason = if !case.called {
                "Aucun appel du projet observé"
            } else if !case.checked {
                "Appel observé, résultat ignoré ou comparaison triviale"
            } else {
                "Exécution ou empreinte incomplète"
            };
            return Some(format!(
                "Test non probant · {}. {reason}. Vérifie le résultat réel d’une fonction du projet avec une assertion.",
                case.id
            ));
        }
        if self.passing().len() != self.run {
            return Some("Plusieurs tests ont le même identifiant.".into());
        }
        None
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub(super) struct Check {
    pub ok: bool,
    pub tested: bool,
    pub started: bool,
    pub behavior: bool,
    pub stage: String,
    pub code: Option<u32>,
    pub secs: f32,
    pub summary: String,
    pub text: String,
    pub report: Option<Report>,
    pub blocked: bool,
}
impl Check {
    // Je ne change ni l'opération ni la valeur attendue. Le lanceur contrôlera
    // aussi l'empreinte de toute la méthode corrigée au prochain passage.
    pub(super) fn precision_fix(&self, files: &Files) -> Option<Files> {
        let case = self.report.as_ref()?.cases.iter().find(|c| {
            c.state == "échec"
                && c.checked
                && c.called
                && c.float_digest.len() == 64
                && c.file.starts_with("test")
                && c.file.ends_with(".py")
        })?;
        let source = files.get(&case.file)?;
        let mut lines = source.split('\n').map(str::to_owned).collect::<Vec<_>>();
        let line = lines.get_mut(case.line.checked_sub(1)?)?;
        let prefix = line.trim_end().strip_suffix(')')?;
        if !prefix.trim_start().starts_with("self.assertEqual(") {
            return None;
        }
        *line = format!(
            "{}, places=12)",
            prefix.replacen("self.assertEqual(", "self.assertAlmostEqual(", 1)
        );
        let mut result = files.clone();
        result.insert(case.file.clone(), lines.join("\n"));
        Some(result)
    }

    pub fn passing(&self) -> BTreeSet<&str> {
        self.report
            .as_ref()
            .map(Report::passing)
            .unwrap_or_default()
    }

    pub fn regresses(&self, previous: &Self) -> bool {
        (previous.tested && !self.tested)
            || !previous.passing().is_subset(&self.passing())
            || previous
                .report
                .as_ref()
                .is_some_and(|last| match &self.report {
                    Some(current) => current.changed_control(last).is_some(),
                    None => last.cases.iter().any(|c| !c.digest.is_empty()),
                })
    }
    pub fn public(&self) -> Value {
        json!({"ok":self.ok,"tested":self.tested,"started":self.started,
               "stage":self.stage,"code":self.code,"secs":self.secs,"summary":self.summary,
               "text":format!("{}\n\n{}", self.summary, self.text)})
    }
}

// Je préserve les deux extrémités, y compris si un programme bavard précède le traceback.
pub(super) fn clip(log: &str, limit: usize) -> String {
    if log.chars().count() <= limit {
        return log.to_owned();
    }
    let head: String = log.chars().take(limit / 3).collect();
    let tail: String = log
        .chars()
        .rev()
        .take(limit * 2 / 3)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("{head}\n[… sortie tronquée …]\n{tail}")
}

fn final_error(log: &str) -> String {
    let line = log
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| {
            line.split_once(':').is_some_and(|(kind, _)| {
                (kind.ends_with("Error") || kind.ends_with("Exception") || kind == "SystemExit")
                    && !kind.contains(' ')
            })
        })
        .or_else(|| {
            log.lines()
                .rev()
                .map(str::trim)
                .find(|s| !s.is_empty() && !s.starts_with("===="))
        });
    let default = line.unwrap_or("Le programme n’a renvoyé aucun diagnostic.");
    let fichier = log
        .lines()
        .rev()
        .filter_map(|s| s.trim().strip_prefix("File \""))
        .find_map(|s| {
            let (file, line) = s.split_once("\", line ")?;
            if file.starts_with('<') {
                return None;
            }
            Some(format!(
                "{} ligne {} · ",
                file.rsplit(['\\', '/']).next()?,
                line.split(',').next()?
            ))
        })
        .unwrap_or_default();
    format!("{fichier}{}", shorten(default, 400))
}

pub(super) async fn validate(
    root: &Path,
    files: &Files,
    wheels: &[Artifact],
    scene: bool,
    previous: Option<&Check>,
    cancel: &CancellationToken,
    mut transition: impl FnMut(&str) -> Result<()>,
) -> Result<Check> {
    validate_program(files)?;
    ensure!(
        !entry_is_test(files),
        "main.py doit lancer le programme, test_main.py exécute les contrôles."
    );
    let mut result = Check::default();
    for (mode, action) in [
        (Entry::Compile, "Compilation de toutes les sources Python"),
        (
            Entry::Tests,
            "Exécution des tests et contrôle des assertions",
        ),
        (
            Entry::Probe,
            "Essai de main.py dans une nouvelle copie isolée",
        ),
    ] {
        ensure!(!cancel.is_cancelled(), "Mission interrompue.");
        transition(action)?;
        let mut input = RunInput::default();
        if matches!(mode, Entry::Probe) {
            if scene || files.values().any(|s| s.contains("--verification")) {
                input.args.push("--verification".into())
            } else if files.values().any(|s| s.contains("input(")) {
                input.stdin = "3\n8\n12\n0\n".to_owned();
            }
        }
        result.stage = action.to_owned();
        let reply = execute(root, files, wheels, mode, input, cancel).await;
        ensure!(!cancel.is_cancelled(), "Mission interrompue.");
        let out = match reply {
            Ok(out) => out,
            Err(error) => {
                result.code = None;
                result.blocked = !error.to_string().contains("Durée maximale");
                let origin = if result.blocked {
                    "Environnement Python"
                } else {
                    "Délai dépassé"
                };
                result.summary = format!("{origin} · {action} · {error:#}");
                return Ok(result);
            }
        };
        result.secs += out.elapsed.as_secs_f32();
        result.code = Some(out.code);
        if !out.text.trim().is_empty() {
            result
                .text
                .push_str(&format!("{action}\n{}\n", clip(&out.text, 10_000)));
        }
        if out.code != 0
            && out.text.lines().any(|line| {
                line.starts_with("PermissionError:") && line.contains(r"\Python\3.14.11\Lib\")
            })
        {
            result.blocked = true;
            result.summary="Accès à l’interpréteur Python privé refusé par Windows. Les sources sont conservées pour un nouvel essai.".into();
            return Ok(result);
        }
        if matches!(mode, Entry::Tests) {
            let Some(report) = out.report else {
                result.summary = format!("Bilan du lanceur absent · {}", final_error(&out.text));
                return Ok(result);
            };
            let issue = report.issue(out.code, previous.and_then(|c| c.report.as_ref()), files);
            result.report = Some(report);
            if let Some(issue) = issue {
                result.summary = issue;
                return Ok(result);
            }
            result.tested = true;
        } else if out.code != 0 {
            result.summary = format!("{action} · {}", final_error(&out.text));
            return Ok(result);
        } else if matches!(mode, Entry::Probe) {
            result.started = true;
            if scene {
                result.behavior = out
                    .text
                    .lines()
                    .any(|s| s.starts_with("Animation vérifiée"));
                if !result.behavior {
                    result.summary =
                        "Le contrôle du rendu sur plusieurs images n’a pas abouti.".into();
                    return Ok(result);
                }
            }
        }
    }
    result.ok = true;
    result.summary = format!(
        "{} tests exécutés et réussis · démarrage vérifié{}.",
        result.passing().len(),
        if result.behavior {
            " · géométrie, mouvement et affichage contrôlés"
        } else {
            ""
        }
    );
    Ok(result)
}

#[cfg(test)]
pub(super) async fn check_project(
    root: &Path,
    files: &Files,
    wheels: &[Artifact],
    scene: bool,
    previous: Option<&Check>,
    cancel: &CancellationToken,
) -> Result<Check> {
    validate(root, files, wheels, scene, previous, cancel, |_| Ok(())).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deux_appels_reussis_sans_controle_ne_valident_pas_le_programme() -> Result<()> {
        let cases = ["a", "b"].map(|id| {
            json!({"id":id,"state":"réussi","digest":"a".repeat(64),
            "called":true,"checked":false,"error":"","file":"","line":0})
        });
        let mut report: Report = serde_json::from_value(json!({
            "discovered":2,"run":2,"skipped":0,"errors":0,"failed":0,"unexpected":0,"expected":0,
            "cases":cases
        }))?;
        assert!(report.passing().is_empty());
        assert!(report.observation().contains("0 avec assertion"));
        assert!(
            report
                .issue(0, None, &Files::new())
                .unwrap()
                .contains("résultat ignoré")
        );
        for case in &mut report.cases {
            case.checked = true;
        }
        assert_eq!(report.passing().len(), 2);
        assert!(report.issue(0, None, &Files::new()).is_none());
        Ok(())
    }
    #[test]
    fn une_autre_erreur_ne_dissimule_pas_une_assertion_modifiee() {
        let valide = Case {
            id: "test_calcul".into(),
            state: "réussi".into(),
            digest: "a".repeat(64),
            float_digest: String::new(),
            checked: true,
            called: true,
            error: String::new(),
            file: "test_main.py".into(),
            line: 4,
        };
        let panne = Case {
            id: "test_limite".into(),
            state: "échec".into(),
            error: "AssertionError: Limite invalide".into(),
            ..valide.clone()
        };
        let mut rapport = Report {
            discovered: 2,
            run: 2,
            skipped: 0,
            errors: 0,
            failed: 1,
            unexpected: 0,
            expected: 0,
            cases: vec![valide, panne],
        };
        let avant = Check {
            report: Some(rapport.clone()),
            ..Default::default()
        };
        rapport.cases[0].digest = "b".repeat(64);
        let apres = Check {
            summary: rapport.issue(1, None, &Files::new()).unwrap(),
            report: Some(rapport),
            ..Default::default()
        };
        assert!(apres.summary.contains("test_limite") && apres.regresses(&avant));
    }
}
