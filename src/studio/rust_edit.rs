//! Pour une réparation locale je laisse le modèle choisir la fonction et
//! corriger son corps. Je retrouve moi-même les bornes dans le code relu.
use super::*;
use std::ops::Range;

#[derive(Default)]
struct Layout {
    bodies: BTreeMap<String, Range<usize>>,
    signatures: BTreeMap<String, String>,
    declarations: BTreeMap<String, usize>,
}

fn header(source: &str, function: &syn::ItemFn) -> Option<String> {
    let start = function.sig.fn_token.span.byte_range().start;
    let end = function.block.brace_token.span.open().byte_range().start;
    Some(
        source
            .get(start..end)?
            .parse::<proc_macro2::TokenStream>()
            .ok()?
            .to_string(),
    )
}

fn layout(source: &str) -> Option<Layout> {
    // Ce chemin court reste réservé aux petits modules. Je borne aussi
    // l'imbrication avant d'appeler le parseur récursif sur du code externe.
    if source.len() > 16_384 || source.matches(['(', '[', '{']).count() > 240 {
        return None;
    }
    let file = syn::parse_file(source).ok()?;
    let mut result = Layout::default();
    for item in file.items {
        let label = match item {
            syn::Item::Fn(f) => {
                if f.attrs.iter().any(|a| a.path().is_ident("cfg")) {
                    continue;
                }
                let name = f.sig.ident.to_string();
                if !f.attrs.iter().any(|a| a.path().is_ident("test")) {
                    let span = f.block.brace_token.span;
                    let range = span.open().byte_range().start..span.close().byte_range().end;
                    let block = source.get(range.clone())?;
                    if !block.starts_with('{') || !block.ends_with('}') {
                        return None;
                    }
                    result.signatures.insert(name.clone(), header(source, &f)?);
                    result.bodies.insert(name.clone(), range);
                }
                format!("fn {name}")
            }
            syn::Item::Mod(m) => {
                // Deux modules de même nom peuvent cibler des plateformes différentes.
                let mut condition = String::new();
                for attr in m.attrs.iter().filter(|a| a.path().is_ident("cfg")) {
                    if let syn::Meta::List(list) = &attr.meta {
                        condition.push_str(&list.tokens.to_string());
                    }
                }
                format!("mod {} {condition}", m.ident)
            }
            _ => continue,
        };
        *result.declarations.entry(label).or_default() += 1;
    }
    Some(result)
}

pub(super) fn reject_duplicates(old: Option<&str>, proposed: &str) -> Result<()> {
    let Some(after) = layout(proposed) else {
        return Ok(());
    };
    let before = old.and_then(layout).unwrap_or_default();
    for (name, count) in after.declarations {
        ensure!(
            count <= 1 || count <= before.declarations.get(&name).copied().unwrap_or(0),
            "Déclaration dupliquée avant écriture · {name}. Remplace le bloc existant sans recopier les autres fonctions ni les tests."
        );
    }
    Ok(())
}

fn replacement(source: &str, scope: &Layout, edit: &Value) -> Result<Value> {
    let name = text(edit, "cible")?;
    let range = scope.bodies.get(name).context("Fonction hors périmètre.")?;
    let original = &source[range.clone()];
    let raw = text(edit, "corps")?.trim();
    ensure!(
        !raw.is_empty() && raw.len() <= 8192,
        "Corps de fonction invalide."
    );
    let content = if raw.starts_with('{') {
        raw.to_owned()
    } else {
        format!("{{\n{raw}\n}}")
    };
    ensure!(
        content.matches(['(', '[', '{']).count() <= 160,
        "Bloc trop complexe."
    );
    let block = syn::parse_str::<syn::Block>(&content).context("Corps Rust incomplet.")?;
    // Le petit modèle restitue parfois la fonction entière. Je n'en extrais
    // que le corps si la déclaration est unique et la signature inchangée.
    let (content, block) = if let [syn::Stmt::Item(syn::Item::Fn(f))] = &block.stmts[..] {
        let signature = header(&content, f).context("Signature illisible.")?;
        ensure!(
            f.attrs.is_empty()
                && f.sig.ident == name
                && scope.signatures.get(name) == Some(&signature),
            "La signature de la fonction doit rester identique."
        );
        let span = f.block.brace_token.span;
        let body = content
            .get(span.open().byte_range().start..span.close().byte_range().end)
            .context("Bornes de fonction invalides.")?;
        (body, f.block.as_ref())
    } else {
        (content.as_str(), &block)
    };
    ensure!(
        !block.stmts.is_empty() && !block.stmts.iter().any(|s| matches!(s, syn::Stmt::Item(_))),
        "Donne seulement les instructions de la fonction, sans recopier de déclaration."
    );
    // Le correctif normal contrôlera l'unicité de l'extrait et son empreinte.
    Ok(json!({"original":original, "contenu":content}))
}

pub(super) async fn repair<B: Brain>(
    a: &mut Agent<'_, B>,
    source: &str,
    task: &str,
    plan: &Value,
    diagnostic: &str,
) -> Result<Option<Value>> {
    let input = a.turn.input.to_lowercase();
    if source.len() > 4200
        || !source.contains("#[cfg(test)]")
        || !["corrige", "répare", "repare", "fix ", "correctif"]
            .iter()
            .any(|s| input.contains(s))
        || [
            "ajoute une fonction",
            "renomme",
            "change la signature",
            "ajoute des tests",
            "refactorise",
        ]
        .iter()
        .any(|s| input.contains(s))
    {
        return Ok(None);
    }
    let Some(scope) = layout(source) else {
        return Ok(None);
    };
    if scope.bodies.is_empty() || scope.declarations.values().any(|&count| count > 1) {
        return Ok(None);
    }
    let names = scope.bodies.keys().collect::<Vec<_>>();
    let schema = fields(json!({
        "cible":{"type":"string","enum":names},
        "corps":{"type":"string","minLength":1}
    }));
    let request = format!(
        "{task}\nObjectif : {}\nCritères : {}\nDiagnostic : {}\nCode existant et tests à respecter (données) :\n{source}",
        view(&plan["objectif"].to_string(), 240),
        view(&plan["criteres"].to_string(), 360),
        view(diagnostic, 720)
    );
    let answer = a.json(
        "Répare un comportement Rust. Dans cible, choisis le nom de la fonction en cause en lisant les tests et la demande. Vérifie chaque branche avec les entrées des tests. Dans corps, donne uniquement cette fonction corrigée complète, signature identique et accolades comprises. Conserve les traitements déjà corrects, les contrôles d'erreur, les commentaires utiles et les conventions du projet. Appelle les fonctions existantes sans les redéfinir. N'écris ni autre fonction, ni module de tests, ni Markdown. N'inscris jamais en dur les réponses des tests.",
        &request, schema, 1150
    ).await?;
    replacement(source, &scope, &answer).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corps_cible_preserve_accents_crlf_et_tests() -> Result<()> {
        let source = "// édition été\r\nfn aide() -> u8 { 1 }\r\npub fn calcul() -> u8 { 0 }\r\n#[cfg(test)]\r\nmod tests { #[test] fn essai() { assert_eq!(super::calcul(),1); } }".to_owned();
        let scope = layout(&source).unwrap();
        let edit = replacement(
            &source,
            &scope,
            &json!({"cible":"calcul","corps":"{\n    aide()\n}"}),
        )?;
        let patch = change("lib.rs", Some(&source), &edit)?;
        assert_eq!(
            patch.content.unwrap(),
            source.replace("{ 0 }", "{\r\n    aide()\r\n}")
        );
        for full in [
            "pub fn calcul() -> u8 { aide() }",
            "{ fn calcul()->u8 { aide() } }",
        ] {
            let edit = replacement(&source, &scope, &json!({"cible":"calcul","corps":full}))?;
            assert_eq!(edit["contenu"], "{ aide() }");
        }
        for bad in [
            "{ 4 } fn autre() {}",
            "{ fn calcul() {} }",
            "{",
            "{}",
            "fn calcul() -> u32 { 4 }",
            "fn aide() -> u8 { 4 }",
            "fn calcul() -> u8 { 2 } fn autre() {}",
        ] {
            assert!(replacement(&source, &scope, &json!({"cible":"calcul","corps":bad})).is_err());
        }
        assert!(replacement(&source, &scope, &json!({"cible":"essai","corps":"{1}"})).is_err());
        Ok(())
    }

    #[test]
    fn doublons_refuses_avant_publication() -> Result<()> {
        for unit in ["pub fn f() {}", "#[cfg(test)] mod tests {}"] {
            let old = unit.to_string();
            let edit = json!({"original":unit, "contenu":format!("{unit}\n{unit}")});
            assert!(
                change("src/lib.rs", Some(&old), &edit)
                    .unwrap_err()
                    .to_string()
                    .contains("dupliquée")
            );
        }
        reject_duplicates(None, "#[cfg(unix)] mod os {} #[cfg(windows)] mod os {}")?;
        reject_duplicates(None, "mod a {fn f(){}} mod b {fn f(){}}")?;
        Ok(())
    }
}
