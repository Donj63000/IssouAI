//! Pour une application de saisie simple, Qwen conçoit le schéma et les
//! interactions. J'assemble ensuite les liaisons répétitives en Python lisible.
//! Un plan invalide ne doit jamais pouvoir devenir du SQL ou du code arbitraire.
use super::*;
use regex::Regex;

const DATA: &str = include_str!("forms/data.py");
const VIEW: &str = include_str!("forms/view.py");
const CHECKS: &str = include_str!("forms/checks.py");

fn identifier(s: &str) -> bool {
    s.len() <= 45
        && s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        && !s.starts_with("sqlite_")
        && policy::leaf(s)
}

pub(super) fn applicable(input: &str) -> bool {
    let task = input.to_lowercase();
    if !task.contains("sqlite")
        || !task.contains("csv")
        || !["interface graphique", "tkinter", "fenêtre", "formulaire"]
            .iter()
            .any(|s| task.contains(s))
        || !["filtr", "recherch"].iter().any(|s| task.contains(s))
        || [
            "django",
            "flask",
            "pyqt",
            "pyside",
            "site web",
            "sans tkinter",
            "sans tk",
        ]
        .iter()
        .any(|s| task.contains(s))
    {
        return false;
    }
    true
}

fn module(input: &str, paths: &[String]) -> Option<String> {
    if !applicable(input)
        || paths.len() != 3
        || !paths.iter().any(|p| p == "main.py")
        || !paths
            .iter()
            .any(|p| p.starts_with("test_") && p.ends_with(".py") && !p.contains('/'))
    {
        return None;
    }
    let name = paths
        .iter()
        .find(|p| p.as_str() != "main.py" && !p.starts_with("test_"))?
        .strip_suffix(".py")?;
    if !identifier(name)
        || matches!(
            name,
            "sqlite3"
                | "csv"
                | "tkinter"
                | "os"
                | "io"
                | "pathlib"
                | "json"
                | "typing"
                | "tempfile"
                | "unittest"
                | "sys"
                | "contextlib"
                | "re"
                | "datetime"
        )
    {
        return None;
    }
    Some(name.into())
}

// Quand le demandeur fournit déjà les noms de ses tables ou de ses boutons,
// je borne les choix du modèle à ce vocabulaire avant la génération.
fn constrained(schema: &mut Value, input: &str) -> Result<()> {
    let columns = Regex::new(
        r"\b([a-z][a-z_0-9]*)\s*\(\s*([a-z][a-z_0-9]*(?:\s*,\s*[a-z][a-z_0-9]*){1,9})\s*\)",
    )?;
    let tables = columns
        .captures_iter(input)
        .map(|cap| {
            (
                cap[1].to_owned(),
                cap[2]
                    .split(',')
                    .map(|s| s.trim().to_owned())
                    .collect::<Vec<_>>(),
            )
        })
        .collect::<Vec<_>>();
    let choices = |names: &[String]| json!({"type":"string","enum":names});
    let props = &mut schema["properties"];
    if let Some((name, keys)) = tables.first()
        && input.to_lowercase().contains("table")
        && tables.len() <= 2
    {
        props["table"] = choices(std::slice::from_ref(name));
        for key in ["primary", "filter_by"] {
            props[key] = choices(keys);
        }
        props["fields"]["items"]["properties"]["key"] = choices(keys);
        props["fields"]["minItems"] = json!(keys.len());
        props["fields"]["maxItems"] = json!(keys.len());
        if props.get("ledger").is_some() {
            let ledger = &mut props["ledger"]["properties"];
            ledger["field"] = choices(keys);
            if let Some((table, cols)) = tables.get(1)
                && cols.len() == 3
            {
                ledger["table"] = choices(std::slice::from_ref(table));
                // Le contrat du journal est ordonné (référence, opération,
                // quantité). Si la référence est l'unique colonne commune
                // et arrive en tête des deux tables, la relation est connue.
                // Je ne laisse alors pas le modèle la choisir comme filtre.
                if keys[0] == cols[0] && keys.iter().filter(|k| cols.contains(k)).count() == 1 {
                    for (key, col) in ["ref", "operation", "amount"].into_iter().zip(cols) {
                        ledger[key] = choices(std::slice::from_ref(col));
                    }
                    ledger["field"] = choices(&keys[1..]);
                    props["primary"] = choices(&keys[..1]);
                    props["filter_by"] = choices(&keys[1..]);
                } else {
                    for key in ["ref", "operation", "amount"] {
                        ledger[key] = choices(cols);
                    }
                }
            }
        }
    }
    let quoted = Regex::new(r#"['"]([a-z][a-z_0-9]{0,43})['"]"#)?;
    for line in input.split(['.', '\n', ';']) {
        let lower = line.to_lowercase();
        if !lower.contains("name=") {
            continue;
        }
        let names = quoted
            .captures_iter(line)
            .map(|cap| cap[1].to_owned())
            .collect::<Vec<_>>();
        if !(2..=18).contains(&names.len()) {
            continue;
        }
        if (lower.contains("bouton") || lower.contains("button")) && names.len() >= 4 {
            for key in ["create", "update", "find", "export"] {
                props[key] = choices(&names);
            }
            if props.get("ledger").is_some() && names.len() >= 6 {
                props["ledger"]["properties"]["actions"]["items"]["properties"]["key"] =
                    choices(&names);
            }
        } else if lower.contains("treeview") || lower.contains("tableau") {
            props["grid"] = choices(&names);
            if props.get("ledger").is_some() {
                props["ledger"]["properties"]["grid"] = choices(&names);
            }
        } else if lower.contains("champ") || lower.contains("entry") {
            for key in ["filter", "search"] {
                props[key] = choices(&names);
            }
            if props.get("ledger").is_some() {
                props["ledger"]["properties"]["input"] = choices(&names);
            }
        }
    }
    Ok(())
}

fn shape(journal: bool) -> Value {
    let id = json!({"type":"string","minLength":1,"maxLength":45});
    let label = json!({"type":"string","minLength":1,"maxLength":80});
    let item =
        fields(json!({"key":id,"kind":{"type":"string","enum":["text","integer"]},"label":label}));
    let mut keys = json!({
        "title":label,"database":label,"csv":label,"table":id,"primary":id,"filter_by":id,
        "fields":{"type":"array","minItems":2,"maxItems":10,"items":item},
        "grid":id,"search":id,"filter":id,"create":id,"update":id,"find":id,"export":id
    });
    if journal {
        let action = fields(
            json!({"key":id,"label":label,"sign":{"type":"string","enum":["+","-"]},"value":label}),
        );
        keys["ledger"] = fields(
            json!({"table":id,"field":id,"ref":id,"operation":id,"amount":id,"grid":id,"input":id,
                "actions":{"type":"array","minItems":2,"maxItems":6,"items":action}
            }),
        );
    }
    fields(keys)
}

fn unique<'a>(seen: &mut BTreeSet<String>, v: &'a Value, k: &str) -> Result<&'a str> {
    let name = text(v, k)?;
    ensure!(
        identifier(name) && seen.insert(name.to_ascii_lowercase()),
        "Identifiant invalide ou dupliqué pour {k} · {name}"
    );
    Ok(name)
}

fn validate(spec: &Value, input: &str) -> Result<()> {
    let mut tables = BTreeSet::new();
    unique(&mut tables, spec, "table")?;
    for (key, suffix) in [("database", ".db"), ("csv", ".csv")] {
        let file = text(spec, key)?;
        ensure!(
            file.strip_suffix(suffix).is_some_and(identifier),
            "Donne un nom de fichier simple en {suffix} pour {key}"
        );
        let name = Regex::new(&format!(
            r"(?i)\b[a-z][a-z_0-9]*{}\b",
            regex::escape(suffix)
        ))?;
        if let Some(found) = name.find(input) {
            ensure!(
                file == found.as_str(),
                "Le fichier imposé est {}",
                found.as_str()
            );
        }
    }
    let mut widgets = BTreeSet::new();
    let mut kinds = BTreeMap::new();
    for field in spec["fields"].as_array().context("Champs absents")? {
        let key = unique(&mut widgets, field, "key")?;
        kinds.insert(key, text(field, "kind")?);
    }
    for key in ["primary", "filter_by"] {
        ensure!(
            kinds.get(text(spec, key)?) == Some(&"text"),
            "{key} doit désigner un champ texte existant"
        );
    }
    ensure!(
        spec["primary"] != spec["filter_by"],
        "La clé et le filtre doivent être distincts."
    );
    for key in [
        "grid", "search", "filter", "create", "update", "find", "export",
    ] {
        unique(&mut widgets, spec, key)?;
    }
    if let Some(ledger) = spec.get("ledger") {
        unique(&mut tables, ledger, "table")?;
        ensure!(
            kinds.get(text(ledger, "field")?) == Some(&"integer"),
            "ledger.field doit être un champ entier de la table principale."
        );
        let mut columns = BTreeSet::new();
        for key in ["ref", "operation", "amount"] {
            unique(&mut columns, ledger, key)?;
        }
        for key in ["grid", "input"] {
            unique(&mut widgets, ledger, key)?;
        }
        let mut signs = BTreeSet::new();
        let mut values = BTreeSet::new();
        for action in ledger["actions"].as_array().context("Actions absentes")? {
            unique(&mut widgets, action, "key")?;
            signs.insert(text(action, "sign")?);
            ensure!(
                values.insert(text(action, "value")?.to_lowercase()),
                "Chaque opération doit avoir un libellé distinct dans le journal."
            );
        }
        ensure!(
            signs.len() == 2,
            "Il faut un sens positif et un sens négatif."
        );
    }
    // Toute interface dont la consigne précise des noms de contrôles doit
    // les exposer tels quels. Je n'invente pas de noms manquants.
    let names = Regex::new(r#"\bname\s*=\s*['"]([a-z][a-zA-Z_0-9]*)['"]"#)?;
    for capture in names.captures_iter(input) {
        ensure!(
            widgets.contains(&capture[1].to_lowercase()),
            "Le contrôle {} manque au plan.",
            &capture[1]
        );
    }
    Ok(())
}

fn render(module: &str, paths: &[String], spec: &Value) -> Result<Sources> {
    // Le schéma n'autorise que chaînes, tableaux et objets. Les guillemets et
    // les retours à la ligne des libellés restent dans les littéraux Python.
    let data = format!(
        "# Configuration de l'application\nSPEC = {}\n\n{DATA}",
        serde_json::to_string_pretty(spec)?
    );
    let header = format!("from {module} import SPEC, Repository\n\n");
    Ok(paths
        .iter()
        .map(|name| {
            let code = if name == "main.py" {
                format!("{header}{VIEW}")
            } else if name.starts_with("test_") {
                format!("{header}{CHECKS}")
            } else {
                data.clone()
            };
            (name.clone(), code)
        })
        .collect())
}

pub(super) async fn prepare<B: Brain>(
    a: &mut Agent<'_, B>,
    paths: &[String],
) -> Result<Option<Sources>> {
    let Some(module) = module(&a.turn.input, paths) else {
        return Ok(None);
    };
    let task = a.turn.input.to_lowercase();
    let journal = ["historique", "journal", "mouvements"]
        .iter()
        .any(|word| task.contains(word))
        && [
            "entrée", "entree", "sortie", "crédit", "débit", "augment", "dimin", "ajout",
        ]
        .iter()
        .any(|word| task.contains(word));
    let mut schema = shape(journal);
    constrained(&mut schema, &a.turn.input)?;
    let system = "Tu conçois un formulaire Tk + SQLite. Définis la configuration précise en français, sans code. Respecte les contrats explicites du demandeur. Tous les identifiants sont courts en minuscules ASCII sans espace ni accent. database et csv sont des noms de fichiers .db et .csv. Dans fields place uniquement les colonnes persistantes de la table principale, dans leur ordre, jamais les commandes ni les filtres. key est le nom de colonne ET du champ Tk, label est le libellé lisible. primary et filter_by sont deux key texte distinctes. grid est le nom Tk du tableau principal. search et filter sont les deux champs de recherche et filtre, create, update, find, export les noms Tk des quatre boutons. Pour ledger si demandé, table est la seconde table, ref, operation, amount ses colonnes dans cet ordre. field est la colonne entière de la première table à faire varier. grid nomme le tableau secondaire, input le champ de quantité. actions contient les boutons de variation. key est leur nom Tk, label le texte du bouton, value le type de mouvement enregistré, sign le sens de variation. N'inclus ni exemple de données ni champ superflu.";
    // Le modèle ne choisit plus de chemins de code durant cette étape.
    let request = Regex::new(r"\b[a-zA-Z_0-9]+\.py\b")?
        .replace_all(&a.task_for(3000), "module Python")
        .into_owned();
    let mut prompt = format!(
        "{request}\nDessine les champs et l'interface. La propriété create est l'identifiant du bouton de création. Pour filter_by privilégie la colonne de classement (catégorie, classe ou genre) sauf indication contraire. La recherche libre porte déjà sur les noms et identifiants."
    );
    for pass in 1..=2 {
        a.activity(
            "Développeur",
            "model",
            pass,
            "Conception du formulaire, des actions et des règles SQLite",
        )?;
        // Les consignes de présentation des réponses ne doivent pas modifier
        // les noms imposés ni les relations entre les contrôles du formulaire.
        let spec = a.review_json(system, &prompt, schema.clone(), 1350).await?;
        #[cfg(test)]
        if cfg!(debug_assertions) || std::env::var_os("ISSOU_TEST_FORM").is_some() {
            println!("Configuration du formulaire d'essai : {spec}");
        }
        match validate(&spec, &a.turn.input) {
            Ok(()) => {
                a.activity(
                    "Relecteur",
                    "work",
                    pass,
                    "Contrat validé · assemblage des sources et tests du formulaire",
                )?;
                let src = render(&module, paths, &spec)?;
                a.turn.checkpoint.workspace["form"] = spec;
                return Ok(Some(src));
            }
            Err(error) => {
                a.activity(
                    "Débogueur",
                    "correction",
                    pass,
                    format!("Plan de formulaire à revoir · {error}"),
                )?;
                prompt = format!(
                    "{}\nProposition à corriger : {spec}\nDiagnostic : {error}",
                    request
                );
            }
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    #[ignore = "Dépôt SQLite et tests réels dans le terminal Windows d’Issou"]
    async fn formulaire_en_conteneur() -> Result<()> {
        let tmp = tempfile::tempdir_in(std::env::current_dir()?.join("target"))?;
        let paths = vec![
            "livres.py".into(),
            "main.py".into(),
            "test_livres.py".into(),
        ];
        let mut v = example();
        v["ledger"] = json!({"field":"pages","table":"journal","ref":"livre","operation":"sens","amount":"valeur","grid":"liste","input":"nombre","actions":[{"key":"plus","label":"Plus","sign":"+","value":"ajout"},{"key":"moins","label":"Moins","sign":"-","value":"retrait"}]});
        validate(&v, "")?;
        let src = render("livres", &paths, &v)?;
        let stage = Stage::create(tmp.path(), &src)?;
        let token = CancellationToken::new();
        let out=command(&stage.dir,tmp.path(),"python -I -S -B -X utf8 -c \"import sys; sys.path.insert(0,'.'); import unittest; unittest.main(module='test_livres',verbosity=2)\"",false,&token,None,Arc::new(|_|{})).await?;
        ensure!(
            out.code == 0 && out.text.contains("Ran 6 tests") && out.text.contains("OK"),
            "{}",
            shorten(&out.text, 4800)
        );
        Ok(())
    }
    #[test]
    fn noms_imposes_restent_des_choix_valides() -> Result<()> {
        let mut schema = shape(true);
        constrained(
            &mut schema,
            "Tables comptes(code,libelle,classe,solde) et journal(code,action,montant). Boutons name='ouvrir','editer','filtrer','extraire','plus','moins'. Deux Treeview name='liste' et 'traces'.",
        )?;
        let p = &schema["properties"];
        assert_eq!(p["create"]["enum"][0], "ouvrir");
        assert_eq!(p["fields"]["minItems"], 4);
        assert_eq!(p["primary"]["enum"], json!(["code"]));
        assert_eq!(
            p["filter_by"]["enum"],
            json!(["libelle", "classe", "solde"])
        );
        assert_eq!(
            p["ledger"]["properties"]["amount"]["enum"],
            json!(["montant"])
        );
        assert_eq!(p["ledger"]["properties"]["ref"]["enum"], json!(["code"]));
        assert_eq!(p["ledger"]["properties"]["grid"]["enum"][1], "traces");
        let mut ambigue = shape(true);
        constrained(
            &mut ambigue,
            "Tables comptes(code,classe,solde) et journal(code,classe,montant).",
        )?;
        assert_eq!(
            ambigue["properties"]["primary"]["enum"],
            json!(["code", "classe", "solde"])
        );
        let mut libre = shape(false);
        constrained(&mut libre, "Je souhaite une application pour mes notes.")?;
        assert_eq!(libre, shape(false));
        Ok(())
    }
    fn example() -> Value {
        json!({"title":"Bibliothèque","database":"livres.db","csv":"catalogue.csv","table":"ouvrages","primary":"isbn","filter_by":"genre","fields":[{"key":"isbn","kind":"text","label":"ISBN"},{"key":"genre","kind":"text","label":"Genre"},{"key":"pages","kind":"integer","label":"Pages"}],"grid":"tableau","search":"mot","filter":"genre_choisi","create":"inscrire","update":"corriger","find":"voir","export":"extraire"})
    }
    #[test]
    fn champs_actions_et_confinement_du_formulaire() -> Result<()> {
        let mut v = example();
        let paths = vec![
            "livres.py".into(),
            "main.py".into(),
            "test_livres.py".into(),
        ];
        assert!(module("Formulaire SQLite avec recherche et export CSV", &paths).is_some());
        assert!(
            module(
                "Crée un site web avec un formulaire SQLite recherche CSV",
                &paths
            )
            .is_none()
        );
        assert!(module("Formulaire SQLite recherche CSV", &["main.py".into()]).is_none());
        validate(&v, "name='tableau'")?;
        assert!(validate(&v, "name='inconnu'").is_err());
        assert!(validate(&v, "Utiliser archive.csv").is_err());
        for (key, value) in [
            ("database", "../parent.db"),
            ("table", "x;drop"),
            ("filter_by", "pages"),
            ("csv", "con.csv"),
            ("find", "inscrire"),
        ] {
            let mut bad = v.clone();
            bad[key] = json!(value);
            assert!(validate(&bad, "").is_err(), "{key}");
        }
        v["title"] = json!("Titre\"\nprint(0)");
        let src = render("livres", &paths, &v)?;
        assert!(!src["livres.py"].contains("\nprint(0)"));
        assert!(src["main.py"].starts_with("from livres import SPEC"));
        v["ledger"] = json!({"field":"pages","table":"journal","ref":"livre","operation":"sens","amount":"valeur","grid":"liste","input":"nombre","actions":[{"key":"plus","label":"Plus","sign":"+","value":"ajout"},{"key":"moins","label":"Moins","sign":"-","value":"retrait"}]});
        validate(&v, "")?;
        v["ledger"]["actions"][1]["sign"] = json!("+");
        assert!(validate(&v, "").is_err());
        Ok(())
    }
}
