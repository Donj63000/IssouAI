# Validation de la mémoire permanente

Essais Windows du 25 décembre 2026 dans des profils jetables, séparés de l’installation et des conversations personnelles. Le matériel utilisé pour les essais de génération est une GeForce RTX 4060 Laptop GPU en Vulkan avec Qwen 3.5 9B. Les mesures de recherche ci-dessous excluent le modèle et Internet. Les temps de rédaction sont mesurés séparément.

## Recherche dans les documents

Les deux séries utilisent le même protocole du [banc de mesure](../src/knowledge/benchmark.rs). Chaque fichier synthétique fait 10 486 octets. Les requêtes alternent des produits, des lots et des formulations différentes sur un corpus déterministe. Après cinq chauffes, 100 requêtes sont chronométrées par taille. Le 95ᵉ percentile est la 95ᵉ durée dans les 100 valeurs triées.

| Fiches | Index initial et première recherche | Médiane sur index prêt | 95ᵉ percentile | Maximum | Requêtes en 500 ms ou moins |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 100 | 115 ms | 2,42 ms | 3,26 ms | 7,50 ms | 100 / 100 |
| 1 000 | 914 ms | 2,50 ms | 3,93 ms | 4,21 ms | 100 / 100 |
| 10 000 | 9,19 s | 3,68 ms | 6,09 ms | 7,90 ms | 100 / 100 |

Pour 104 860 000 octets de texte, le stockage interne atteint 160 624 712 octets et le profil complet 265 525 672 octets. Le compteur de lectures du processus augmente de 295 215 810 octets pendant la construction. Le pic de mémoire résidente de ce processus est de 33 468 416 octets. Ces chiffres incluent le catalogue et les révisions initiales, et excluent le serveur du modèle.

La première série à 10 000 fiches donnait 15,18 s de construction et un 95ᵉ percentile de 11,35 ms. La seconde intègre notamment une limite adaptée à la demande, le remplacement transactionnel de la révision indexée et l’annulation par passage. Les deux séries respectent le seuil. La charge du PC et les caches ont pu varier entre les passages. On ne peut pas attribuer toute la différence à un seul changement.

- Après une modification dans Windows, une seule fiche a été réindexée en 61 ms, recherche comprise. Le renommage a réindexé une fiche en 50 ms, le retrait a pris 50 ms.
- L’ajout de 2 000 fiches très proches hors de la sélection n’a modifié ni les quatre passages autorisés ni leur ordre.
- Le passage central d’un fichier de 2 000 000 octets a été retrouvé en 360 ms, mise à jour comprise. La reconstruction du seul index sur les 12 004 fiches restantes a pris 14,39 s et conservé les références.
- L’annulation après un lot de 64 fiches sur 80 a laissé les 16 restantes à la reprise. Un index illisible peut être mis à l’écart et reconstruit en conservant le catalogue. Une indexation interrompue ne publie pas une demi-révision.

## Exactitude et contrôle des accès

Le [corpus annoté](../src/knowledge/precision.rs) donne **50 passages attendus sur 50 dans les cinq premiers**, avec contrôle de la fiche, des lignes et du texte. Le seuil était de 45. Les 20 cas d’absence de preuve, 20 couples produit et version et 10 conflits contrôlés passent. Ce corpus est synthétique. Le résultat ne prédit pas la qualité de toutes les réponses du modèle.

Les premiers essais ont détecté une confusion entre Windows et un autre produit pour une même version, des conflits de révision injustifiés après un remplacement NTFS et un saut de ligne à la suite d’un rejet de phrase. Les corrections portent sur la normalisation des noms, l’identité et le contenu du fichier, puis sur l’affichage du texte vérifié. Les tests incluent aussi les cas suivants.

- Dépôt depuis Windows, droits plus restrictifs après déplacement ou restauration, parent désactivé, projet et choix du fil, révocation pendant une réponse, annulation et refus des liens physiques.
- Import natif de 2 Mo en tranches, caractères Unicode, morceau manquant ou rejoué, comparaison d’éditions, enregistrement sur une révision périmée, coupures pendant la sauvegarde et le nettoyage.
- Création et modification depuis le chat, absence d’écriture sur une simple déclaration, validation ajustée, double validation, abandon et restauration. La base du fil ne conserve pas les deux copies complètes d’une proposition en attente.
- Citation de la révision originale après redémarrage, purge et homonyme, recherche privée avec Web actif, liste vide, cloisonnement de deux listes et détection des années ou des termes privés dans les reformulations.
- Les 42 combinaisons de trois modes, deux profils de modèle et sept fenêtres de contexte sont vérifiées par simulation. Le contrôle automatique des contradictions porte sur les cas reconnus, notamment les valeurs et unités associées à la même référence. Une vérification humaine reste utile pour les procédures ambiguës.

## Coût d’une réponse

L’ancienne application et son code Web ont servi de référence avant intégration. Avec le raisonnement activé, trois demandes de longueur différente ont donné leur premier texte en 12,37 s, 24,02 s et 23,95 s. Leurs durées totales étaient de 13,19 s, 39,23 s et 27,66 s. Ces questions ne sont pas directement comparables à la mesure courte ci-dessous.

Le [test apparié](../src/knowledge/qualification.rs) utilise ensuite le même modèle chaud à 8 192 jetons, un fil neuf par essai, la même conversion demandée sans raisonnement ni Web, une chauffe et cinq séries d’ordre alterné. Après correction du sens de la conversion, des abréviations et du rattachement d’une valeur à sa preuve, les vingt réponses contiennent le bon chiffre et la bonne unité, avec renvoi local pour les cinq réponses documentées. Un seul appel au modèle par réponse, aucun pour choisir les fiches.

| Scénario | Médiane du premier texte |
| --- | ---: |
| Mémoire désactivée | 76 ms |
| Dossier vide | 72 ms |
| Aucune correspondance | 77 ms |
| Fiche pertinente, réponse contrôlée et citée | 896 ms |

Le supplément sans résultat est de 1 ms sur cet essai. Avec une fiche, la première émission attend la vérification du texte et des droits. Les temps rapportés concernent une phrase courte sur serveur chaud, sans chargement du modèle. La version antérieure du contrôle avait rejeté une réponse en unités abrégées. Un autre passage sans fiche a montré qu’il fallait présenter le facteur calculé dans le sens demandé.

## Taille de contexte réellement obtenue

La fenêtre de 32 768 jetons a été confirmée par le moteur. Il a retrouvé le numéro de version au milieu d’une entrée de 17 048 jetons en 20,73 s, avec un préfixe supplémentaire malgré la consigne de format strict. Après cette entrée, les premiers textes des trois questions courtes sont arrivés en 172, 135 et 136 ms. Le pic de RAM mesuré du serveur a atteint 6 074 Mio et le maximum de VRAM dédiée échantillonnée 6 009 Mio.

Au palier demandé de 65 536, la mémoire libre ne permettait plus d’agrandir la fenêtre. Le moteur a conservé 32 768 sans redémarrage et a traité une seconde entrée de 17 033 jetons. L’essai réel s’arrête au premier repli. **262 144 est le plafond réglable et testé par simulation.** Les fenêtres supérieures et le profil 27B n’ont pas été qualifiés physiquement dans cette série. Les [essais Web précédents](validation-recherche-web.md) restent distincts de cette mesure.

## Interface, historique et rapports

Le diagnostic graphique en profil isolé a créé et modifié une recette Markdown de 120 à 150 g de sucre, comparé les deux versions puis restauré celle à 120 g. La réponse du 9B a repris la quantité restaurée. Un clic sur **[M1]** a ouvert la référence locale. La sélection des dossiers du fil a été retrouvée après réouverture.

Le diagnostic général a vérifié les trois modes, la taille et les échelles de l’interface, la reprise des conversations, l’annulation de la génération, un rapport Web et le parcours Dev avec archive ZIP, aperçu, lancement et tests Python. Le vérificateur de rapports a contrôlé les deux triplets Markdown, HTML et PDF produits sur disque.

Une seconde demande en Working a combiné la fiche privée de recette et des données publiques sur Paris. Le rapport final contient la quantité locale de 120 g avec **[M1]**, la hauteur de 330 m avec une référence Web et un panneau de quatre sources Internet. Le diagnostic a terminé en 42,13 s, sans fenêtre d’autorisation de mots-clés. La lecture des trois exports a confirmé les deux origines, y compris dans le PDF d’une page. Un essai avec le quota Internet épuisé a conservé le fait local en signalant la limite pour les données publiques. Le résultat dépend de la disponibilité du moteur de recherche et des sites.

Les diagnostics n’ont ni remplacé l’installation ni utilisé les conversations de travail de l’utilisateur. Le test de conservation à la désinstallation porte sur les contrôles de chemins et les fichiers d’un profil d’essai, sans désinstaller le logiciel de cette machine.

## Passage d’une fiche à un projet Dev

Un test supplémentaire enregistre une consultation privée puis demande un convertisseur de températures dans le même fil. Le modèle de rédaction est simulé pour inspecter les messages reçus. Le test vérifie l’absence du marqueur privé et de la quantité associée, la base de projet vide, l’absence de requête Internet et les fichiers réellement publiés dans le profil temporaire. Chaque fichier est comparé à son entrée relue et décompressée dans le ZIP. Les tests de sélection de projet, de reprise de projet et le diagnostic Python complètent cet essai.

## Version précise et relances

Le scénario utilise deux fiches temporaires avec un nom de personnage et des budgets fictifs. La liste publique autorise le nom du jeu et deux versions. Un contrôle avant chaque appel vérifie la version exacte, les marqueurs privés et les indices locaux. Un événement de demande d’autorisation fait échouer le test. Le contrôle final exige la réponse dans le flux et dans le texte enregistré, avec une référence publique à la fois présente, porteuse du nom et associée à la version visée.

Le premier problème observé concernait une page où le titre de la mise à jour et la description de la ville se trouvaient dans des passages distincts. Le modèle avait trouvé le nom, puis la vérification l’avait écarté. L’extraction conserve maintenant le libellé de version reconnu avant le classement des passages proches et interrompt son utilisation à la rencontre d’une autre version. Des tests couvrent les menus, les variantes suffixées et les titres de mises à jour successives.

Un second essai a montré que lorsque le modèle incluait « Challenge League » dans le nom propre, le contrôle attendait une nouvelle mention du type à côté. Il accepte désormais le libellé complet attesté pour la ligue. Les tests refusent la substitution d’un nom plus long, une sous-chaîne et une ville présentée à sa place.

**Rejeu reproductible du fil sans réseau.** Avec le 9B réel, deux fiches temporaires et des extraits de test fixes, les trois réponses sont arrivées dans l’ordre avec un renvoi vérifié et sans fenêtre de permission. Durées par tour de 8,26 s, 3,97 s et 3,58 s, hors chargement du modèle. Les onze requêtes ont été interceptées avant le réseau. Ce scénario vérifie la continuité du fil et le contrôle des sources. Les temps d’accès aux sites n’y sont pas mesurés.

**Recherches réelles avec Exa.** Chaque ligne suivante correspond à un tour effectivement réussi. Les tours 1 et 3 viennent du même essai avant la correction des intertitres. Le tour 2 a été rejoué après correction avec le sujet de la première question rétabli dans le fil, sans lui fournir de réponse prédéfinie.

| Question | Fait obtenu avec un renvoi vérifié | Requêtes contrôlées | Sources retenues | Recherche et lecture | Total du tour |
| --- | --- | ---: | ---: | ---: | ---: |
| Ligue de Path of Exile 3.25.0 | Settlers of Kalguur | 2 | 5 | 3,90 s | 15,32 s |
| Ville de cette ligue, sans répéter la version | Kingsmarch | 2 | 3 | 4,22 s | 14,92 s |
| Ligue de Path of Exile 3.24.0 | Necropolis | 2 | 5 | 2,85 s | 8,32 s |

Le compteur de sources inclut les extraits du fournisseur et les lectures directes. Les requêtes contrôlées ne contenaient aucun des marqueurs privés surveillés. Les essais suivants ont rencontré le quota gratuit dès la première question, y compris après plusieurs minutes de pause. Le dernier essai n’a obtenu aucune page et a échoué au contrôle de la réponse publique. **La série en ligne complète sur la dernière révision reste à confirmer** quand le service redevient disponible.

## Bilan technique

- Le dernier diagnostic graphique de la mémoire a réussi sur `target/release/IssouAI.exe` (18 116 608 octets, SHA-256 `F8AFBB81B5893082BA23B5259D626129DDDBDC24D3305DE7ACCF832672712925`). L’installation existante est restée en place.
- 275 tests Rust réussis en version optimisée, puis deux tests supplémentaires pour le projet Dev et le nom complet. La suite finale donne 277 réussites, zéro échec et 46 scénarios exclus par défaut. Pour ce dernier passage, seul le paquet IssouAI était compilé sans optimisation dans le profil release. L’application livrée est compilée en release optimisée.
- 69 tests JavaScript réussis. Vérification du format Rust des fichiers retouchés, de la syntaxe des diagnostics et des différences Git.
- Les essais isolés sur l’index, le modèle, le contexte et les recherches sont détaillés ci-dessus. Les 46 scénarios spécialisés n’ont pas tous été exécutés. Aucun résultat de fenêtre simulée n’est compté comme une mesure de capacité matérielle.

## Reproduire les essais

Les tests utilisant un modèle réel, un grand jeu de données ou un accès Internet sont séparés de la suite ordinaire. Les lancer un par un sous Windows dans le dépôt configuré pour le 9B. Le test avec Exa dépend de son quota. Les profils de diagnostic sont sous `target/diagnostics/app-*`.

```powershell
cargo test --locked --offline --release -j 2 --lib -- --test-threads=1
node --test ui/chat/activity.test.js ui/chat/dev.test.js ui/chat/memory.test.js ui/chat/preferences.test.js ui/chat/sources.test.js
cargo test --locked --offline --release --lib performance_memoire -- --ignored --nocapture --test-threads=1
cargo test --locked --offline --release --lib cout_memoire_9b -- --ignored --nocapture --test-threads=1
cargo test --locked --offline --release --lib qualification_fenetres_9b -- --ignored --nocapture --test-threads=1
cargo test --locked --offline --release --lib chat_version_memoire_hors_reseau -- --ignored --nocapture --test-threads=1
cargo test --locked --offline --release --lib chat_version_memoire_reelle -- --ignored --nocapture --test-threads=1
cargo build --locked --offline --release -j 2 --bin IssouAI
.\target\release\IssouAI.exe --diagnostic-ui --essai-fonctions
.\target\release\IssouAI.exe --diagnostic-ui --essai-memoire
.\target\release\IssouAI.exe --diagnostic-ui --essai-rapport-memoire
```

L’option `--offline` de Cargo concerne les dépendances de compilation. Le scénario réel et les diagnostics avec rapport Web emploient Internet. Le script `py -3 -B -X utf8 tests/test_rapports_diagnostic.py <répertoire du diagnostic>` relit les fichiers produits. Les changements externes ont été exercés par des écritures, renommages et suppressions via le système de fichiers Windows. L’édition dans le Bloc-notes et le geste de glisser-déposer depuis l’Explorateur n’ont pas été reproduits manuellement.
