# Issou.AI · Audit du code du 25 décembre 2026

**Décision conseillée — différer la diffusion des nouveautés.** Le risque principal concerne les actions exécutées avec une autorisation légitime mais sur une mauvaise cible. Dans des essais sur données fictives, Issou.AI a modifié la fiche d’Alice à la place de celle de Bruno, écrit un montant erroné et dupliqué un ajout lors d’une reprise. Le contrôle des références Web a aussi laissé passer des chiffres inversés.

Pour travailler pendant les corrections, conserver le profil 27B qui fonctionne déjà, privilégier **Lecture seule** ou la **validation des modifications** sur les dossiers importants et utiliser une copie pour les essais Dev qui doivent laisser les originaux intacts. Ces précautions concernent les écritures. La recherche de mots-clés Web peut rester automatique.

## Périmètre et méthode

État du dossier Windows sur la branche `main`, base Git `7280c6f`, avant ajout du rapport. Les **37 fichiers suivis modifiés** et **55 fichiers non suivis** font partie de l’examen. Parmi ces derniers, 39 sont dans `src`, 7 dans `ui` et 9 dans `docs`. Une revue limitée à la différence Git aurait exclu des modules essentiels.

| Inventaire | Fichiers | Lignes |
|---|---:|---:|
| Rust, script de compilation inclus | 112 | 48 838 |
| Python, intégrations et tests compris | 27 | 4 670 |
| JavaScript | 18 | 7 173 |
| HTML, CSS et PowerShell | 12 | 1 390 |
| **Total des extensions comptées** | **169** | **62 071** |

La revue suit les parcours du chat, de la mémoire, de la recherche et des exports, puis ceux du mode GM, du moteur, de SQLite, de Dev, des connecteurs et de la distribution. Le comptage inclut les tests et exemples. Il ne mesure pas une couverture ligne par ligne. Le code tiers, les poids des modèles et l’infrastructure des fournisseurs externes sont hors de ce périmètre.

- **P1** — risque d’écriture incorrecte, de validation trompeuse ou de réponse fausse sur une fonction centrale. À traiter avant diffusion de la fonction.
- **P2** — parcours bloqué ou résultat dégradé dans des conditions identifiées. À traiter avant de qualifier le parcours concerné.
- **P3** — performance, diagnostic ou maintenance.
- **Reproduit** signifie que la condition décrite a été observée sur les composants précisés, avec des données de test. **Lecture du code** désigne un enchaînement identifié sans essai complet. **Simulation** indique des valeurs ou une interruption injectées pour exercer le code réel.

## P1 · Intégrité et fiabilité

### 01 · Écriture de la mémoire sur une cible ou une valeur incorrecte

**Reproduit sur disque.** Dans un dossier de test avec écriture automatique, le gestionnaire a enregistré les trois changements ci-dessous avec le statut `applied`. Chaque scénario part d’une seule fiche `Jeux/Alice.md`.

| Contenu initial | Consigne | Valeur relue |
|---|---|---|
| `Budget : 1 200 €` | `Mets à jour Jeux/Alice.md : Budget = 35` | **`Budget : 35 200 €`** |
| `Taille : 200 mm` | `Mets à jour Jeux/Alice.md : Taille = 2 m` | **`Taille : 2 mm`** |
| `Budget : 25 €` | `Mets le budget de Bruno à 35` | **`Budget : 35 €` dans Alice.md** |

Le [remplacement du champ](../src/knowledge/writing.rs#L95) s’arrête au premier espace du nombre et accepte une unité qui commence par le suffixe demandé. La [recherche de la cible](../src/knowledge/writing.rs#L189) perd le qualificatif après « de ». Une seule correspondance sur « budget » suffit ensuite.

**Correction et contrôle.** Conserver l’entité demandée, lire la valeur complète, vérifier l’unité entière et refuser les cas ambigus avant de construire la proposition. Rejouer les trois entrées via `Library::prepare` en modes automatique et avec validation. Ajouter les variantes avec espace insécable, décimales françaises et deux fiches homonymes. Vérifier la révision relue et l’absence de changement sur toute autre fiche.

### 02 · Une reprise Working peut répéter une écriture déjà terminée

**Reproduit avec interruption simulée.** Une fiche contient « Début ». La demande `Ajoute Jeux/Alice.md : Mon ajout` enregistre une ligne. J’ai rouvert la base avant la finalisation du tour, restauré le point de reprise et rappelé la préparation. La fiche contenait ensuite **deux lignes « Mon ajout »**.

La [reprise](../src/app.rs#L92) crée un nouveau tour. Le [reçu de l’écriture](../src/knowledge/writing.rs#L325) utilise son identifiant, qui change alors que l’opération reste la même. La [déduplication du stockage](../src/knowledge/store/commands.rs#L123) ne retrouve donc pas la première opération.

**Correction et contrôle.** Enregistrer l’identité de l’opération et la révision visée avant l’écriture. Consulter le reçu avant de recomposer le contenu. Simuler des coupures avant et après validation, puis deux reprises. Un ajout demandé une fois doit rester unique. Deux demandes volontaires distinctes doivent rester possibles.

### 03 · Dev peut sélectionner une écriture malgré une consigne de lecture seule

**Routage reproduit.** « Crée un plan de correction sans rien modifier » donne uniquement `develop`. « Crée un plan de correction sans modifier les fichiers » donne `read`. Le [schéma du plan](../src/studio.rs#L418) exige au moins un fichier dans le premier cas. La [restriction du périmètre](../src/studio/intent.rs#L99) reconnaît `Corrige uniquement src/calcul.rs`, mais perd la cible avec `src\calcul.rs` ou `"src/calcul.rs"`. Elle se rabat alors sur les choix du modèle, y compris [pendant la réparation](../src/studio.rs#L1182).

L’effet sur disque dépend ensuite de la proposition générée et des droits du projet. Aucun projet utilisateur n’a été modifié pendant cet essai.

**Correction et contrôle.** Faire primer les interdictions sur les verbes d’action dans le [classement](../src/studio/intent.rs#L12). Résoudre les chemins Windows et les guillemets, puis vérifier le lot immédiatement avant application. Tester avec un modèle simulé qui propose volontairement une modification hors cible. Exiger zéro écriture en lecture seule et aucune modification du second fichier dans les autres cas.

### 04 · Une citation Web peut justifier une mauvaise quantité

**Reproduit avec une page de test.** La source contient « Farine 120 g, sucre 150 g. Beurre 50 g. » Le vérificateur `verified_answer` accepte « La farine pèse 120 g [1] » et aussi **« La farine pèse 150 g [1] »**. Il accepte également les deux quantités inversées dans la même phrase. Il rejette bien 211 g, absent de l’extrait.

Le [contrôle de l’association entre mesure et sujet](../src/reports/evidence.rs#L865) est imposé aux fiches locales seulement. La présence d’un chiffre et d’un nom dans le même passage suffit dans ce cas Web. Le [contrôle des liens](../src/reports.rs#L213) ne rétablit pas l’association.

**Correction et contrôle.** Vérifier les couples sujet, valeur et unité pour chaque affirmation, y compris lors de la diffusion progressive. Décliner le [test des fiches locales](../src/reports/evidence.rs#L1150) pour une page, plusieurs pages et un tableau. Conserver la phrase correcte et retirer les deux inversions.

### 05 · « Sans Internet » fait perdre le résultat précédent dans le même fil

**Reproduit après réouverture de SQLite.** Un tour sans fiche donne « 75 bleus ». À la question « J’en enlève encore 8. Combien m’en reste-t-il et de quelle couleur ? », la tâche construite pour le modèle ne contient ni le nombre ni la couleur si la première demande commençait par « Sans Internet ». Le cas témoin sans ce préfixe contient les deux. La mesure porte sur le texte transmis au modèle.

La [préparation](../src/knowledge/service/lookup.rs#L253) marque le tour `local_only`. Le [filtre de confidentialité](../src/agent/local.rs#L6) puis la [construction de l’historique](../src/agent/context.rs#L137) éliminent tout le tour. Le [test existant](../src/agent/context/tests.rs#L203) enregistre directement le tour et saute cette préparation.

**Correction et contrôle.** Séparer l’interdiction réseau du droit de réutiliser le dialogue ordinaire dans le même fil. Rejouer la préparation réelle, la sauvegarde, la réouverture et la génération de la tâche. Attendre « 67 bleus » dans le scénario de bout en bout et maintenir l’exclusion des extraits privés des requêtes publiques.

### 06 · Un formulaire généré peut annuler un ajustement concurrent

**Reproduit en mémoire avec le module Python généré.** Une fiche ouverte affiche 10 minutes. Un ajustement de +5 porte la valeur à 15. Enregistrer un changement de nom depuis la première fiche ramène le compteur à **10** alors que le journal conserve le mouvement de +5.

La [vue](../src/studio/forms/view.py#L243) renvoie tous les champs et le [dépôt de données](../src/studio/forms/data.py#L128) les réécrit sans confronter leur version à celle qui a été ouverte. La transaction d’ajustement ne protège pas de cette sauvegarde ultérieure.

**Correction et contrôle.** Mettre à jour uniquement les champs modifiés et vérifier la version en base. Simuler deux formulaires ouverts et vérifier que le renommage conserve 15 et un seul mouvement. Couvrir aussi les corrections explicites du compteur.

### 07 · Une vérification Dev peut omettre un fichier de test

**Lecture du code.** Le [parcours des sources](../src/studio.rs#L46) ignore toute erreur de lecture. Un test Python verrouillé sous Windows peut donc manquer à la copie et à son empreinte. Tant que le verrou persiste, la comparaison voit les mêmes fichiers et les autres tests peuvent conduire à [une validation positive](../src/studio.rs#L1109).

**Correction et contrôle.** Distinguer une exclusion volontaire d’une erreur de lecture sur un fichier attendu. Rendre la validation incomplète et afficher le chemin concerné. Verrouiller le second de deux tests dans un projet temporaire, puis vérifier que la validation complète revient seulement après libération.

### 08 · Un environnement incomplet peut provoquer des corrections inutiles du projet

**Lecture du code.** La [copie du projet](../src/workspace.rs#L162) écarte `node_modules` et le [terminal isolé](../src/dev/sandbox/terminal.rs#L135) utilise un environnement Cargo temporaire. Une dépendance installée sur le poste peut manquer dans l’essai. Un [échec de commande](../src/studio/verify.rs#L363) ou un [langage sans contrôle disponible](../src/studio/verify.rs#L431) peut alors alimenter la [boucle de correction](../src/studio.rs#L1161). Une nouvelle écriture dépend du budget et de la proposition du modèle.

**Correction et contrôle.** Identifier les prérequis manquants avant tout nouvel essai de modification. Conserver l’isolation. Tester un paquet npm local, une dépendance Cargo disponible seulement dans le profil et un projet de documentation. Exiger un diagnostic explicite et zéro réécriture supplémentaire quand le blocage est environnemental.

## P2 · Parcours à fiabiliser

### Recherche, mémoire et navigation

| N° | Constat et niveau de preuve | Correction et test de sortie |
|---|---|---|
| 09 | **Reproduit sur le planificateur.** Avec un TXT attaché et le Web actif, « Résume le fichier joint » impose le Web avec un sujet vide, tandis que « Résume ce fichier » reste local. [Détection](../src/search/query.rs#L21) et [plan](../src/agent/research.rs#L55). Sans source externe, la [rédaction](../src/agent.rs#L745) peut refuser la synthèse. | Tenir compte des pièces effectivement présentes. Tester les deux formulations avec zéro appel réseau, puis une demande explicite de recoupement externe. Aucun envoi de contenu de fichier n’a été observé dans l’essai du planificateur. |
| 10 | **Reproduit sur deux fiches.** Chacune des questions sur Python 3.13 et Rust 1.80 renvoie une fiche. La comparaison commune en renvoie zéro. Le [filtre](../src/knowledge/index.rs#L604) exige que chaque passage mentionne les deux produits. | Rechercher par couple produit-version et réunir les passages en conservant leur provenance. Ajouter une troisième fiche avec une version différente et vérifier son exclusion. |
| 11 | **Lecture du code.** Le [filtre de pages](../src/agent/research.rs#L236) valide séparément une version et la présence d’une sous-chaîne dans le titre, le contenu ou l’URL. « Rust » peut par exemple correspondre à « Trust ». De plus, le [décompte des versions](../src/agent/research.rs#L256) accepte une simple mention dans le titre. Une page admissible peut consommer un emplacement sans confirmer le couple demandé. | Vérifier les mots entiers, les alias du produit et la version dans le même passage. Tester deux produits partageant un numéro et un menu mentionnant une ancienne version. Mesurer les pages retenues et les affirmations finalement publiées séparément. |
| 12 | **Reproduit sur SQLite.** Un fil de 501 tours possède un mot unique dans la première réponse. La [recherche](../src/storage.rs#L375) renvoie un résultat. Le [chargement](../src/app.rs#L257) renvoie les 500 tours récents, dont zéro occurrence. Le [clic](../ui/chat/chat.js#L252) transmet seulement le fil. | Renvoyer aussi l’identifiant du tour trouvé, charger une fenêtre autour de celui-ci et proposer la pagination. Vérifier les positions 1, 500 et 501. |
| 13 | **Reproduit sur le gestionnaire JavaScript.** Après suppression de deux fils comportant chacun six pièces en attente, les douze références restent dans `app.attachments`. Le [traitement de suppression](../ui/chat/chat.js#L717) ne demande aucun détachement. Le [registre natif](../src/app.rs#L328) bloque à douze et le [traitement de suppression](../src/app.rs#L835) ne les libère pas. | Associer les pièces au fil dans le registre, les libérer après suppression réussie et conserver celles des autres fils. Tester l’ajout d’un treizième fichier après suppression. Il s’agit d’une rétention en mémoire pendant la session. |

### Dev et connecteurs

| N° | Constat et niveau de preuve | Correction et test de sortie |
|---|---|---|
| 14 | **Routage reproduit.** « Peux-tu créer un convertisseur Python ? » est classé documentaire, contrairement à « Crée un convertisseur Python ? ». [Sans projet](../src/dev/mod.rs#L581), cela oriente vers le chat. Avec Web actif, « Explique la fonction calculer dans src/calcul.rs » exige le Web avec un sujet vide et peut [éviter la lecture du projet](../src/studio.rs#L917). | Harmoniser le [classement des demandes](../src/agent/research.rs#L22). Prioriser les chemins du projet et reconnaître les demandes polies. Garder « Comment créer un convertisseur ? » dans les demandes documentaires. |
| 15 | **Lecture du code.** Une commande a fini et ses [résultats sont enregistrés](../src/studio.rs#L871). Si la synthèse est interrompue, la [reprise proposée](../src/mission.rs#L116) bute sur le [refus de toute commande antérieure](../src/studio.rs#L796), même terminée. | Reprendre uniquement la synthèse avec les résultats sauvegardés. Distinguer une action terminée d’une action d’effet inconnu. Dans les deux cas, vérifier que le processus ne redémarre jamais sans nouvelle demande. |
| 16 | **Reproduit sur le lanceur Python.** Une addition défectueuse renvoie −1 pour 4 + 5. Deux tests appellent la fonction mais comparent la valeur attendue à elle-même. Le [lanceur](../src/dev/runner.py#L41) donne `called=True` et `checked=True`. Ces deux indices sont [acceptés ensemble](../src/dev/validation.rs#L145). | Afficher ce qui a réellement été exécuté. Pour les tests générés, repérer les comparaisons triviales et les résultats ignorés. Vérifier qu’un calcul volontairement erroné fait échouer au moins un test pertinent. |
| 17 | **Lecture du code.** Quand toutes les dépendances Python disparaissent, la [sortie anticipée](../src/studio/dependencies.rs#L413) peut préserver la liste précédente. [Essayer le projet](../src/studio.rs#L198) peut alors extraire des paquets absents du dernier test. | Associer la liste à la révision contrôlée et enregistrer aussi une liste vide. Tester deux révisions successives avec puis sans dépendances. |
| 18 | **Lecture du code.** Une sélection 3D modifiée ou un aperçu expiré entraîne un [refus avant modification](../integrations/commun/canal.py#L139). Le [canal](../src/connectors/channel.rs#L125) et le [traitement du tour](../src/app.rs#L514) peuvent le présenter comme une confirmation manquante. | Distinguer refus explicite, erreur pendant l’opération et perte de la réponse. Tester l’expiration et le changement de sélection avec un éditeur simulé, puis vérifier les deux connecteurs. |

### Mode GM, moteur et installation

| N° | Constat et niveau de preuve | Correction et test de sortie |
|---|---|---|
| 19 | **Simulation sur la décision GM.** Avec cinq paires fictives de 100 et 90 ms, le [comparateur](../src/gm_engine.rs#L380) refuse Auto contre Auto mais recommande Auto → 8 192. Or les [deux essais](../src/gm_engine.rs#L514) peuvent réutiliser le même moteur de 8 192 jetons, avec les mêmes paramètres effectifs. | Comparer ce qui a été appliqué à chaque paire. Si fenêtre, matériel, paramètres et charge sont identiques, afficher « écart non attribuable ». Les 10 % injectés ne sont pas un gain mesuré sur le 27B. |
| 20 | **Reproduit en base temporaire.** Avec un JSON `settings` illisible et une sauvegarde GM valide, [la récupération](../src/gm.rs#L451) réussit pour les profils, mais [les réglages généraux](../src/storage.rs#L223) restent illisibles. Le [démarrage](../src/app.rs#L775) les lit avant d’envoyer l’événement d’initialisation. | Prévoir une récupération distincte de ces réglages, conserver la valeur endommagée et démarrer en mode restreint. Tester l’ouverture réelle sur une copie dégradée et vérifier la conservation des fils et des fiches. |
| 21 | **Lecture du code et calcul.** L’[installateur](../src/install.rs#L302) peut compter deux fois la mémoire partagée. Avec 12 288 Mio libres et une Radeon 780M signalant 7 689 Mio libres, il obtient 18 953 Mio. Le [moteur](../src/runtime.rs#L80) exclut cette mémoire partagée et [exige](../src/runtime.rs#L134) au moins 17 097 Mio avant le cache pour le [27B](../src/model.rs#L29). Sur 16 Gio physiques, le téléchargement de 16,56 Go peut donc être inutile. | Partager la même estimation minimale entre installation et exécution. Tester une carte intégrée seule, puis une carte dédiée. Exiger zéro transfert de poids dans le premier cas. Ce cas hypothétique ne permet aucune conclusion sur le PC de l’ami. |
| 22 | **Lecture du code.** Après un échec Vulkan à 4 096 jetons, le [second essai](../src/runtime.rs#L657) réduit la limite à 2 048. La [tentative CPU](../src/runtime.rs#L594) peut hériter de ce nombre inférieur au minimum accepté. | Réinitialiser la borne pour chaque périphérique. Simuler un arrêt de Vulkan à 4 096 avec suffisamment de RAM et observer une tentative CPU à 4 096 en Auto et en Manuel. |
| 23 | **Lecture du code.** Le [minuteur](../src/app.rs#L164) compte les relevés sans tâche active toutes les 30 secondes. Une question entièrement traitée entre deux relevés ne remet pas le compteur à zéro. Le modèle peut être déchargé juste après sa réponse. | Horodater le dernier usage réel. Avec un seuil d’une minute, simuler un échange de la seconde 51 à 58 et vérifier que le modèle reste chargé à la seconde 60. |
| 24 | **Lecture du code.** Si le serveur ne confirme pas sa fenêtre, le [contexte initial](../src/runtime.rs#L881) peut rester égal à la demande. Le [rapport de qualification](../src/qualification.rs#L157) enregistre cette taille sans préciser le niveau de confirmation. Des compteurs absents peuvent aussi apparaître à zéro. | Distinguer demande, valeur confirmée et mesure indisponible jusque dans le rapport. Tester un serveur sans réponse à `/props` et un flux dépourvu de compteurs. |
| 25 | **Lecture du code.** La [désinstallation](../src/owned.rs#L393) retire les raccourcis, le programme et [son inventaire](../src/owned.rs#L183) avant les poids. Si un GGUF est verrouillé ou en lecture seule, l’opération peut s’arrêter sans exécutable pour la reprendre et avec une entrée Windows périmée. | Garder une procédure de reprise et son inventaire jusqu’au dernier retrait susceptible d’échouer. Tester un faux poids verrouillé, puis une seconde tentative après libération. Ne jamais utiliser un modèle utilisateur pour ce test. |
| 26 | **Lecture du code.** Lors d’une réinstallation dans un autre dossier, le [filtre des raccourcis](../src/owned.rs#L312) peut ignorer les liens de l’ancienne installation alors que l’enregistrement Windows change. | Accepter aussi l’ancienne cible attestée par l’installation précédente. Simuler un déplacement de A vers B et vérifier la conservation des raccourcis étrangers ainsi que la restauration sur échec. |

## P3 · Mesures et maintenance

### 27 · Coût de vérification des longues réponses Web

**Mesuré sur un scénario synthétique.** À chaque nouveau paragraphe, la [diffusion](../src/agent.rs#L875) vérifie tout le texte déjà produit. Le [vérificateur](../src/reports/evidence.rs#L1046) reconstruit les passages et son état à chaque appel.

| Paragraphes | Contrôles successifs avant clôture | Un contrôle final complet |
|---:|---:|---:|
| 25 | 1,91 ms | 0,13 ms |
| 50 | 6,56 ms | 0,26 ms |
| 100 | 26,90 ms | 0,51 ms |

Un passage chronométré par taille, compilation optimisée, une source fictive, même phrase courte correctement citée, après initialisation. Mesure du vérificateur uniquement, hors réseau, inférence et rendu. Quand chaque séparation déclenche un contrôle, 100 paragraphes font réexaminer jusqu’à 4 950 paragraphes cumulés avant le contrôle final. Le coût absolu reste modeste dans cet exemple.

**Correction et contrôle.** Réutiliser les passages préparés, vérifier les nouveaux blocs stables et conserver le contrôle final complet. Vérifier l’égalité du texte publié, les citations coupées en cours de diffusion, les tableaux et les changements de version.

### 28 · Tableau GM au premier démarrage

**Lecture du code.** Le [premier chargement](../src/app.rs#L231) appelle [la préparation exacte](../src/runtime.rs#L389) qui ne publie pas l’identifiant du moteur comme le fait le [chargement habituel](../src/runtime.rs#L452). Le [tableau](../ui/chat/gm.js#L408) peut indiquer « Aucun moteur chargé » avant la première demande. Centraliser cette publication et contrôler le tableau juste après le passage de relais de l’installateur.

### 29 · Budget de réponse et de réflexion

**Limite à qualifier.** Pour un réglage de 64 jetons de réponse et 128 de réflexion, le [test actuel](../src/agent/tests/gm.rs#L60) attend une limite totale de 192 et un budget de réflexion de 128. Le [calcul de la demande](../src/agent.rs#L820) et les [paramètres envoyés au moteur](../src/runtime.rs#L736) ne démontrent pas un plafond séparé de 64 jetons visibles quand la réflexion s’arrête tôt. L’[interface](../ui/chat/gm.js#L619) parle d’une longueur par passe.

Mesurer séparément les jetons visibles et de réflexion sur un moteur réel, avec raisonnement court, long et désactivé. Documenter la réserve effective ou garantir un plafond distinct. Aucun dépassement réel n’a été mesuré pendant cet audit.

### 30 · Analyse statique bloquée sur l’interface Windows

**Reproduit.** `cargo clippy --locked --offline --release -j 2 --all-targets --message-format=short` termine avec le code 101. Clippy 0.1.93 rejette l’interface publique de [platform::attach](../src/platform.rs#L42) qui accepte un handle brut et le transmet à une fonction Windows dans un bloc `unsafe`. Les variantes bibliothèque et tests rapportent le même diagnostic, avec respectivement 18 et 22 avertissements, dont 18 communs. Les 22 incluent un [verrou conservé pendant une attente asynchrone dans un test](../src/studio/tests.rs#L491).

Préférer un handle emprunté avec une durée de vie explicite lorsque les appelants le permettent. Vérifier les appels Windows concernés puis relancer Clippy sur toutes les cibles. Le diagnostic ne démontre ni plantage observé ni échec de la compilation Rust habituelle.

## Livraison · Trois écarts à isoler

1. **Le paquet local et l’application testée diffèrent.** L’installateur local `target/candidat/IssouInstallV0.2.0.exe` correspond à l’[empreinte du README](../README.md#L37). L’inspection de son archive embarquée donne l’application de 16 753 664 octets d’empreinte `6cda033305ab6d7795b03c7498d15537fc3ce75be8010b1550c4664e5db721fd`. Elle ne contient pas les ressources `/gm.js` et `/memory.js` du [point d’entrée actuel](../src/main.rs#L24). Le binaire de travail `target/release/IssouAI.exe`, de 19 010 560 octets, contient ces deux ressources et correspond à l’empreinte `3ab50ab63d36835a6c88ce1291bc9c532eda326d03335b2ee0cd69a3614dde51` de la [qualification GM](validation-gm.md#L62). Le dossier `dist` contient encore un inventaire marqué 0.3.0. Aucun téléchargement du fichier GitHub ni remplacement de l’installation existante.
2. **La version de travail dépend de fichiers non suivis.** Un transfert des seules différences suivies laisserait de côté les nouveaux modules Rust et des ressources embarquées. Avant diffusion, établir la liste des fichiers à livrer, vérifier une reconstruction propre, puis identifier clairement la version par son inventaire et ses empreintes.
3. **La fabrication peut désynchroniser un ancien paquet.** [paquet.py](../tools/paquet.py#L16) accepte encore un appel sans `--candidat` qui [réécrit l’inventaire](../tools/paquet.py#L121) dans `dist` indépendamment des exécutables. Le script principal emploie bien l’option. Réserver toute fabrication à un dossier candidat et tester sur une arborescence factice que l’ancien ensemble reste inchangé jusqu’à la promotion.

La [commande JavaScript du README](../README.md#L284) omet aussi les suites `gm.test.js`, `memory.test.js` et `sources.test.js`. Les inclure dans la procédure de qualification de la prochaine version.

## Contrôles et limites

| Preuve | Résultat et portée |
|---|---|
| Rust, suite du projet | Résultat récent réutilisé sur les sources inchangées. **305 réussites**, 0 échec, 48 tests ignorés par défaut. Les essais spécialisés ont leurs propres conditions. |
| JavaScript, chat | **78 réussites** consignées dans la [qualification existante](validation-gm.md#L71), réutilisées. |
| JavaScript, installateur | **7 réussites** pendant l’audit avec `node --test ui/installer/installer.test.js tests/installer_motion.test.js`. |
| Python | **35 réussites** pendant l’audit avec `py -3 -B -m unittest discover -s tests -p 'test_*.py'`. |
| Sondes Rust d’audit | **13 scénarios exécutés** après ajustement du montage de test. Copie isolée sous `target/audit-20261225`, bibliothèque optimisée, fausses fiches, SQLite temporaire et sources simulées. Les sondes impriment les résultats observés, y compris les anomalies. Leur bonne exécution ne signifie pas que les comportements sont corrects. |
| Simulations complémentaires | Gestionnaire JavaScript de suppression de fil en mémoire, dépôt SQLite Python et lanceur de tests Python. Aucun projet ou fichier personnel utilisé comme donnée de test. |
| Clippy et Git | Échec de Clippy détaillé au point 30. La vérification `git diff --check` des modifications suivies passe. |

Les [essais antérieurs](validation-gm.md#L7) ont utilisé le 9B avec une fenêtre de laboratoire confirmée à **8 192 jetons**. Le [test Web existant](validation-gm.md#L70) a lu quatre domaines sur Path of Exile 2 en version 0.3.0, sans fenêtre d’autorisation de mots-clés. Ce test de collecte ne mesure pas l’exactitude de toutes les réponses.

Pendant cet audit, aucun nouvel essai du modèle, téléchargement de poids, changement d’installation, appel aux moteurs de recherche depuis Issou.AI ou lancement réel de Blender et Unreal. Le 27B n’était pas disponible dans ce dossier. Le palier de **262 144 jetons** est proposé dans les réglages. La capacité effective à cette taille reste à vérifier sur la machine cible. Les défauts d’écriture, de routage et de vérification reproduits dans l’application sont indépendants du choix 9B ou 27B.

## Ordre de correction conseillé

1. **Protéger les données.** Traiter 01, 02, 03 et 06. Exiger une cible unique, des montants exacts, une reprise sans doublon et la préservation des modifications concurrentes.
2. **Rendre les réponses vérifiables.** Traiter 04, 05 et 09 à 11. Tester les chiffres, les échanges hors ligne et les versions avant de mesurer le gain de performance du point 27.
3. **Fiabiliser Dev et les parcours utilisateur.** Traiter 07, 08 et 12 à 18. Rendre visibles les essais incomplets, contrôler les reprises et supprimer les blocages de navigation.
4. **Qualifier le moteur et la livraison.** Traiter 19 à 26 et 28 à 30. Achever l’analyse statique, tester le profil 27B sur son poste, puis vérifier l’installation et la désinstallation d’un nouveau candidat dans un environnement jetable.

Le rapport décrit l’état observé. Aucune correction du produit, publication, modification des réglages personnels ou migration de données n’a été effectuée.
