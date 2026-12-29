# Qualification du mode Debug / GM

Le [guide du mode GM](mode-gm.md) donne les parcours de l’utilisateur. Cette page distingue les résultats sur Windows, les contrôles avec données simulées et les points restant à qualifier.

## Conditions des essais

Les tests ont utilisé des profils temporaires séparés des données de l’utilisateur. Le dossier de modèles du projet contenait **Qwen 3.5 9B Q4_K_M**, avec un fichier de 5 680 522 464 octets. L’énumération Vulkan a reconnu une AMD Radeon 780M et une NVIDIA GeForce RTX 4060 Laptop GPU. Le moteur a utilisé la seconde en mode automatique. Les essais du laboratoire ont obtenu une fenêtre confirmée de **8 192 jetons**.

Le **27B** était absent de ce dossier. La validation des profils, des bornes et de leur séparation couvre ce modèle. Son débit, sa mémoire disponible, la capacité maximale réelle et son démarrage devront être mesurés sur le poste qui possède les poids. Le parcours **Profils et essais → Vérifier mon 27B** est prévu à cet effet. Un palier de **262 144 jetons** sélectionné et relu dans l’interface ne démontre pas qu’il tient en mémoire.

## Ce qui a été contrôlé par lot

| Lot | Vérification | Point d’observation |
| --- | --- | --- |
| 1 · Activation | Anciennes préférences, redémarrage du stockage, échec d’écriture, refus à l’arrêt et annulation ciblée | Réponse du pont, lecture de la base et maintien de la tâche de chat |
| 2 · Navigation | Neuf rubriques, zoom 100 à 200 %, brouillon préservé dans les trois modes | Captures WebView2 et contrôles du contenu visible |
| 3 · Commandes | Registre de 36 commandes internes, recherche avec accents, navigation clavier, doublon et requête inconnue | Résultat par identifiant et séquence, aucun interpréteur de commandes |
| 4 · Mesures | Démarrage, processus du moteur, mémoire, débit, valeurs manquantes, reprise après rechargement | Relevés Windows et compteurs transmis par le serveur |
| 5 · Moteur | Validation des options Vulkan et CPU, réglage de rédaction, variante de sous-lot | Paramètres relus et processus observé |
| 6 · Jetons | Contextes automatiques et manuels, plafonds par mode et réflexion, limites des passes | Tests des deux tailles de modèle, essai réel du 9B et réouverture du panneau |
| 7 · Profils | Création, nom en double, renommage, duplication, retrait, sélection, historique, copie de secours, JSON invalide ou privé | Transactions SQLite, refus d’une révision périmée, relecture après réouverture |
| 8 · Laboratoire | Deux comparaisons de cinq paires, absence de recommandation en cas de qualité ou de mesure insuffisante | Réponses réelles, médianes, vérification de la configuration de départ |
| 9 · Réponses | Même tour depuis le chat, le panneau et la palette. Ancien message et dossier privé | Identifiants du fil et du tour, compteurs, absence de nouvelle génération |
| 10 · Internet | Limites personnalisées, profondeur, versions, quota, absence de validation de mots-clés | Scénarios déterministes et résultats en ligne consignés séparément |
| 11 · Mémoire | Simulation d’une demande d’écriture, accès retiré, révision remplacée puis purgée, reconstruction et annulation | Catalogue jetable et comptage des accès sans divulgation des textes |
| 12 · Outils | Reprise d’export, édition concurrente, vérification de révision Dev sans rejouer un journal et inspection de sessions 3D | Fichiers et projet de test, connecteurs simulés, éditeurs fermés |
| 13 · Maintenance | Limitation du journal, rapport filtré, programme en développement, archive Python et poids du modèle | Copies temporaires, corruption simulée et vérifications des fichiers réels |
| 14 · Réception | Suite optimisée, contrôles JavaScript, démarrage du binaire et essais spécialisés | Résultats ci-dessous et fichiers locaux sous `target` |

## Réglages et résultats du laboratoire

Les demandes alternent l’ordre des profils, avec chauffe exclue. Les cinq exercices sont identiques pour les deux variantes. Une réponse française, une opération avec unité, une donnée JSON, une recherche dans 144 fiches et une contradiction entre deux documents sont vérifiées. Les consignes de format des deux dernières épreuves ont été précisées après le premier passage. La validation exige toujours la valeur exacte, y compris les crochets de la citation.

| Comparaison 9B | Exercices exacts | Durées médianes hors chargement | Débits médians | Décision |
| --- | --- | --- | --- | --- |
| Top K de 32 à 42 | 5/5 et 5/5 | 355 et 386 ms | 38,71 et 38,47 jetons/s | Garder la référence |
| Sous-lot de 128 à 256 | 5/5 et 5/5 | 416 et 476 ms | 38,50 et 37,94 jetons/s | Garder la référence |

Aucune troncature sur ces vingt réponses. Le premier essai a donné trois paires favorables, le second deux. La variabilité et les différences de quantités de jetons empêchent d’attribuer un gain aux variantes. L’état complet des caches est inconnu. D’autres travaux de compilation et de qualification ont pu solliciter la machine. Ces chiffres décrivent la session de contrôle et ne prédisent pas le débit en usage quotidien.

## Mémoire permanente

Le profil synthétique de 10 000 fiches comporte 104 860 000 octets de texte. Après cinq chauffes, le test chronomètre 100 questions par taille de bibliothèque. Le 95ᵉ percentile désigne la 95ᵉ durée dans les 100 valeurs triées.

| Fiches | Index initial et première question | Médiane sur index prêt | 95ᵉ percentile | Maximum | Recherches en moins de 500 ms |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 100 | 182 ms | 2,81 ms | 3,66 ms | 4,78 ms | 100/100 |
| 1 000 | 1,25 s | 3,34 ms | 4,49 ms | 4,86 ms | 100/100 |
| 10 000 | 12,20 s | 4,12 ms | 6,92 ms | 7,77 ms | 100/100 |

Le passage annoté apparaît dans les cinq premiers pour **50 questions sur 50**. Les essais couvrent également 20 absences de preuve, 20 contrôles de version et 10 conflits. Les 2 000 fiches hors sélection laissent les quatre références inchangées. Le changement de contenu et le renommage ne réindexent chacun qu’une seule fiche. La reconstruction du banc sur 12 004 fiches a pris 11,69 s. Le test de remplacement par la commande GM utilise séparément un catalogue plus petit.

## Corrections issues des essais

- La référence initiale recevait une nouvelle date à chaque lecture avant le premier enregistrement. La base conserve désormais cette date dès la première lecture du profil. Le test compare aussi la date et la révision après les essais.
- Le contrôle d’une ancienne référence avait été demandé avant la mise à jour du catalogue. Le test attend désormais le même cycle d’indexation que le gestionnaire. En cas d’index périmé ou de catalogue occupé, le diagnostic indique que l’accès est inconnu et ne déclenche aucune écriture de sa propre initiative.
- Une erreur de connexion mentionnant un quota possible ne suffit plus à afficher un quota épuisé. Le diagnostic utilise le motif effectivement reçu.
- L’écran d’accueil du GM au repos présente les ressources du PC et l’accès au préchauffage. Les consommations propres au serveur apparaissent une fois celui-ci chargé.

## Application Windows et reproductibilité

Le binaire local optimisé `target/release/IssouAI.exe` pèse 19 010 560 octets. Son empreinte SHA-256 est `3AB50AB63D36835A6C88CE1291BC9C532EDA326D03335B2EE0CD69A3614DDE51`. Les fichiers temporaires sous `target` peuvent disparaître lors d’un nettoyage du projet. Les captures du [tableau chargé](apercus/gm-charge.png), de la [comparaison](apercus/gm-comparaison.png) et de [l’inspection du message](apercus/gm-reponse.png) sont conservées dans la documentation.

- **Laboratoire réel** · L’essai Windows a duré 245,43 s, contrôles des poids et de l’archive Python compris. La modification de rédaction conserve le processus de référence. Le changement de sous-lot entraîne un autre processus. L’arrêt en cours de rédaction, le rechargement puis la libération sont vérifiés. Les réglages, la référence et l’historique sont identiques au départ et à l’arrivée.
- **Centre GM** · Le profil `app-edb7cefa547b3e6519d940aa` a réussi le parcours natif avec un appel au 9B. La palette a donné 3,90 ms au 95ᵉ percentile sur 30 ouvertures à chaud, filtre et calcul de mise en page inclus. La mesure concerne le traitement de l’interface et ne mesure pas l’affichage physique de l’écran.
- **Éditeur Dev** · Le profil `app-0808d1a0ea318b310a63af3e` a vérifié la lecture, le terminal isolé, le conflit de révision, le correctif, les onglets et le brouillon. La partie d’animation des agents est simulée.
- **Préférences ordinaires** · Le profil `app-ce931a947ac59617c869e934` a vérifié les trois modes, les consignes, les états d’activité, les sources et les exports. Le comparateur Python a retrouvé 5 pages, 36 lignes de tableau et 3 097 caractères dans le document de contrôle.
- **Coût du tableau de bord** · Profil `app-1d94900c81e1865dd374e662`. Une chauffe puis cinq paires de demandes dans des fils neufs, en alternant l’ordre d’ouverture. Les dix réponses ont la séquence de nombres attendue et 150 jetons chacune. La médiane du serveur passe de **40,84 à 39,79 jetons/s** avec le panneau ouvert, soit une baisse mesurée de **2,57 %** pour un objectif inférieur à 5 %. Les 22 relevés ont couvert notamment le GPU et la VRAM du moteur. Ce résultat porte sur un seul poste et une série courte, avec le mode GM activé dans les deux cas.
- **Mémoire et accès** · Le profil `app-65165393d70617592e651c8e` a vérifié la création d’une fiche, sa modification, sa restauration, le lien cliquable depuis la réponse du 9B et le retour à la sélection du fil après réouverture.
- **Internet depuis le GM** · La question publique intégrée sur Path of Exile 2 en version 0.3.0 a produit quatre pages lues, de quatre domaines différents, en 2 933 ms pour une requête. Une lecture supplémentaire a échoué sur un nom d’hôte inconnu. Aucune fenêtre d’autorisation de mots-clés n’a été ouverte. Ce test contrôle la collecte et son diagnostic, sans génération d’une réponse.
- **Suites automatisées** · En version optimisée, 305 tests Rust ont réussi, aucun échec. Les 48 épreuves marquées pour lancement explicite sont exclues par défaut. Les essais spécialisés décrits ici ont été exécutés séparément. Les six groupes de tests JavaScript comptent 78 réussites. Les contrôles de mise en page supplémentaires sous Chromium ont utilisé un pont simulé sur 45 couples de tailles et de rubriques.
- **Rapport mixte** · Le profil `app-b0de54c3eb6c11da6e687ffb` a terminé en 28,67 s avec une fiche et quatre sources Web. Les valeurs 120 g et 330 m ont chacune leur référence. Aucune autorisation de mots-clés. Le comparateur Python a relu 989 caractères et quatre références Web dans les trois formats, avec une page PDF.
- **Parcours général** · Le profil `app-ed7dc4f263b54e9b71e82da3` a validé le 9B avec diffusion progressive et annulation, le rapport Working avec quatre sources et trois fichiers, puis un programme Dev, son ZIP, son aperçu, son exécution et ses tests Python. La relecture externe a confirmé le document de référence sur cinq pages et le rapport Web de 1 017 caractères sur une page, avec quatre références.
## Suivi de version avec mémoire et Internet

Les trois tours d’un même fil ont réussi sur extraits synthétiques puis avec le 9B et le fournisseur de recherche en ligne. Le banc vérifie le fait attendu, la preuve, la version de la fiche consultée et les termes publics autorisés. Les deux fiches temporaires contiennent aussi des marqueurs privés. Les résultats Web incluent les extraits disponibles en l’absence de lecture intégrale.

| Demande en ligne | Version de la fiche | Requêtes contrôlées | Résultats Web | Durée du tour | Fait et preuve |
| --- | --- | ---: | ---: | ---: | --- |
| Ligue de Path of Exile 3.25.0 | 3.25.0 | 2 | 5 | 13,84 s | Validés |
| Ville de cette ligue, sans répéter la version | 3.25.0 | 2 | 3 | 8,08 s | Validés |
| Autre ligue, version 3.24.0 explicitement demandée | 3.24.0 | 2 | 5 | 8,31 s | Validés |

Les résultats réseau peuvent changer en fonction du quota et des pages accessibles. Les fichiers de mesure de cette session sont sous `target/mesures-memoire`, notamment `gmPoE.log`, `gmPublic.log`, `gmReal2.log`, `gmPerfMem.log` et `gmSuite2.log`.

## Reproduire les essais

Depuis la racine du projet, reprends les options de compilation Windows du [guide de compilation](fabrication.md#tests-automatiques). Utilise un seul moteur à la fois. Les profils de test et les fichiers synthétiques restent séparés de l’installation personnelle. Le contrôle Internet et les scénarios en ligne consomment du quota chez le fournisseur de recherche.

```powershell
cargo test --locked --offline --release -j 2 --lib -- --test-threads=1
node --test ui/chat/activity.test.js ui/chat/dev.test.js ui/chat/preferences.test.js ui/chat/memory.test.js ui/chat/sources.test.js ui/chat/gm.test.js
cargo test --locked --offline --release -j 2 --lib gm_reel_9b -- --ignored --nocapture --test-threads=1
cargo test --locked --offline --release -j 2 --lib gm_web_public_version -- --ignored --nocapture --test-threads=1
cargo test --locked --offline --release -j 2 --lib performance_memoire -- --ignored --nocapture --test-threads=1
cargo test --locked --offline --release -j 2 --lib chat_version_memoire -- --ignored --nocapture --test-threads=1
cargo build --locked --offline --release -j 2 --bin IssouAI
$application = (Get-Item -LiteralPath 'target/release/IssouAI.exe').FullName
foreach ($parcours in 'gm','debit-gm','ide','memoire','rapport-memoire','fonctions') {
    Start-Process -FilePath $application -ArgumentList '--diagnostic-ui',"--essai-$parcours" -WindowStyle Hidden -Wait
}
```

Lire `resultat.json` dans chaque dossier sous `target/diagnostics`. Le code de sortie seul ne suffit pas. Pour les rapports, utiliser `py -3 -B tests/test_rapports_diagnostic.py` suivi du chemin complet du dossier de diagnostic.

## Limites de la validation

Le mode GM est une interface locale d’administration d’Issou.AI. Il ne donne aucun privilège Windows supplémentaire. Les confirmations natives de récupération et de maintenance restent réservées à une intervention choisie. Les essais ont utilisé des données jetables pour les échecs d’écriture et de récupération. Aucun poids personnel n’a été remplacé, aucune réparation de l’installation existante n’a été déclenchée et aucune opération de production n’a été exécutée dans Blender ou Unreal. Les dialogues natifs d’import et d’export n’ont pas été pilotés de bout en bout. Le format, les exclusions de données, l’aperçu et les cas invalides sont vérifiés séparément.

L’application locale a été compilée et testée. L’installateur, le déploiement sur un autre PC et la publication du dépôt sont hors de cette livraison.
