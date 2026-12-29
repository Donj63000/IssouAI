# Issou.AI · Validation des corrections du 25 décembre 2026

**Windows x64, version 0.2.0, candidat local `beta-20261225.1`.** La numérotation reprend [l’audit avant correction](audit-code-2026-12-25.md). Le dossier de travail comprenait déjà des fichiers modifiés et des modules hors index Git. Le commit de départ `7280c6f` seul ne représente donc ni l’état audité ni le candidat.

**Bilan du candidat.** Les 30 constats numérotés ont un correctif et un contrôle de non-régression. Les 475 tests standard sont passés, ainsi que 20 épreuves Rust complémentaires au cours de la campagne. Les [essais en fenêtre](#parcours-vérifiés-dans-les-fenêtres-windows) détaillent aussi les échecs et les reprises. L’installateur est vérifié localement avec le 9B emprunté. La qualification de diffusion du 27B sur le matériel cible reste à faire.

## Comment interpréter les résultats

Une réussite couvre le scénario indiqué. La qualification du moteur installé, une installation neuve et une publication sont trois opérations distinctes. Les essais utilisent des fiches, conversations, projets et profils de test. L’aide [du mode GM](mode-gm.md) décrit le parcours de diagnostic volontaire du 27B.

## Résultats par lot

| N° | Situation de départ | Contrôle de non-régression et résultat |
|---|---|---|
| 01 | Nombre partiellement remplacé, confusion d’unité ou de destinataire | **Réussi** sur les fiches fictives. `1 200 €` devient `35 €`, espaces insécables compris. Le remplacement de 200 mm par 2 m garde une unité cohérente. Un destinataire absent ou ambigu déclenche une clarification. Les droits et la révision sont revérifiés. |
| 02 | Ajout répété en reprise Working | **Réussi** sur le journal et le contrôleur. Deux reprises réutilisent l’identité initiale. Un nouvel ordre volontaire conserve sa propre identité. |
| 04 | 150 g de sucre pouvaient justifier 150 g de farine | **Réussi** sur les extraits contrôlés. Le sujet, la valeur et l’unité doivent correspondre dans le passage cité. Les inversions et les valeurs absentes sont écartées. |
| 11 | Rust reconnu dans Trust ou version trouvée dans la navigation | **Réussi** sur des pages témoins. Le couple produit-version doit être attesté. Un titre précis de page lue peut porter la version d’un extrait sans numéro concurrent. |
| 27 | Relecture de tous les paragraphes à chaque séparation | **Réussi** sur 25, 50, 100 et 500 paragraphes. Seuls les nouveaux blocs stables sont vérifiés en cours de rédaction. Tout changement de sources ou version invalide le cache. La clôture refait un contrôle complet. |
| 05 | Perte du dernier résultat en mode local | **Réussi** sur la préparation de tâche après réouverture de la base. Le dernier résultat est accessible sans redonner de droit réseau. |
| 09 | Résumé d’un TXT déclenchant une recherche vide | **Réussi** sur les formulations de résumé local et sur la vérification publique explicite. |
| 10 | Deux fiches pertinentes donnaient zéro résultat ensemble | **Réussi** sur Python 3.13 et Rust 1.80. La sélection se fait par couple puis regroupe les passages avec leurs références. |
| 03 | Écriture possible après « sans rien modifier » ou chemin Windows mal reconnu | **Réussi** sur propositions simulées, chemins avec espaces, guillemets, antislashs et corrections hors cible. Les interdictions priment avant publication. Le contrôle a été étendu à la mémoire dans les trois modes, avec et sans approbation manuelle. |
| 14 | Demande polie prise pour une question ou explication de code envoyée au Web | **Réussi** sur demandes de création, questions documentaires et lecture d’un symbole local. |
| 15 | Synthèse non récupérable après la fin d’une commande | **Réussi** sur les états simulés. Une sortie terminée est réutilisable. Un effet indéterminé reste signalé sans nouvel appel. |
| 06 | Une ancienne vue du formulaire effaçait un mouvement concurrent | **Réussi** avec deux vues. Le renommage conserve les 15 minutes et un seul mouvement. Les modifications concurrentes du même champ sont contrôlées. Concerne les programmes nouvellement générés. |
| 07 | Fichier de test inaccessible omis de la vérification | **Réussi** avec verrou puis libération. Un fichier inaccessible empêche de certifier la révision. La recherche ordinaire peut encore parcourir les autres fichiers. |
| 08 | Défaut d’environnement traité comme erreur dans les sources | **Réussi** sur projet sans profil et paquet absent. La validation bloquée ne déclenche pas de correction du projet. |
| 16 | Une fonction simplement appelée était considérée comme testée | **Réussi** sur les exemples de calcul erroné, de résultats ignorés, écrasés ou comparés à eux-mêmes. La détection Python suit les usages simples du résultat. Elle ne démontre pas la qualité de toute assertion arbitraire. |
| 17 | Ancienne liste de dépendances Python conservée | **Réussi** sur deux révisions avec puis sans paquets. Une empreinte obsolète exige une nouvelle vérification. |
| 19 | Gain attribué à deux fenêtres effectives identiques | **Réussi** sur cinq paires simulées. Auto et Manuel à 8 192 sur le même moteur ne donnent aucune recommandation. |
| 20 | Un JSON général cassé empêchait le démarrage | **Réussi** au démarrage du contrôleur sur base endommagée. L’ancienne valeur est conservée à part. Le fil et les profils restent disponibles, une fiche est relue à la même révision, Web et GM redémarrent désactivés. |
| 21 | Mémoire partagée comptée deux fois | **Réussi** sur calculs simulés. Le contrôle commun à l’installation et au moteur exclut la VRAM partagée du cumul et bloque le transfert avant téléchargement si la marge manque. |
| 22 | Après échec Vulkan à 4 096, repli CPU impossible | **Réussi** sur un arrêt simulé à 4 096 en Auto et en Manuel. Le CPU réévalue ses propres limites. |
| 23 | Déchargement deux secondes après une réponse | **Réussi** avec l’échange entre les secondes 51 et 58. L’inactivité est décomptée depuis la fin de la mission. |
| 24 | Fenêtre demandée confondue avec une capacité confirmée | **Réussi** sur serveur local simulé. Un compteur absent reste inconnu et une fenêtre non confirmée ne permet pas de valider l’installation. |
| 28 | Premier moteur invisible au tableau GM | **Réussi** sur le parcours de chargement avec serveur témoin. La publication du moteur précède la première question. |
| 29 | Longueur visible assimilée à la réserve de réponse | **Réussi** sur la construction des requêtes. Les réglages expliquent le budget partagé par passe. Les compteurs du moteur sont séparés du texte visible recompté. |
| 12 | Résultat trop ancien introuvable à l’ouverture | **Réussi** sur 501 tours. La recherche transmet le message cible. La fenêtre de 100 messages peut avancer, reculer et rejoindre les derniers échanges. |
| 13 | Pièces jointes conservées après suppression d’un fil | **Réussi** côté application et interface. Le registre ne libère que les pièces du fil dont la suppression est confirmée. |
| 18 | Refus de l’éditeur confondu avec une réponse perdue | **Réussi** sur les simulations de sélection modifiée, expiration, erreur d’exécution et réponse perdue. Pas de rejeu automatique après transmission incertaine. |
| 25 | Retrait interrompu sans possibilité de reprise | **Réussi** sur un faux GGUF verrouillé puis libéré. Programme et inventaire subsistent jusqu’à la fin des retraits susceptibles d’échouer. |
| 26 | Ancien raccourci ignoré après changement de dossier | **Réussi** avec de vrais raccourcis dans un menu jetable. Déplacement A vers B, restauration en cas d’échec et conservation d’un lien étranger. |
| 30 | Clippy bloqué sur la manipulation d’un handle Windows | **Réussi** sur toutes les cibles. Le handle est emprunté et la durée du verrou dans le test asynchrone est réduite. |

## Mesures reproductibles

### Mémoire permanente

Cent requêtes par taille après cinq requêtes de chauffe sur des données synthétiques. Le 95ᵉ percentile désigne le délai en dessous duquel tombent 95 % des recherches. L’objectif du banc est de 500 ms. Le temps du modèle et du réseau est exclu.

| Fiches | Index initial et première recherche | Médiane à chaud | 95ᵉ percentile | Maximum |
|---:|---:|---:|---:|---:|
| 100 | 116 ms | 2,49 ms | 3,49 ms | 8,38 ms |
| 1 000 | 969 ms | 2,75 ms | 4,30 ms | 5,26 ms |
| 10 000 | 11,03 s | 4,01 ms | 6,58 ms | 7,08 ms |

Les modifications et renommages unitaires ont réindexé une seule fiche chacun. Deux mille fiches hors sélection ont laissé les références identiques. Une fiche de 2 Mo a été ajoutée et retrouvée en 372 ms. L’index de 12 004 fiches a été reconstruit en 9,57 s, avec les mêmes résultats. Source locale des mesures, `target/mesures-memoire/validationMemoire1.log`.

### Citations pendant la rédaction

Essai synthétique de paragraphes courts avec une source. Chaque bloc stabilisé est analysé une fois avant la clôture. Les contrôles finaux sont plus exigeants que dans l’audit. Les chronométrages sont indicatifs et dépendent de la charge du PC. Ils ne mesurent pas la durée d’une réponse complète.

| Paragraphes | Contrôles successifs avant correction | Flux après correction | Contrôle final complet après correction |
|---:|---:|---:|---:|
| 25 | 1,91 ms | 0,30 ms | 0,26 ms |
| 50 | 6,56 ms | 0,58 ms | 0,58 ms |
| 100 | 26,90 ms | 1,31 ms | 1,31 ms |
| 500 | Non mesuré | 6,36 ms | 5,08 ms |

### Moteur et mode GM

Le banc complet `gm_reel_9b` a été exécuté sur Qwen 3.5 9B avec Vulkan et une GeForce RTX 4060 Laptop. Le premier chargement a pris 22,90 s. L’essai, la comparaison et l’optimisation ont laissé le profil inchangé. Le comparateur a refusé les deux variantes. Seulement trois puis deux paires sur cinq étaient favorables, avec une forte dispersion. Aucune accélération du modèle n’est établie.

Au premier essai, les treize réponses de contrôle étaient correctes. La fenêtre a été confirmée à 4 096, 8 192, 16 384, 32 768 et 65 536 jetons. Chaque palier a réellement lu **2 689 jetons** pour retrouver un code au milieu d’un document. À la demande de 131 072, le moteur a rétabli 65 536. La montée s’est arrêtée, 262 144 n’a pas été tenté. Le diagnostic a indiqué un résultat partiel et le moteur de départ à 8 192 a été restauré.

Le moteur a signalé de la réflexion sur les deux calculs avec budgets de 128 et 512. Leur réponse visible de trois jetons a été recomptée par le moteur, pour des productions totales de 134 et 234 jetons. Le décompte précis de la réflexion reste indisponible sur ce serveur. La différence entre total et texte visible peut inclure des jetons techniques.

Un deuxième diagnostic, cette fois avec le moteur arrêté au départ, a duré 262 s avec les deux contrôles supplémentaires de longueur. Le profil est resté inchangé, la vérification d’interruption a réussi et le moteur a été déchargé. Les 14 réponses étaient correctes. Les six fenêtres de 4 096 à **131 072** ont été confirmées, sur la même sonde de **2 689 jetons**. Le contrôle de mémoire a empêché le chargement à **262 144**. Le résultat est donc partiel. Ces deux campagnes montrent que la fenêtre confirmée peut varier sur le même PC. Aucune des deux ne mesure la qualité sur un contexte entièrement rempli. La seconde a coïncidé en partie avec une compilation.

Les deux demandes de texte volontairement trop long ont été signalées comme tronquées. Sans réflexion, 64 jetons au total et 64 jetons visibles pour une limite de 64. Avec un budget de réflexion de 128, 192 au total et 62 visibles pour une limite de 192. Le rapport technique du second diagnostic a été extrait du journal, mis en forme puis relu dans `target/validation-20261225/Diagnostic-9B.json`. Le premier essai est conservé séparément.

Les essais de l’export contrôlent l’aperçu périmé, l’annulation, la désactivation du mode GM, une écriture refusée et la protection d’un fichier existant. Des marqueurs fictifs vérifient l’exclusion du contenu privé. L’enregistrement est local, sans transfert automatique.

## Vérifications techniques

| Contrôle | Résultat et limites |
|---|---|
| Rust en configuration de livraison | 348 réussites, 0 échec. Les 51 épreuves qui demandent un environnement spécifique sont ignorées par défaut. Les exécutions séparées sont indiquées ci-dessous. |
| JavaScript | 87 réussites sur les six suites du chat et les deux suites de l’installateur. |
| Python | 40 réussites par découverte, dont les formulaires concurrents et les protections du paquet et de la promotion. |
| Clippy | Code de sortie 0 sur toutes les cibles. 19 avertissements distincts dont 16 communs à la bibliothèque et aux tests. Ils concernent des simplifications de conditions et de multiples, une référence mutable inutile et le nombre d’arguments d’une fonction. L’erreur sur le handle Windows et l’attente asynchrone sous verrou ont disparu. |
| Copie isolée des sources | 198 fichiers nécessaires au code, à la construction et aux tests extraits sans fichiers privés. Contrôle de toutes les cibles par Clippy et fabrication des deux exécutables de cette copie avec le cache de dépendances local. Le dossier `target/validation-20261225` conserve le manifeste des empreintes et l’archive des sources. |
| Terminal et génération | Six réussites supplémentaires sous Windows. Faux succès, import de roue Python, formulaire SQLite, échec puis correction d’un programme, Node et reprise de commande après interruption de synthèse. Le compteur de lancement reste à 1. L’absence de `serde_json` dans le cache du projet de test bloque sa vérification hors ligne. |
| Connecteurs 3D | Blender 5.3.1 et Unreal Editor 5.9.0, liaisons réelles sur scènes jetables et essais hors écran réussis. Les avertissements Unreal concernant les SDK des autres plateformes ne concernent pas ce test Windows. |
| Réparation du nouveau paquet | 193 fichiers contrôlés. Retrait de `moteur/ggml-base.dll` dans l’installation jetable, défaut détecté, réparation puis retrait isolé. Le faux modèle et la note externe sont intacts. |

Les deux premières anomalies rencontrées en suite Rust concernaient une relance qui perdait le titre exact « Exploration 6.4.0 » et un fichier trop grand qui interrompait la recherche du projet. Les tests correspondants passent après correction. Deux contrôles de liens physiques refusés dans le bac à sable ont réussi avec les droits NTFS normaux des dossiers de test.

## Ajustements après les premières réponses réelles

Sur les essais réels suivants, la première version du correctif n’a pas satisfait la demande de nom anglais complet au premier tour. Les trois pages contenaient le nom, mais le premier essai Web public ne reprenait que l’intitulé abrégé de la rubrique. L’essai avec une fiche privée masquait le texte et a détecté l’absence du nom attendu. Dans les deux parcours, le deuxième et le troisième tour ont réussi.

La correction distingue l’intitulé de la ligue et le titre complet quand leur lien apparaît dans le même passage lu pour la version visée. Elle écarte les versions concurrentes et préserve le contrôle des références. Les questions simples sur un nom de ville ou de ligue dans une version reconnue ont deux pistes ciblées. Cela évite de dépenser un appel au modèle pour générer une date de sortie non demandée. Les questions plus complexes conservent leur planification.

Le premier calcul du test sans Internet avait donné 15 au lieu de 75 avant même la relance. Un calcul local fournit désormais au modèle le résultat des multiplications et mouvements de stock explicites, et des changements simples à partir d’une réponse sans ambiguïté. Les tests couvrent les unités incompatibles, les valeurs multiples, les retraits impossibles et les dépassements de capacité.

Après cet ajustement, l’échange hors réseau a bien produit « 75 bleus » puis « 67 bleus » avec zéro requête. Le parcours des trois questions a réussi avec mémoire privée, aussi bien avec des sources contrôlées que sur le Web public. Sans fiche, un premier tour public a encore renvoyé le seul intitulé abrégé, précédé de l’article anglais « The » avec une majuscule. Le contrôle de cet article a été limité au rapprochement de deux intitulés déjà attestés. Les deux autres tours avaient réussi.

Une vérification croisée des points 01 et 03 a montré que la mémoire pouvait intercepter une demande avant le contrôle de lecture seule de Dev. La protection est maintenant placée dans le traitement des propositions de mémoire, y compris au moment d’approuver une proposition issue d’une ancienne version. Un reçu déjà enregistré conserve la priorité.

### Recherche de version avec le 9B

Contrôle de la réponse visible, des références et de la version des requêtes dans un même fil, sans fiche locale, après correction de l’article anglais. Les questions portent sur le nom de la ligue, puis la ville sans répétition du numéro et enfin le changement explicite de version. Le scénario vérifie aussi l’absence de fenêtre d’autorisation. Les temps incluent le Web et la rédaction et excluent le chargement initial du modèle.

| Tour | Version | Terme attendu et retrouvé | Recherches | Sites lus | Page citée | Temps |
|---|---|---|---:|---:|---|---:|
| 1 | 3.25.0 | Settlers of Kalguur | 2 | 2 | poedb.tw | 10,66 s |
| 2 | 3.25.0 | Kingsmarch | 2 | 2 | poedb.tw | 5,44 s |
| 3 | 3.24.0 | Necropolis | 2 | 3 | www.pathofexile.com | 6,20 s |

Le journal `validationChat4.log` contient ce parcours réussi et le parcours avec fiches et contenu Web contrôlé. Dans ce même journal, le test sur le Web public avec fiche a renvoyé les trois noms avec leurs preuves, mais le troisième tour a signalé un problème de quota. Ce passage a donc été compté en échec. Le test n’a pas été assoupli. Des sites individuels ont refusé certaines lectures, les pages effectivement lues ont suffi dans le parcours sans fiche.

Le contre-essai public avec une fiche privée a réussi les trois tours sans alerte de quota dans `validationChat5.log`. Les temps de réponse ont été de 8,96 s, 5,41 s et 5,54 s. Deux requêtes contrôlées par tour, une preuve et le nom attendu à chaque fois. La vérification a porté sur les données de test et les requêtes observées au cours de cette exécution.

## Reproduire les essais complémentaires

Les journaux locaux sont sous `target/mesures-memoire`. Les quatre contrôles principaux sont consignés dans `validationSuite7.log`, `validationNode2.log`, `validationPython2.log` et `validationSources5.log`. Sur les 51 épreuves Rust ignorées par défaut, 20 ont réussi séparément au moins une fois et 31 n’ont pas été exécutées dans cette campagne. Chaque épreuve est comptée une seule fois, même lorsqu’un scénario a été relancé après correction. Elles ont été exécutées aux étapes pertinentes de la campagne. Les mesures de performance, les connecteurs et le premier diagnostic ont été effectués avant les derniers ajustements du chat.

| Journal (suffixe `.log`) | Tests Rust hors suite standard | Nombre |
|---|---|---:|
| `validationDev1` | `diagnostic_vis_et_faux_succes`, `import_wheel_locale_sans_python_global`, `formulaire_en_conteneur`, `boucle_reelle_echec_et_rectification`, `node_sur_disque`, `reprise_terminal_et_cache_cargo_isoles` | 6 |
| `validationDev2` | `dev_direct_sans_boucle`, `reprise_apres_environnement_bloque` avec l’interpréteur Python isolé et un générateur simulé | 2 |
| `validation3D1` | `liaison_blender`, `liaison_unreal` | 2 |
| `validationMemoire1`, `validationFlux` | `performance_memoire`, `flux_web_verifie_une_fois_chaque_paragraphe_stable` | 2 |
| `validationWebGM`, `validation9B1`, `validationPaliers` | `gm_web_public_version_et_arret_explique`, `gm_reel_9b_essai_et_comparaison_sans_changer_le_profil`, `diagnostic_paliers_9b` | 3 |
| `validationChat3`, `validationChat4` et `validationChat5` | `chat_version_memoire_hors_reseau`, `chat_version_memoire_reelle`, `chat_version_reelle`, `historique_sans_internet_9b` | 4 |
| `validationReparation2`, `validationReparation3` et `validationReparation4` | `reparation_paquet_et_retrait_isole` | 1 |

Le [guide de compilation](fabrication.md#tests-automatiques) contient les commandes de la suite standard, les prérequis, la fabrication et les options des diagnostics Windows. Pour reproduire les contrôles du chat dans PowerShell à la racine du dépôt avec le modèle 9B disponible, fermer la session normale d’Issou.AI pour libérer le moteur. Deux scénarios envoient des requêtes publiques sur Path of Exile. Les fiches de test restent locales.

```powershell
$env:CARGO_ENCODED_RUSTFLAGS = (('--remap-path-prefix=' + [IO.Path]::GetFullPath($HOME) + '=~/'), '-Ctarget-feature=+crt-static' -join [char]31)
cargo test --locked --offline --release -j 2 --lib -- --ignored --nocapture --test-threads=1 chat_version_memoire chat_version_reelle historique_sans_internet_9b
cargo test --locked --offline --release -j 2 --lib diagnostic_paliers_9b -- --ignored --nocapture --test-threads=1
```

Les diagnostics graphiques utilisent des profils distincts et produisent un fichier `resultat.json` sous `target/diagnostics`. Le code de sortie et le champ `ok` sont tous deux contrôlés. L’option `--offline` de Cargo ne désactive que le réseau de Cargo.

## Parcours vérifiés dans les fenêtres Windows

Les tests de disposition et de l’IDE ont été effectués sur la compilation intermédiaire. Les contrôles suivants concernent les parcours effectivement exercés, sur des profils d’essai.

| Parcours | Résultat observé |
|---|---|
| IDE et disposition | Onglets et brouillon, navigation, conflit de sauvegarde, terminal, échelles et références cliquables. Les agents de l’IDE sont simulés. Le rapport de cinq pages et ses 36 lignes de tableau ont été relus sur disque. |
| Mode GM | Activation et désactivation, neuf rubriques, profils séparés, choix de 262 144 jetons et restauration. La réponse réelle a utilisé une fenêtre de 8 192. La palette a pris au plus 4,10 ms au 95ᵉ percentile sur 30 ouvertures. |
| Débit du tableau GM | Cinq paires alternées de même longueur après chauffe, 150 jetons par réponse. Médianes de 40,67 jetons/s panneau fermé et 40,56 ouvert. Baisse de 0,26 % sous le seuil de 5 % du diagnostic. Ce résultat porte uniquement sur cette série. |
| Mémoire locale | Création, modification, comparaison de versions, restauration et navigation vers la fiche après réouverture du fil. |
| Fonctions | Réponse du 9B, interruption, rapport public Working avec quatre sources et trois fichiers, puis génération d’un projet Dev, ZIP, aperçu, lancement et tests Python. Les exports du rapport d’une page et du rapport de cinq pages ont été relus par `tests/test_rapports_diagnostic.py`. |

Le journal `validationUI2.log` distingue ces réussites du premier essai de rapport mixte. Ce dernier a conservé la quantité de sucre de la fiche et sa référence, mais a écarté la hauteur publique attendue. Trois fichiers partiels ont été émis et aucune autorisation n’a été demandée. Le champ `ok` du diagnostic a signalé l’échec malgré un code de sortie Windows de zéro.

L’essai mixte a été reproduit dans `validationUI3.log`. La page donnait deux valeurs successives et reprenait le sujet par un pronom dans la seconde phrase. Le vérificateur de mesures séparait le sujet de la valeur finale. Une règle permet maintenant de les rapprocher quand un seul sujet est nommé juste avant le changement, que le pronom concorde et que les unités sont cohérentes. Les régressions vérifient l’ancienne valeur, un objet voisin, un changement d’unité, des pronoms incompatibles, les phrases intercalées et une coupure d’extrait.

La première exécution de ce nouveau test a trouvé un cas supplémentaire. Si le sujet n’était présent que dans le titre et un autre extrait, l’unité partagée pouvait suffire à retenir la valeur. Le contrôle du sujet est désormais appliqué aux passages à plusieurs mesures avant d’examiner la portion portant chacune d’elles. Le test et le reste de la suite Rust passent après cette correction. Le diagnostic graphique `validationUI4.log` a été interrompu au démarrage pendant que le moteur était occupé dans une session normale.

Avec la dernière version, les deux essais graphiques ayant atteint la rédaction du rapport mixte ont conservé les deux valeurs et leurs références. Dans `validationUI5.log`, un autre passage a été écarté et l’état est resté partiel. Le test exige une réponse complète et a donc échoué. Les trois fichiers ont été relus séparément avec la fonction `verifier` et leur contenu concorde. Dans `validationUI6.log`, le parcours complet a réussi avec une fiche locale, quatre sources Web, les deux références cliquables et zéro demande d’autorisation. Le Markdown relu ne contient aucun chemin privé. Les trois documents concordent et le PDF fait une page. Les deux valeurs de contrôle sont les 120 grammes de la fiche de test et les 330 mètres de la source publique. Le statut complet n’est donc pas systématique en génération réelle.

Le diagnostic `validationPilote.log` a vérifié la disposition de l’installateur, dix scènes, le raccourci isolé et trois réponses du 9B. La simulation du premier démarrage depuis le programme d’installation a contrôlé l’empreinte extraite, les signaux Windows et la fermeture du processus. Le signal de disponibilité est arrivé après 16,91 s. Ce premier essai précède la dernière modification du contrôle des mesures.

Sur le parcours « Fonctions » de `validationUI6.log`, Working a réussi avec quatre sources et trois fichiers. Au moment du contrôle du projet Python, Windows a ensuite refusé la publication d’un fichier sans écrasement (erreur 5). Le contrôle est resté bloqué et l’application l’a signalé comme une limite de l’environnement. Cette exécution n’est pas comptée comme une réussite Dev.

Avec `validationUI7.log`, la vérification d’une réponse publique a conservé la date de pose de l’antenne mais a écarté la hauteur demandée. Working a signalé un rapport incomplet, et le scénario graphique s’est interrompu avant Dev. Pour contrôler Dev indépendamment des résultats Web, les deux essais de `validationDev2.log` ont vérifié le lancement direct dans le conteneur Python, le cas d’un programme erroné et la reprise après blocage avant et après publication du projet. Les deux tests ont réussi. L’origine exacte du refus d’accès Windows sur le premier essai reste indéterminée.

La dernière exécution complète `validationUI8.log` est passée en 132,1 s sur un nouveau profil, sans changer l’application ni les critères de test. Working a livré le rapport avec quatre sources et trois fichiers. Dev a produit le ZIP, ouvert l’aperçu, lancé le programme et validé les tests Python. La relecture indépendante des exports a confirmé le rapport d’une page avec quatre références et celui de cinq pages avec 36 lignes de tableau. Cette réussite n’efface pas les résultats partiels précédents.

Le pilote final `validationPilote2.log` a extrait exactement l’application `c8396580…` de la dernière compilation. Trois réponses valides avec le 9B local et un contexte confirmé de 8 192 jetons. Le relais d’ouverture a démarré le profil isolé en 17,86 s, puis le programme s’est fermé normalement. Le test de réparation `validationReparation4.log` a réussi sur ce même paquet. Les essais n’ont enregistré aucune nouvelle installation personnelle.

## Contrôles de livraison

Les trois écarts de livraison de l’audit ont été traités pour le candidat local.

1. Le paquet embarque la même application que celle contrôlée séparément. Après fermeture normale de l’ancienne session de développement, les deux exécutables de `target/release` ont été alignés sur ceux de `target/candidat` et leurs empreintes ont été comparées. Les copies intermédiaires sont conservées sous `target/validation-20261225`, dans `candidat-intermediaire`, `avant-lecture-seule`, `avant-mesure` et `avant-separation`.
2. La reconstruction utilise une copie isolée de 198 fichiers, dont les modules encore absents de l’index Git. Une nouvelle comparaison après compilation n’a trouvé aucune différence avec les sources de travail. Un transfert limité aux fichiers suivis par Git resterait incomplet.
3. La fabrication du paquet exige un dossier candidat et protège l’ancien ensemble. Les tests Python couvrent les refus et la promotion. Le README inclut désormais les suites GM, mémoire et sources.

## Candidat de livraison

| Fichier sous `target/candidat` | Taille | SHA-256 |
|---|---:|---|
| `IssouInstallV0.2.0.exe` | 77 503 488 octets | `68da88b43f9446f8051451a9f83370a43cdd396cdab358543bdd607d32de2568` |
| `IssouAIV0.2.0[BETA].exe` | 19 459 072 octets | `c8396580a8944fb8994384e3ba091157f89fd0e86c5ff8711b9554026980fe92` |
| `SHA256SUMS.txt` | 346 octets | `06204a8398331868e3fbfa93b209464a32323abff56b70b22af9be2344cbdb74` |

La première compilation de l’installateur a été interrompue. La reprise a vérifié les 198 fichiers du manifeste avant de relancer la fabrication hors ligne. Une compilation intermédiaire a été écartée, car le contrôle de correspondance des sources a détecté la modification de la vérification des mesures pendant la fabrication. Les 193 entrées de l’inventaire et le ZIP embarqué sont vérifiés. Les octets de l’application intégrée à l’installateur sont identiques à ceux de l’exécutable de test. Les six ressources JavaScript et CSS du chat, de la mémoire et de GM correspondent aux fichiers de travail. L’ancien candidat a été conservé sous `target/validation-20261225/candidat-avant`.

**Périmètre de livraison.** Cette édition locale n’a pas été publiée. L’installateur n’est pas signé. La version publique, le dossier `dist` et les installations personnelles n’ont pas été remplacés. Le rapport du mode GM ne remplace pas les contrôles C41 à C44 du dépôt. La promotion reste soumise aux essais sur Windows propre et sur le poste cible, notamment avec le 27B sans emprunt de poids, la Radeon RX 7900 XT, la réparation et la relance hors ligne.
