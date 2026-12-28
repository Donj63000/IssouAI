//! Le modèle décrit une scène paramétrique. Le moteur, les maillages et les
//! contrôles sont fournis en Python lisible avec chaque projet compatible.
use super::*;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub(super) struct Scene {
    pub objet: String,
    metal: String,
    pub tours: u16,
    pub vitesse: u16,
    pub mouvement: String,
    #[serde(default)]
    curseur: bool,
    #[serde(default)]
    moderne: bool,
}

fn schema() -> Value {
    fields(json!({
        "objet":{"type":"string","enum":["vis","ressort"]},
        "metal":{"type":"string","enum":["acier","cuivre","or","bleu","rouge","vert"]},
        "tours":{"type":"integer","minimum":4,"maximum":16},
        "vitesse":{"type":"integer","minimum":5,"maximum":240},
        "mouvement":{"type":"string","enum":["vissage","compression","rotation"]},
    }))
}

// Une demande de jeu, de fichier de rendu ou de technologie particulière
// reste confiée au développeur généraliste. Une faute de frappe ne sélectionne aucun éditeur.
pub(super) fn applicable(input: &str, previous: Option<&Scene>) -> bool {
    static OBJET: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\b(?:vis|ressort|screw|spring)\b").unwrap());
    static SPECIAL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\b(?:jeu|blender|unreal|bpy|opengl|pygame|matplotlib|manim|three\.js|mp4|vidéo|video|gif|gltf|glb|obj|stl|exporte|exporter|turtle|écrou|ecrou|moteur|système|plusieurs|deux vis|deux ressorts)\b").unwrap()
    });
    let s = input.to_lowercase();
    if SPECIAL.is_match(&s) {
        return false;
    }
    if previous.is_some()
        && [
            "vitesse",
            "vite",
            "rapide",
            "lente",
            "lentement",
            "tourne",
            "tourner",
            "compression",
            "comprima",
            "comprime",
            "couleur",
            "métal",
            "metal",
            "cuivre",
            "acier",
            "bleu",
            "rouge",
            "doré",
            "vert",
            "spire",
            "filet",
            "rotation",
            "vissage",
            "tr/min",
            "curseur",
            "slider",
            "matériau",
            "modernise",
            "moderniser",
        ]
        .iter()
        .any(|w| s.contains(w))
    {
        return true;
    }
    OBJET.is_match(&s)
        && (s.contains("3d") || s.contains("trois dimensions"))
        && [
            "anim", "tourne", "tourner", "vissag", "comprim", "compress", "rotat", "visualis",
            "modélis", "affiche", "dessine", "rendu", "simul",
        ]
        .iter()
        .any(|w| s.contains(w))
}

pub(super) async fn design<B: Brain>(
    agent: &mut Agent<'_, B>,
    previous: Option<&Scene>,
) -> Result<Scene> {
    agent.activity(
        "Développeur",
        "model",
        1,
        "Définition de la géométrie, du métal et du mouvement en Python",
    )?;
    let task = format!(
        "Scène précédente si révision : {}\nConsigne actuelle : {}",
        serde_json::to_string(&previous)?,
        shorten(&agent.turn.input, 2000)
    );
    let value = agent.json("Configure la pièce mécanique dans une fenêtre Python 3D interactive. Choisis l’objet demandé. Pour une vis simple, choisis le vissage avec 11 filets. Pour un ressort simple, choisis la compression avec 8 spires. Choisis une vitesse raisonnable de 30 à 70 tours/minute sauf consigne différente. Garde la scène précédente inchangée sauf pour les propriétés à modifier.",&task,schema(),240).await?;
    revise(
        serde_json::from_value(value)?,
        previous,
        &agent.turn.input.to_lowercase(),
    )
}

fn revise(mut scene: Scene, previous: Option<&Scene>, texte: &str) -> Result<Scene> {
    let demande_curseur = texte.contains("curseur") || texte.contains("slider");
    let moderniser = texte.contains("modernis")
        || texte.contains("matériau")
        || texte.contains("matériaux")
        || texte.contains("nouvelle interface");
    let vitesse_double = [
        "deux fois plus vite",
        "deux fois plus rapide",
        "2 fois plus vite",
        "2 fois plus rapide",
        "double la vitesse",
        "double sa vitesse",
        "double son régime",
        "double sa rotation",
    ]
    .iter()
    .any(|w| texte.contains(w));
    let teinte = ["rouge", "bleu", "vert", "cuivre", "acier", "doré"]
        .iter()
        .any(|s| texte.contains(s));
    if let Some(old) = previous {
        // Une retouche de l'interface ne redéfinit pas la mécanique. J'évite
        // aussi qu'une valeur par défaut du modèle écrase une révision validée.
        if demande_curseur || moderniser || vitesse_double {
            if !texte.contains("spire") && !texte.contains("filet")
                || texte.contains("sans modifier sa forme")
            {
                scene.tours = old.tours;
            }
            if !["compression", "rotation", "vissage"]
                .iter()
                .any(|s| texte.contains(s))
            {
                scene.mouvement = old.mouvement.clone();
            }
            if !texte.contains("tr/min") && !texte.contains("tours par minute") {
                scene.vitesse = old.vitesse;
            }
            if !teinte {
                scene.metal = old.metal.clone();
                if moderniser && (texte.contains("couleur") || texte.contains("matériau")) {
                    scene.metal = if old.metal == "cuivre" {
                        "acier"
                    } else {
                        "cuivre"
                    }
                    .to_owned();
                }
            }
        }
        if vitesse_double {
            let vitesse = old.vitesse * 2;
            ensure!(
                vitesse <= 240,
                "Le double de la vitesse dépasserait 240 tr/min."
            );
            scene.vitesse = vitesse;
        }
    } else if (5..=240).contains(&scene.vitesse)
        && !texte.replace("3d", "").chars().any(|c| c.is_ascii_digit())
    {
        scene.vitesse = scene.vitesse.clamp(30, 70);
    }
    scene.curseur = if demande_curseur {
        !["retire", "enlève", "supprime", "sans curseur"]
            .iter()
            .any(|s| texte.contains(s))
    } else {
        previous.is_some_and(|s| s.curseur)
    };
    scene.moderne = moderniser || previous.is_some_and(|s| s.moderne);
    if texte
        .split(|c: char| !c.is_alphabetic())
        .any(|s| s == "vis" || s == "screw")
    {
        scene.objet = "vis".into();
    } else if texte
        .split(|c: char| !c.is_alphabetic())
        .any(|s| s == "ressort" || s == "spring")
    {
        scene.objet = "ressort".into();
    } else if let Some(previous) = previous {
        scene.objet = previous.objet.clone();
    }
    if scene.objet == "ressort"
        && (scene.mouvement == "vissage"
            || texte.contains("comprim")
            || texte.contains("compression"))
    {
        scene.mouvement = "compression".into()
    }
    if scene.objet == "vis"
        && (scene.mouvement == "compression"
            || texte.contains("vissage")
            || texte.contains("visser")
            || texte.contains("avance")
            || (previous.is_none() && !texte.contains("rotat") && !texte.contains("tourn")))
    {
        scene.mouvement = "vissage".into()
    }
    Ok(scene)
}

impl Scene {
    pub fn files(&self) -> Result<Files> {
        ensure!(
            matches!(self.objet.as_str(), "vis" | "ressort")
                && matches!(
                    self.metal.as_str(),
                    "acier" | "cuivre" | "or" | "bleu" | "rouge" | "vert"
                )
                && (4..=16).contains(&self.tours)
                && (5..=240).contains(&self.vitesse)
                && (self.mouvement == "rotation"
                    || self.objet == "vis" && self.mouvement == "vissage"
                    || self.objet == "ressort" && self.mouvement == "compression"),
            "Paramètres de la scène 3D invalides."
        );
        let config = serde_json::to_string_pretty(&self)?;
        let main = format!(
            r#""""Programme Python 3D. Je peux modifier chaque paramètre de SCENE."""
import sys
import json
from atelier3d import Piece, lancer

SCENE = json.loads(r'''{config}''')


def creer_piece():
    return Piece(**SCENE)


if __name__ == "__main__":
    lancer(creer_piece(), verification="--verification" in sys.argv,
           apercu="--apercu" in sys.argv, qualification="--qualification" in sys.argv)
"#
        );
        Ok(Files::from([
            ("main.py".into(), main),
            ("atelier3d.py".into(), include_str!("atelier3d.py").into()),
            (
                "test_main.py".into(),
                include_str!("test_atelier.py").into(),
            ),
        ]))
    }
    pub fn usage(&self) -> String {
        let nom = if self.objet == "vis" {
            "Vis à six pans creux"
        } else {
            "Ressort hélicoïdal"
        };
        let commande = if self.curseur {
            "Déplace le curseur pour régler la vitesse de 5 à 240 tr/min, même en pause."
        } else {
            "Les boutons − et + modifient la vitesse."
        };
        let finition = if self.moderne {
            " Le métal brossé reçoit une lumière froide et des reflets chauds."
        } else {
            ""
        };
        format!(
            "**{nom}** · {} spires · {} · {} · {} tr/min.{finition}\n\nClique sur **Lancer l’animation**. Glisse la souris pour pivoter et utilise la molette pour zoomer. {commande} Espace met en pause ou reprend la lecture. Échap ferme la fenêtre. La scène est réglable dans main.py. La géométrie et la projection sont dans atelier3d.py.",
            self.tours, self.metal, self.mouvement, self.vitesse
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn modele() -> Scene {
        Scene {
            objet: "vis".into(),
            metal: "acier".into(),
            tours: 11,
            vitesse: 45,
            mouvement: "vissage".into(),
            curseur: false,
            moderne: false,
        }
    }

    #[test]
    fn retouches_sans_perdre_la_geometrie() -> Result<()> {
        let mut scene = modele();
        let parasite = Scene {
            objet: "ressort".into(),
            mouvement: "compression".into(),
            metal: "or".into(),
            tours: 4,
            vitesse: 9,
            ..modele()
        };
        for (i, prompt) in [
            "double sa vitesse sans modifier sa forme.",
            "ajoute un curseur de vitesse.",
            "modernise l’interface et améliore les matériaux et les couleurs.",
        ]
        .into_iter()
        .enumerate()
        {
            assert!(applicable(prompt, Some(&scene)));
            scene = revise(parasite.clone(), Some(&scene), prompt)?;
            assert_eq!(scene.objet, "vis");
            assert_eq!(scene.mouvement, "vissage");
            assert_eq!(scene.vitesse, 90);
            assert_eq!(scene.tours, 11);
            assert_eq!(scene.curseur, i >= 1);
            assert_eq!(scene.moderne, i == 2);
            assert_eq!(scene.metal, if i == 2 { "cuivre" } else { "acier" });
            scene.files()?;
        }
        scene.vitesse = 150;
        assert!(revise(modele(), Some(&scene), "double sa vitesse").is_err());
        Ok(())
    }

    #[tokio::test]
    #[ignore = "Vraie fenêtre Tk et glisser du curseur sans modèle"]
    async fn manipulations_fenetre_vis() -> Result<()> {
        let base = super::super::tests::base_test()?;
        let cancel = CancellationToken::new();
        for scene in [
            modele(),
            Scene {
                curseur: true,
                moderne: true,
                vitesse: 90,
                ..modele()
            },
        ] {
            let result = execute(
                &base,
                &scene.files()?,
                &[],
                Entry::Main,
                RunInput {
                    args: vec!["--qualification".into()],
                    ..Default::default()
                },
                &cancel,
            )
            .await?;
            println!("{}", result.text);
            assert_eq!(result.code, 0, "{}", result.text);
            assert!(result.text.contains("ISSOU_ATELIER "));
        }
        Ok(())
    }
    #[test]
    fn choix_par_capacite() {
        for s in [
            "Crée une animation 3D d'un vis",
            "Dessine un ressort en trois dimensions animé",
            "Modélise une vis 3D qui tourne",
        ] {
            assert!(applicable(s, None), "{s}");
        }
        for s in [
            "Je vis à Paris, fais un jeu 3D",
            "Anime une vis 3D dans Blender",
            "Crée un ressort d’amortisseur en 3D avec pygame",
            "Calcule le pas de vis",
            "Anime un soleil en 3D",
        ] {
            assert!(!applicable(s, None), "{s}");
        }
    }

    #[tokio::test]
    #[ignore = "Fenêtre Tk masquée et vrais tests sous AppContainer sans modèle"]
    async fn geometrie_et_lancement() -> Result<()> {
        let base = super::super::tests::base_test()?;
        for (objet, mouvement, tours) in [("vis", "vissage", 11), ("ressort", "compression", 8)] {
            let scene = Scene {
                objet: objet.into(),
                metal: "acier".into(),
                tours,
                vitesse: 45,
                mouvement: mouvement.into(),
                curseur: false,
                moderne: false,
            };
            let files = scene.files()?;
            let check =
                check_project(&base, &files, &[], true, None, &CancellationToken::new()).await?;
            println!("{objet} · {}\n{}", check.summary, check.text);
            assert!(check.ok && check.behavior);
        }
        Ok(())
    }
}
