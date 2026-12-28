//! Corpus fictif et reproductible. Chaque ligne de réponse est annotée
//! indépendamment des résultats du classement et du texte produit par une IA.
use super::{FOLDER, Library};
use crate::{
    model::Model,
    reports::{self, Citation},
    storage::{Mode, Storage, Turn},
};
use anyhow::{Result, ensure};
use std::{collections::HashSet, fs};
use tokio_util::sync::CancellationToken;

// Fichier puis cinq sections (titre, ligne de preuve, question). Les preuves
// sont donc aux lignes 2, 4, 6, 8 et 10 de chaque fichier, dans cet ordre.
type Section = (&'static str, &'static str, &'static str);
const DOCUMENTS: [(&str, [Section; 5]); 10] = [
    (
        "Patisserie.md",
        [
            (
                "Brioche",
                "La brioche demande 320 g de farine.",
                "Combien de farine pour la brioche ?",
            ),
            (
                "Sablés",
                "Cuire les sablés à 165 degrés.",
                "Température du four des sables ?",
            ),
            (
                "Crème",
                "La crème infuse 15 minutes avec la vanille.",
                "Quelle durée d’infusion de la vanille ?",
            ),
            (
                "Meringue",
                "Battre 90 g de blancs pour la meringue.",
                "Quelle masse de blancs en meringue ?",
            ),
            (
                "Flan",
                "Pour le flan, un moule de 21 cm.",
                "Quel diamètre de moule pour le flan ?",
            ),
        ],
    ),
    (
        "Jardin.md",
        [
            (
                "Serre",
                "Arroser les tomates de la serre tous les trois jours.",
                "Frequence d’arrosage des tomates ?",
            ),
            (
                "Haie",
                "Tailler le charme au mois de juin.",
                "Quand tailler le charme ?",
            ),
            (
                "Bassin",
                "Le filtre du bassin est nettoyé chaque dimanche.",
                "Quel jour de nettoyage du filtre du bassin ?",
            ),
            (
                "Semis",
                "Semer les courgettes en avril.",
                "Quand semer les courgettes ?",
            ),
            (
                "Compost",
                "Humidifier le compost avec 3 litres.",
                "Combien de litres d’eau pour le compost ?",
            ),
        ],
    ),
    (
        "Reseau.md",
        [
            (
                "Wi-Fi",
                "Le routeur Wi-Fi se trouve dans le bureau.",
                "Où est placé le routeur ?",
            ),
            (
                "Sauvegarde",
                "Le NAS effectue sa sauvegarde chaque samedi.",
                "Jour du backup NAS ?",
            ),
            (
                "VPN",
                "Le VPN emploie la passerelle du dépôt.",
                "Quelle passerelle pour le VPN ?",
            ),
            (
                "DNS",
                "Le DNS local garde le cache 45 minutes.",
                "Temps du cache DNS ?",
            ),
            (
                "Fibre",
                "La fibre arrive par une gaine violette.",
                "Couleur de gaine pour la fibre ?",
            ),
        ],
    ),
    (
        "Jeux.md",
        [
            (
                "Path of Exile",
                "La ligue des archers utilise un arc en frêne.",
                "Quel arc pour les archers de PoE ?",
            ),
            (
                "Cité",
                "La ville marchande s’appelle Eloria.",
                "Quel est le nom de la city marchande ?",
            ),
            (
                "Magie",
                "La compétence d’orage inflige 18 dégâts.",
                "Quel damage pour le skill d’orage ?",
            ),
            (
                "Armure",
                "Le plastron en cuir coûte 25 pièces.",
                "Quel prix pour le plastron en cuir ?",
            ),
            (
                "Guilde",
                "Le rendez-vous de la guilde est à la fontaine.",
                "Où retrouver la guilde ?",
            ),
        ],
    ),
    (
        "Atelier.md",
        [
            (
                "Fraiseuse",
                "Vérifier le mandrin avant la mise en route.",
                "Controle du mandrin avant le demarrage ?",
            ),
            (
                "Presse",
                "La maintenance de la presse a lieu le lundi.",
                "Quand effectuer l’entretien de la presse ?",
            ),
            (
                "Tour",
                "La vitesse de broche est de 600 tours par minute.",
                "Quelle vitesse de broche ?",
            ),
            (
                "Perceuse",
                "Le foret étagé est dans le tiroir bleu.",
                "Ou ranger le foret etage ?",
            ),
            (
                "Soudure",
                "Un gabarit rouge sert à la soudure du cadre.",
                "Couleur du gabarit de soudure ?",
            ),
        ],
    ),
    (
        "Transport.md",
        [
            (
                "Autobus",
                "Le départ du bus vers Lyon est à 8 h.",
                "Heure du depart pour Lyon ?",
            ),
            (
                "Train",
                "Le quai de départ vers Milan est le 7.",
                "Quel quai pour Milan ?",
            ),
            (
                "Vélo",
                "Les pneus du vélo gonflés à 4 bars.",
                "Pression en bars des pneus du velo ?",
            ),
            (
                "Navette",
                "La navette de nuit dessert la gare centrale.",
                "La navette nocturne dessert quelle gare ?",
            ),
            (
                "Randonnée",
                "Le sentier des chênes dure cinq heures.",
                "Combien de temps pour le sentier des chenes ?",
            ),
        ],
    ),
    (
        "Photo.md",
        [
            (
                "Portrait",
                "Objectif de portrait de 85 mm.",
                "Quelle focale pour les portraits ?",
            ),
            (
                "Paysage",
                "Le trépied pour les paysages pèse 2 kg.",
                "Masse du trepied de paysage ?",
            ),
            (
                "Nuit",
                "Pour la voie lactée, sensibilité ISO 1600.",
                "Réglage ISO voie lactee ?",
            ),
            (
                "Tirage",
                "Le papier mat convient aux tirages monochromes.",
                "Quel papier pour les tirages monochromes ?",
            ),
            (
                "Stockage",
                "Les négatifs sont rangés dans la boîte verte.",
                "Où trouver les negatifs ?",
            ),
        ],
    ),
    (
        "Musée.md",
        [
            (
                "Horloge",
                "La grande horloge est dans la salle des reflets.",
                "Quelle salle pour la grande horloge ?",
            ),
            (
                "Visites",
                "Visite guidée le mercredi après-midi.",
                "Quel jour pour une visite guidee ?",
            ),
            (
                "Vitrine",
                "La vitrine des bijoux porte le numéro 17.",
                "Numero de la vitrine des bijoux ?",
            ),
            (
                "Sculpture",
                "Le buste du hall est en marbre.",
                "Quel matériau pour le buste du hall ?",
            ),
            (
                "Catalogues",
                "Le catalogue comporte 88 pages.",
                "Combien de pages dans le catalogue ?",
            ),
        ],
    ),
    (
        "Logistique.md",
        [
            (
                "Inventaire",
                "Le scanner lit les étiquettes RFID.",
                "Comment lire les etiquettes RFID ?",
            ),
            (
                "Expédition",
                "Les colis fragiles utilisent des cartons doubles.",
                "Quel carton pour les colis fragiles ?",
            ),
            (
                "Palettes",
                "La palette de vis contient 60 boîtes.",
                "Quantité de boites sur la palette de vis ?",
            ),
            (
                "Livraisons",
                "Le camion de livraison utilise le portail sud.",
                "Quel portail pour le camion ?",
            ),
            (
                "Retours",
                "Le formulaire de retour porte la référence RMA.",
                "Réf du formulaire RMA ?",
            ),
        ],
    ),
    (
        "Laboratoire.md",
        [
            (
                "Balance",
                "La balance est étalonnée vendredi.",
                "Jour d’etalonnage de la balance ?",
            ),
            (
                "Réfrigérateur",
                "Le réfrigérateur est réglé à 4 degrés.",
                "Température du refrigerateur ?",
            ),
            (
                "Éclairage",
                "L’éclairage LED est fixé au plafond.",
                "Où est fixé l’eclairage LED ?",
            ),
            (
                "Chromatique",
                "Le mélange bleu et jaune produit du vert.",
                "Quelle couleur si je mélange bleu et jaune ?",
            ),
            (
                "Manuel",
                "La procédure de rangement porte la référence LUX.",
                "Quel protocole pour le rangement LUX ?",
            ),
        ],
    ),
];

const PRODUCTS: [&str; 5] = ["Blender", "Python", "Unity", "Windows", "Rust"];
const VERSIONS: [&str; 4] = ["3.25", "3.25.0", "3.25.0b", "3.25.1"];
const CONFLICTS: [&str; 10] = [
    "Sésame", "Cannelle", "Cumin", "Muscade", "Girofle", "Curcuma", "Paprika", "Thym", "Romarin",
    "Estragon",
];

#[test]
fn cent_questions_annotees_sur_le_catalogue_local() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let folder = dir.path().join(FOLDER);
    fs::create_dir_all(&folder)?;
    for (name, sections) in DOCUMENTS {
        let body: String = sections
            .iter()
            .map(|(heading, fact, _)| format!("# {heading}\n{fact}\n"))
            .collect();
        fs::write(folder.join(name), body)?;
    }
    // Les produits partagent les mêmes numéros fictifs. L'identifiant seul
    // ne distingue donc ni un logiciel ni un correctif.
    for product in PRODUCTS {
        let mut body = String::new();
        for (i, v) in VERSIONS.iter().enumerate() {
            body.push_str(&format!(
                "# {product} {v}\nRéglage du curseur sur {}.\n",
                i + 1
            ));
        }
        fs::write(folder.join(format!("{product}.md")), body)?;
    }
    for (i, spice) in CONFLICTS.iter().enumerate() {
        for (edition, n) in [("A", 10 + i), ("B", 30 + i)] {
            fs::write(
                folder.join(format!("Dosage-{i}-{edition}.md")),
                format!("{spice} {n} g."),
            )?;
        }
    }
    let lib = Library::new(dir.path(), Storage::open(dir.path())?);
    let cancel = CancellationToken::new();
    let ask = |input: &str| -> Result<_> {
        let mut t = Turn::new(String::new(), input.to_owned(), Mode::Chat, Model::Small);
        lib.prepare(&mut t, &cancel)?;
        Ok(t.memory)
    };
    let mut misses = Vec::new();
    for (name, sections) in DOCUMENTS {
        for (i, (_, fact, question)) in sections.iter().enumerate() {
            let line = 2 * i + 2;
            let hits = ask(question)?;
            if !hits.iter().take(5).any(|p| {
                p.title.split(" · ").next() == Some(name)
                    && p.start <= line
                    && line <= p.end
                    && p.excerpt.contains(fact)
            }) {
                misses.push(format!("{name} ligne {line} · {question}"));
            }
        }
    }
    println!(
        "Passage attendu parmi les cinq premiers : {}/50. Manqués : {misses:?}",
        50 - misses.len()
    );
    ensure!(misses.len() <= 5, "Moins de 45 passages attendus sur 50");
    // Douze sujets absents, puis huit sujets proches qui ne contiennent
    // aucun justificatif de la mesure demandée.
    for noun in [
        "cardamome",
        "aquarelle",
        "télescope",
        "harpon",
        "mandoline",
        "phonographe",
        "gazelle",
        "glaïeul",
        "myrtille",
        "émeraude",
        "perroquet",
        "sémaphore",
    ] {
        ensure!(
            ask(&format!("Que disent mes notes sur {noun} ?"))?.is_empty(),
            "Sujet absent : {noun}"
        );
    }
    for noun in [
        "brioche", "serre", "routeur", "plastron", "mandrin", "navette", "trépied", "horloge",
    ] {
        let hits = ask(&format!("Quel est le prix du produit {noun} en euros ?"))?;
        ensure!(!hits.is_empty(), "Aucune note voisine pour {noun}");
        for n in 1..=hits.len() {
            let statement = format!("Le prix du produit {noun} est de 999 euros [M{n}].");
            let (answer, partial) = reports::verified_evidence(&statement, &[], &hits, &[], false);
            ensure!(partial && answer.is_empty(), "Prix inventé : {noun}");
        }
    }
    for product in PRODUCTS {
        for (i, v) in VERSIONS.iter().enumerate() {
            let hits = ask(&format!("Réglage du curseur de {product} {v} ?"))?;
            let line = 2 * i + 2;
            ensure!(
                !hits.is_empty()
                    && hits
                        .iter()
                        .all(|p| p.title.starts_with(&format!("{product}.md · "))
                            && p.start <= line
                            && line <= p.end
                            && crate::search::matches_version(&p.excerpt, v)),
                "Mauvais produit ou correctif : {product} {v}"
            );
        }
    }
    for (i, spice) in CONFLICTS.iter().enumerate() {
        let hits = ask(&format!("Quel dosage pour {spice} ?"))?;
        let first = hits
            .iter()
            .position(|p| p.excerpt.contains(&format!("{spice} {} g", 10 + i)));
        let second = hits
            .iter()
            .position(|p| p.excerpt.contains(&format!("{spice} {} g", 30 + i)));
        let (Some(a), Some(b)) = (first, second) else {
            anyhow::bail!("Conflit incomplet : {spice}")
        };
        let cited = HashSet::from([Citation::Local(a + 1)]);
        let answer = format!("{spice} {} g [M{}].", 10 + i, a + 1);
        let detail = reports::local_conflicts(&hits, &cited, &answer).unwrap_or_default();
        ensure!(
            detail.contains(&format!("{} g [M{}]", 30 + i, b + 1)),
            "Valeur contraire absente : {spice}"
        );
    }
    println!("20 absences de preuve, 20 contrôles de version et 10 conflits corrects.");
    Ok(())
}
