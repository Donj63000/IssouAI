<p align="center">
  <img src="docs/apercus/issou.png" alt="Issou.AI • Ton assistant IA en local • Donj Dev pour Windows x64" width="100%">
</p>

<p align="center">
  <strong>Discute en français, prépare un rapport ou travaille sur ton code avec Qwen sur ton PC.</strong><br>
  Choisis ton modèle au premier lancement de l’installateur. Une fois les fichiers prêts, tu peux discuter hors ligne.
</p>

<p align="center">
  <a href="https://github.com/Donj63000/IssouAI/releases/download/v0.4.0-beta/IssouInstallV0.4.0.exe"><img src="docs/apercus/installer.svg" alt="Télécharger l’installateur Windows x64" width="290"></a>
  &nbsp;
  <a href="https://github.com/Donj63000/IssouAI/releases/download/v0.4.0-beta/IssouAI-v0.4.0-beta.exe"><img src="docs/apercus/application.svg" alt="Télécharger l’EXE seul, moteur et modèle requis" width="248"></a>
</p>

<p align="center">
  <a href="#lancer-une-compilation-locale"><strong>Sources 0.5.0 bêta · Planning local</strong></a> ·
  <a href="https://github.com/Donj63000/IssouAI/releases/tag/v0.4.0-beta">Téléchargements Windows 0.4.0 bêta</a> ·
  <a href="https://github.com/Donj63000/IssouAI/releases/download/v0.4.0-beta/IssouAI-apercu.mp4">Démo de 23 s</a> ·
  <a href="#modeles">Comparer les modèles</a> ·
  <a href="#installation">Mettre à jour</a> ·
  <a href="https://github.com/Donj63000/IssouAI/releases/download/v0.4.0-beta/SHA256SUMS.txt">SHA-256</a>
</p>

La branche `main` contient les sources de la **0.5.0 bêta**. Pour essayer le [Planning local](docs/planning.md), [compile le projet sous Windows](#reproduire-la-fabrication). Les boutons ci-dessus téléchargent la **0.4.0 bêta**, sans Planning.

<a name="modeles"></a>

## Choisir son modèle

| Modèle | Taille | Usage conseillé |
| :--- | ---: | :--- |
| [Qwen 3.5 **4B**](https://huggingface.co/unsloth/Qwen3.5-4B-GGUF) | **2,74 Go** | Reformulation et questions courtes sur un PC avec peu de mémoire. |
| [Qwen 3.5 **9B**](https://huggingface.co/unsloth/Qwen3.5-9B-GGUF) | **5,68 Go** | Conversations, recherche et rédaction au quotidien. |
| [Qwen 3.8 **27B**](https://huggingface.co/unsloth/Qwen3.8-27B-GGUF) | **16,56 Go** | Analyse et code sur un PC avec davantage de mémoire. |

L’installateur tient compte de la mémoire disponible, de la place sur le disque et des fichiers déjà présents. **Seul le modèle choisi est téléchargé.** Les tailles indiquées correspondent aux poids du modèle. L’application, le moteur et les fichiers temporaires demandent de la place en plus.

<p align="center">
  <a href="docs/apercus/installer-modeles.png"><img src="docs/apercus/installer-modeles.png" width="49%" alt="Choix entre les trois modèles et estimation du transfert"></a>
  <a href="docs/apercus/installer-maintenance.png"><img src="docs/apercus/installer-maintenance.png" width="49%" alt="Mise à jour de la version 0.2.0 vers la 0.4.0, désinstallation ou fermeture"></a>
  <br><sub>Exemples sur une configuration de démonstration. Clique sur une capture pour l’agrandir.</sub>
</p>

<a name="installation"></a>

## Installation et mise à jour

1. Télécharge [**IssouInstallV0.4.0.exe**](https://github.com/Donj63000/IssouAI/releases/download/v0.4.0-beta/IssouInstallV0.4.0.exe). Ferme Issou.AI si une session est ouverte.
2. À la première installation, choisis le modèle, le dossier et le raccourci. Clique sur **Installer et ouvrir**. Si WebView2 manque, Windows peut demander un accord avant d’afficher les choix.
3. Issou vérifie le téléchargement et teste trois réponses avant d’ouvrir le chat. Si le transfert est interrompu, rouvre l’installateur avec le même dossier et le même modèle.

**Issou.AI est déjà installé ?** Ouvre le dernier installateur. Il compare la version installée à celle qu’il contient. **Mettre à jour** apparaît uniquement quand une version plus récente est disponible dans ce fichier. Tu peux conserver ton modèle, en sélectionner un autre, **désinstaller** ou **quitter**. Le retrait des modèles demande une confirmation distincte. Tes conversations et tes projets restent sur le PC.

Dans une installation standard, **Paramètres → Général → Modèle local** permet d’ajouter un autre modèle plus tard. Chaque modèle a ses réglages et un seul est chargé à la fois.

<details>
<summary><strong>Quand utiliser l’EXE seul ?</strong></summary>

L’[application seule](https://github.com/Donj63000/IssouAI/releases/download/v0.4.0-beta/IssouAI-v0.4.0-beta.exe) s’adresse aux utilisateurs qui disposent déjà du moteur llama.cpp b13605 pour Windows Vulkan, de WebView2 et des poids compatibles. Place les dossiers <code>moteur</code> et <code>modeles</code> à côté de l’EXE. Pour une première installation, les outils Dev ou la mise à jour d’une installation gérée par Windows, utilise l’installateur.

</details>

<details>
<summary><strong>Vérifier le téléchargement sous Windows</strong></summary>

Ces exécutables ne sont pas signés. Windows peut indiquer un éditeur inconnu. Dans le dossier de téléchargement, exécute la commande correspondant au fichier et compare son résultat aux [empreintes SHA-256 publiées](https://github.com/Donj63000/IssouAI/releases/download/v0.4.0-beta/SHA256SUMS.txt).

```powershell
Get-FileHash -Algorithm SHA256 -LiteralPath '.\IssouInstallV0.4.0.exe'
Get-FileHash -Algorithm SHA256 -LiteralPath '.\IssouAI-v0.4.0-beta.exe'
```

</details>

<p align="center">
  <a href="docs/apercus/accueil-040.png"><img src="docs/apercus/accueil-040.png" width="100%" alt="Accueil de la bêta avec sa sphère lumineuse centrée"></a>
</p>

## Documentation

[Les modes de travail](#les-modes-de-travail) · [Instructions et mémoire](#régler-les-réponses-et-retrouver-le-contexte) · [Éditeur Dev](#utiliser-léditeur-de-projet-dans-dev) · [Compiler et tester](#reproduire-la-fabrication) · [Validation de la version 0.4.0](docs/version-0.4.0-beta.md) · [Historique 0.2.0](docs/version-0.2.0-beta.md)

## Lancer une compilation locale

La fabrication locale crée les deux exécutables de la [version 0.5.0 bêta avec Planning](docs/planning.md) sous `target\candidat` selon les [noms de l’édition](tools/edition.txt). L’installateur propose la mise à jour depuis la [0.4.0 bêta](docs/version-0.4.0-beta.md), y compris ses révisions locales avec Planning. Les modèles, les sorties de compilation, les rapports privés et les préférences locales sont exclus du dépôt. Les illustrations et les projets d’exemple historiques restent disponibles pour découvrir les parcours.

Depuis la racine du dépôt, après [fabrication du candidat](#reproduire-la-fabrication), utilise PowerShell avec `-LiteralPath` pour conserver les crochets du nom.

```powershell
$application = (Get-Item -LiteralPath '.\target\candidat\IssouAIV0.5.0[BETA].exe').FullName
& $application
```

Pour travailler sur un dossier, choisis **Dev → Projet et code**. Active **Raisonnement** pour que les agents se relaient. Pour lancer le 9B depuis une copie des sources, définis `ISSOU_MODELS` sur la racine locale contenant `moteur` et `modeles`. Le fichier facultatif `resources/developpement.txt` permet aussi d’indiquer un chemin relatif au dossier parent du dépôt. Ce réglage reste sur ton poste. Il relit les fichiers existants, sans les déplacer ni recopier les 5,68 Go de poids. Le premier message déclenche la vérification du fichier puis le chargement du modèle. Tu peux couper **Web** et essayer « Combien font 17 × 6 ? ».

Si une autre application utilise déjà `llama-server.exe`, Issou attend que tu libères son moteur dans cette application. Il ne l’arrête jamais à ta place. Dans Issou, **Paramètres → Général → Mémoire vive → Libérer** décharge son propre modèle. Le déchargement est aussi automatique après environ six minutes sans activité.

Laisse l’exécutable sous le projet, avec `target\python-3.14.11-amd64.zip`. L’archive sert au premier lancement de Dev. La version installée contient déjà les composants nécessaires.

## Composants et vérifications de l’installation

L’installateur contient l’application, le moteur Vulkan, l’archive Python, les passerelles, les illustrations et les licences. Sur un PC neuf, WebView2 demande un accord séparé s’il manque. L’installateur présente ensuite les trois modèles et vérifie aussi la place disponible sur le disque du profil Windows. Le bouton de pause des animations agit indépendamment du transfert et des réglages du chat.

Le contrôle compare le SHA-256 du fichier aux métadonnées figées dans [le catalogue](src/model.rs). Le moteur doit confirmer le contexte et réussir une salutation en français, un calcul structuré puis une réponse avec raisonnement. L’installateur attend le signal de démarrage de l’application et enregistre le rapport local `installation-*.json`.

Le 9B de développement peut être réutilisé en lecture seule. La copie empruntée reste hors du dossier de l’installation. Dans ce cas particulier, le téléchargement de modèles dans le chat est désactivé. Les profils de réglages restent indépendants pour les trois tailles.

[Composants et licences](resources/Composants.txt) · [Détails du contrôle du paquet](tools/verifier_livraison.py)

## Les modes de travail

| Mode | Essai à saisir | Ce qui se passe |
| --- | --- | --- |
| [Planning](docs/planning.md) | « Ajoute le dentiste demain de 14 h à 15 h. » Puis « Préviens-moi vingt minutes avant. » | Consulte ou gère l’agenda local au clavier et à la voix. Les réorganisations, suppressions et réglages passent par un aperçu à confirmer. |
| [Chat et recherches](docs/apercus/chat.jpg) | « Quels moteurs de rendu propose Blender ? Cite les pages officielles. » | Réponse progressive, **Web** et **Raisonnement** réglables séparément. Les sources indiquent si Issou a lu la page ou seulement un extrait. |
| [Working](docs/apercus/working.jpg) | « Compare Cycles et EEVEE pour une animation sur une Radeon. Donne un tableau, les limites et une recommandation avec sources. » | Cocher PDF, HTML et Markdown dans **Documents**. Issou répartit les objectifs, recherche, réévalue puis remet une synthèse et les fichiers. Un résultat incomplet est signalé. |
| [Dev](docs/apercus/dev.jpg) | « Crée un convertisseur Celsius/Fahrenheit en Python avec une petite fenêtre Tkinter. Teste 0, −40 et une entrée invalide. » | Sans dossier, Issou prépare une archive Python. Avec **Projet et code**, il lit et modifie les sources du dossier choisi, puis tente les contrôles adaptés. |

- Dans le fil, **Entrée** envoie, **Maj + Entrée** passe à la ligne et **Échap** arrête le travail en cours. **Ctrl + N** crée un fil et **Ctrl + K** recherche une conversation. Le trombone accepte jusqu’à six fichiers de texte ou de code UTF-8 de 2 Mo chacun. Sur les gros fichiers, une question ciblée fait ressortir les passages utiles. Une synthèse globale peut être préparée par sections. Issou signale les sections qu’il n’a pas pu examiner.
- La sphère de plasma reste au centre du fil, même quand tu bouges la souris ou fais défiler les messages. Elle se recentre si tu redimensionnes les volets. Sa lumière ambre en **Chat**, violette en **Working** et corail en **Dev** s’atténue dans les conversations et le volet projet.
- Quand tu écris, la brume s’éclaire légèrement. Elle se resserre au chargement du modèle, les filaments accélèrent pendant la réflexion et des ondes se propagent pendant la génération. Une impulsion douce marque la fin d’une réponse réussie. Si tu désactives les animations, la lueur reste immobile.
- Les brouillons et l’historique sont locaux. Les exports d’un rapport peuvent être refaits depuis la réponse, sans relancer l’étude. Pour obtenir une nouvelle version, préciser les modifications dans le même fil.
- **Raisonnement** commande le travail multi-agents en **Working** et **Dev**. Quand le bouton affiche **Multi-agents**, les rôles se relaient sur le seul Qwen chargé. Le planificateur ou l’architecte fixe les objectifs. Selon la mission, Issou recherche, rédige ou développe, vérifie et corrige. En **Direct**, il livre une première proposition avec les contrôles et les outils utiles. Une réponse mal formée peut être redemandée. **Chat** garde un assistant unique, avec ou sans réflexion locale.
- Pendant la réponse, [l’avatar s’anime dans le fil](docs/apercus/suivi-chat.png). Clique sur la ligne sous **Issou.AI** ou sur sa flèche pour [déplier les étapes et les tentatives](docs/apercus/suivi-compact.png). **Travail** compte la durée active hors attente de ton accord. **Réflexion** additionne les intervalles signalés par le moteur, sans enregistrer son raisonnement privé. Ce compteur reste masqué en l’absence de signal. [Le panda](docs/apercus/fusion-panda.png), [le noyau](docs/apercus/fusion-noyau.png) et [la galaxie](docs/apercus/fusion-galaxie.png) réagissent aux étapes.
- Dans **Paramètres → Général → Animations**, le réglage initial est **Activées** pour le fond lumineux, la bannière, les transitions et la scène 3D. Choisis **Suivre Windows** pour reprendre le réglage du système ou **Désactivées** pour couper les animations dans Issou.AI. Le choix reste enregistré. La mise à jour conserve une désactivation volontaire. Le bouton **Animer**, proposé quand le mode **Suivre Windows** limite le mouvement, revient au réglage **Activées**.
- Issou peut revoir les objectifs et corriger une proposition. Chaque exécution est limitée à 30 minutes. En multi-agents, **Working** peut effectuer jusqu’à 14 appels au modèle par exécution et 28 avec les reprises, **Dev** jusqu’à 20 et 72 respectivement. Les autres parcours sont limités à 14 appels au total. Les réponses invalides consomment aussi ce budget. Une question simple peut déclencher jusqu’à deux requêtes Web distinctes, une comparaison ou une version précise jusqu’à quatre, une recherche approfondie jusqu’à huit. Les pages sont lues par groupes de trois. Une requête déjà envoyée ou interrompue en cours d’envoi n’est pas renvoyée automatiquement.
- Après une interruption, **Reprendre** crée une suite liée à la dernière étape sauvegardée et laisse ton brouillon intact. Si des pièces sont nécessaires, rattache les originaux dans le même ordre. Un rapport terminé peut récupérer un export manquant sans recharger Qwen. Une ancienne conversation sans point de reprise permet de **Réutiliser la demande**. Après une opération 3D sans confirmation, vérifie la scène dans l’éditeur avant toute nouvelle action.
- Pour l’archive Python créée sans dossier, **Lancer** ouvre une console isolée dans AppContainer, avec des limites de durée, de mémoire et de processus. Les arguments et réponses à `input()` se donnent ligne par ligne. Les fichiers créés uniquement pendant cette exécution sont temporaires. Les sources, tests, instructions et archives restent disponibles, comme dans [ce convertisseur produit par le 9B](docs/exemples/convertisseur-9b.zip). Un paquet Python externe exige une autorisation distincte. Relis le code avant de l’exécuter ailleurs.

### Vérifier une réponse Web

Précise le produit et sa version, par exemple « Quelles compétences changent dans Path of Exile 3.25.0 ? ». Dans le même fil, une relance comme « Et pour les archers ? » reprend le sujet public et sa version. Un nouveau numéro explicite remplace le précédent. Pour comparer deux versions, indique les deux numéros dans la même question.

Clique sur une référence dans la réponse ou sur **Sources** pour retrouver le passage, le site et le lien. Une page consultée directement est distinguée d’un extrait du moteur de recherche. Si les preuves manquent, Issou peut produire une réponse partielle. Vérifie les passages cités pour les décisions importantes. Le rapprochement des termes, des noms, des mesures et des versions reste un contrôle automatique. Les [essais de recherche et de contexte](docs/validation-recherche-web.md) précisent les résultats obtenus sur le 9B.

## Régler les réponses et retrouver le contexte

Dans **Paramètres**, la rubrique **Général** regroupe le modèle actif, les options Web et Raisonnement, les animations, les connexions 3D et les données locales.

- **Instructions** combine les consignes **Communes** avec celles de **Chat**, **Working** ou **Dev**. Chacune peut contenir jusqu’à 1 800 caractères. Déplie l’aperçu pour lire la combinaison avant de l’enregistrer.
- **Performances** sépare les profils du 4B, du 9B et du 27B. Choisis **Automatique** ou un palier de **4 096 à 262 144 jetons**. Le mode automatique adapte la taille à la demande et conserve le moteur chargé quand il suffit. Le fil indique la capacité obtenue et la raison d’une éventuelle réduction. Une fenêtre plus grande consomme davantage de mémoire. Les instructions, l’historique, les documents, les sources, la réflexion et la réponse se partagent cette capacité. Le plafond de contexte ne correspond donc pas à la longueur d’une seule réponse. **Processeur uniquement** désactive Vulkan pour ce modèle. Les réglages avancés ajustent la température, Top P, Top K et la pénalité de répétition.
- Pour ces deux rubriques, **Enregistrer** applique les modifications aux prochaines demandes. **Annuler** rétablit les valeurs enregistrées. Pour revenir aux valeurs initiales d’une seule section, clique sur **Restaurer cette section**, puis **Enregistrer**.
- **Mémoire et accès → Gérer la mémoire permanente** ouvre la bibliothèque de fiches TXT et Markdown. Les droits des dossiers de mémoire sont distincts des **Droits du projet**.

Quand le raisonnement est actif, Issou adapte son effort à la demande. Hors connexion 3D, **+ → Réflexion maximale pour ce message** active ponctuellement le raisonnement au plafond du profil. Ce plafond reste limité par le modèle et la fenêtre de contexte. Les droits et le nombre maximal d’appels restent inchangés à mode de raisonnement égal.

Pendant la réflexion, clique sur **Répondre maintenant** à côté du chrono pour écourter cette phase. En **Chat**, Issou rédige avec les informations déjà recueillies. En **Working** et **Dev**, il poursuit le plan, les recherches et les tests nécessaires. **Arrêter** reste disponible. Le choix vaut jusqu’à la fin de la demande. Le message suivant et la reprise manuelle retrouvent leurs réglages habituels.

Le bouton disparaît dès le premier fragment de texte de l’appel, même si les sources sont encore en cours de vérification. La relance sans réflexion utilise un appel supplémentaire et peut prendre quelques secondes. Si la limite GM ne le permet pas, Issou l’indique et laisse la génération en cours se terminer.

**Mémoire des échanges.** Issou reconstruit le contexte à partir des messages originaux. Les extraits condensés laissent de la place à la réponse et les messages complets restent dans l’historique. Hors projet, le contexte peut reprendre jusqu’à cinq échanges récents et quatre références à revérifier. Les sources anciennes doivent être consultées à nouveau pour étayer une nouvelle réponse.

**Mémoire du projet.** Les fils Dev rattachés au même projet peuvent retrouver des décisions écrites par l’utilisateur et le dernier contrôle exploitable. L’extraction est heuristique. Elle retient au plus douze choix ou corrections selon les mots employés et la place disponible. Une phrase comme « Finalement, utilise SQLite » aide à repérer une correction. Des formulations ambiguës peuvent être oubliées ou mal classées. Rappelle les contraintes critiques dans ta demande.

Le filtre écarte notamment les blocs de code, les citations et les commandes détectées du rappel des décisions de projet. Il ne faut pas y confier de secret. Issou compare l’empreinte des sources à celle du contrôle antérieur à la lecture du projet et après chaque correctif. Ce rappel historique ne valide aucune nouvelle révision et n’accorde aucune permission.

### Administrer le modèle sans modifier le code

Dans **Paramètres → Administration**, active **Mode Debug / GM**. Le choix reste enregistré pour ce compte Windows. Ouvre **Mode GM** dans la barre latérale, utilise **Ctrl + Maj + P** pour chercher une commande ou clique sur **Examiner cette réponse** sous un message. La consultation du diagnostic ne relance ni le modèle ni la recherche.

Dans **Profils et essais**, commence par capturer les réglages qui fonctionnent déjà. Tu peux modifier une copie, comparer les résultats, puis décider de conserver ou de restaurer les valeurs. Les profils 4B, 9B et 27B sont distincts. Un essai ne remplace jamais les réglages de démarrage. Les droits des dossiers, des projets et des scènes restent applicables.

Le [guide du mode GM](docs/mode-gm.md) décrit les commandes, les essais et la récupération native avec `--secours-gm`. Les [résultats de validation](docs/validation-gm.md) précisent les modèles et les conditions testés.

### Donner des documents de référence à Issou

Dans **Paramètres → Mémoire et accès → Gérer la mémoire permanente**, crée un dossier, puis une fiche ou dépose un fichier UTF-8. Le bouton **Explorateur** ouvre les mêmes documents dans Windows. Ils restent privés et en lecture seule pour Issou par défaut. Le sélecteur du fil permet de limiter ou de désactiver la consultation automatique.

Pour essayer, écris « La compote contient 120 g de sucre » dans `Cuisine/Compote.md`, puis demande « D’après ma recette de compote, combien de sucre faut-il ? ». Ouvre **[M1]** pour retrouver la version et les lignes utilisées. Les numéros **[1]** renvoient aux sources Internet.

Le [guide de la mémoire permanente](docs/memoire-permanente.md) détaille les droits, la sélection par projet, les modifications depuis le fil, les anciennes versions et les limites de confidentialité. Les [contrôles et mesures](docs/validation-memoire.md) distinguent la recherche locale, la rédaction et la vérification des sources.

## Utiliser l’éditeur de projet dans Dev

[Voir le panneau de code et le suivi des agents](docs/apercus/ide-0.3.0.png) · Capture du diagnostic Windows avec un projet et des événements de démonstration.

**Reprendre une archive Python.** Rouvre le fil où Issou a créé le ZIP. Dans **Dev → Projet et code**, détache d’abord le projet actif si nécessaire. Clique sur **Importer une archive Python**, sélectionne la réponse voulue puis **Choisir le dossier**. Issou contrôle le ZIP et chaque source, crée un sous-dossier `Issou-Python-xxxxxxxx` et rattache ce nouveau projet au fil. Il ouvre `main.py` sans exécuter le code. L’archive reste disponible et un sous-dossier de même nom bloque la copie, même s’il est vide.

**Retrouver un symbole.** Dans le panneau de projet, utilise **Ctrl + Maj + F** ou le menu du projet puis **Rechercher dans les sources**. Tu peux aussi saisir le texte dans le filtre de l’explorateur et appuyer sur **Entrée**. La recherche locale respecte les majuscules et cherche le texte exact, jusqu’à 80 caractères, dans les sources enregistrées et les dossiers autorisés. Elle affiche les 60 premières lignes correspondantes avec le chemin et un extrait. Un clic ouvre la ligne indiquée. Si un brouillon a décalé les lignes, il est conservé et le numéro correspond à la version sur disque. Fermer la fenêtre interrompt la recherche.

1. Choisis **Dev**, sans connexion 3D, puis **Projet et code** en haut de la fenêtre. Clique sur **Nouveau projet** pour créer un dossier ou sur **Ouvrir un dossier** pour reprendre un projet existant. Pour un premier essai, choisis un dossier vide. **Issou peut modifier les vrais fichiers** dès qu’une mission de développement le demande. Conserve une sauvegarde ou un historique de versions des projets importants.
2. Saisis par exemple « Crée un petit programme Rust en console qui convertit des degrés Celsius en Fahrenheit. Utilise uniquement la bibliothèque standard. Ajoute des tests pour 0 et −40 °C. » Active **Raisonnement** pour suivre les interventions des agents. Sur cet exemple, les résultats attendus sont 32 et −40 °F.
3. Dans **Explorateur**, développe les dossiers et utilise **Afficher la suite** au-delà de 100 entrées. Le filtre porte sur les chemins déjà chargés. Ouvre un fichier dans un onglet ou clique sur **+** pour en créer un, par exemple `src/calcul.rs`. Dans le panneau, **Ctrl + N** ouvre aussi la création de fichier. **Ctrl + F** recherche dans le fichier, **Entrée** avance, **Maj + Entrée** recule et **Échap** ferme d’abord la recherche.
4. **Code** affiche le texte. **Correctif** compare le brouillon à la version ouverte ou montre le dernier correctif enregistré. L’aperçu est limité à 2 000 lignes. Conserve le fichier `.patch` fourni par la mission pour consulter le détail complet. **Ctrl + S** enregistre dans le dossier. Si le fichier a changé ailleurs, copie les retouches que tu souhaites préserver avant d’utiliser **Relire le fichier sur disque**. Le conflit empêche l’écrasement automatique.
5. Enregistre tes modifications avant la prochaine demande à Issou. **Contrôles** indique la révision examinée et les résultats disponibles. Clique sur un diagnostic comportant un chemin relatif et un numéro de ligne pour inspecter le code. **Agents** ou **Activité** reprend les étapes du fil.
6. Dans **Terminal**, saisis une commande comme `cargo test --offline`, puis **Entrée**. Pendant son exécution, l’entrée envoie une ligne au programme et le carré arrête la commande. Si des onglets sont modifiés, tu peux choisir la version sur disque ou annuler pour les enregistrer. L’arrêt de la mission d’Issou se fait depuis le fil.

Fais glisser la séparation entre le fil et le projet, ou sélectionne-la au clavier et utilise les flèches gauche et droite. Quand la largeur utile diminue, l’historique se replie. Sous 1 008 pixels d’interface, **Conversation** et le bouton du projet permettent de basculer d’une vue à l’autre. Le menu du nom du projet permet de changer de dossier ou de **Détacher ce projet**. Replier le panneau conserve le projet associé.

Après une vérification réussie, **Essayer le projet** démarre le programme dans une copie temporaire. Issou compare les sources à la révision testée avant le lancement. Le bouton utilise le binaire Rust vérifié ou le point d’entrée Python ou Node du projet. Les données saisies pendant cet essai disparaissent à la fermeture de la copie.

Pour un projet Cargo à plusieurs exécutables, précise par exemple « Lance les tests et vérifie aussi la cible --bin console ». En l’absence de cible explicite, Issou consulte la cible par défaut du manifeste. En cas d’ambiguïté, le bilan indique les noms disponibles.

### Suivre les agents

Active **Raisonnement** dans Working ou Dev. Déplie la ligne d’activité sous le nom d’Issou ou ouvre **Agents** dans l’éditeur pour voir les interventions. Les numéros restent les mêmes pendant la mission. Un seul modèle local traite les étapes à tour de rôle. Il charge uniquement les rôles nécessaires. Dans Chat, Issou reste l’unique interlocuteur.

| Agent | Rôle affiché selon le travail |
| --- | --- |
| Esclave 1 | Orchestrateur. Choisit la prochaine action en fonction des résultats. |
| Esclave 2 | Architecte. Définit les objectifs et les critères de réussite. |
| Esclave 3 | Chercheur. Interroge le Web si la demande et les réglages l’autorisent. |
| Esclave 4 | Développeur en Dev ou analyste en Working. |
| Esclave 5 | Opérateur terminal. Lance les commandes autorisées et relève leur résultat. |
| Esclave 6 | Testeur. Vérifie la compilation et les comportements accessibles. |
| Esclave 7 | Débogueur ou contradicteur. Analyse un échec ou une preuve insuffisante. |
| Esclave 8 | Relecteur ou rédacteur. Examine la proposition ou rédige la synthèse. |
| Esclave 9 | Vérificateur final. Relit les résultats et contrôle les documents demandés. |

En cas d’arrêt, ouvre le bilan de la dernière étape avant de choisir **Reprendre**. Issou compare les fichiers au dernier état connu. Si l’effet d’une commande reste inconnu après interruption, vérifie le résultat sur le projet avant de la relancer.

### Formulaires avec base locale

Dans un projet vide, en **Dev** avec **Raisonnement**, tu peux par exemple écrire « Crée un formulaire graphique Tk de suivi des adhérents avec SQLite. Chaque fiche a un numéro unique, un nom et un groupe. Je veux ajouter et modifier les fiches, rechercher par nom ou numéro, filtrer par groupe et exporter en CSV. Ajoute des tests. »

Si le plan prévoit un module métier, `main.py` et un module de tests, Issou peut utiliser son outil de formulaires. Qwen choisit les colonnes, leurs types, les clés, les actions et les libellés. Issou contrôle ces choix, assemble les trois fichiers Python à partir de composants réutilisables et lance les tests sur une base d’essai. L’outil couvre une table de fiches, des champs texte ou entiers positifs ou nuls, un filtre et un journal de variations facultatif. Pour un projet existant, les modifications passent par les correctifs ordinaires.

Pour conserver les données entre deux utilisations, lance `python main.py` depuis le dossier du projet avec Python et Tk disponibles. **Essayer le projet** utilise une copie jetable. Les bases SQLite personnelles restent exclues des sources analysées.

### Choisir les droits

Le bouton au bouclier indique le niveau actif. Une mission peut demander une autorisation supplémentaire pour une action précise.

| Niveau | Portée et durée |
| --- | --- |
| **Projet autonome** | Par défaut, lecture et écriture dans le projet choisi. Le terminal et les contrôles exécutent les sources dans une copie temporaire isolée. Les fichiers produits uniquement dans cette copie disparaissent après l’essai. |
| **Étendu** | Ajoute les dossiers choisis explicitement. Les accès restent liés au projet et sont révocables dans **Droits du projet**. La copie isolée expose ces textes dans des sous-dossiers nommés @identifiant. Les chemins absolus des imports restent inchangés. |
| **Complet** | Après accord, pour la prochaine mission ou commande uniquement. Une commande hors isolation demande une confirmation distincte et peut modifier le PC avec les droits du compte Windows. Relis la commande et les scripts concernés avant d’accepter. |

Le niveau **Complet** permet aussi de demander un inventaire Windows, la préparation d’outils du catalogue WinGet ou une vérification de pilotes. Pour un pilote, Issou peut ouvrir les mises à jour facultatives après accord. Le choix du pilote et le redémarrage restent à ta charge.

### Préparer les outils de développement

Lors des contrôles sur la copie isolée, Issou vérifie la chaîne active et la compatibilité des versions reconnues.

- **Python** utilise l’interpréteur privé 3.14.11, sans installation globale requise. Issou vérifie d’abord les dépendances disponibles localement. En mode projet, si **Web** est activé et que la demande autorise le réseau, il peut récupérer automatiquement des distributions Python pures pour une [liste limitée de noms publics](src/dev/packages.rs), dont `requests` et `click`. Les autres noms exigent un accord avant leur transmission à PyPI. Les empreintes des fichiers sont vérifiées.
- **Rust** contrôle Cargo et rustc pour Windows x64 MSVC, l’éditeur de liens et le SDK Windows. Il tient compte des déclarations simples `rust-version` et `edition`. Les dépendances du projet doivent déjà être accessibles à Cargo hors ligne.
- **Node.js** vérifie la version de Node et les contraintes simples de `engines.node`. Prépare les modules nécessaires au projet. La détection de Node ne déclenche pas de `npm install`.

Si Rustup, les outils de compilation Visual Studio 2022 avec MSVC et SDK ou Node.js LTS manquent, Issou peut proposer leur installation via WinGet. Il faut **Complet** pour cette mission, **Web** activé et une demande compatible avec le réseau. Vérifie les versions, les empreintes et l’espace disponible avant de cocher les outils voulus dans la demande groupée. Les outils Microsoft peuvent occuper plusieurs Go. Issou ne s’accorde aucun droit administrateur.

Si tous les prérequis sont disponibles après l’accord, Issou les vérifie de nouveau puis poursuit les contrôles dans la même mission. En cas de refus, d’accord partiel, d’interruption ou de version incompatible, lis le diagnostic. Une installation incertaine exige une vérification avant toute nouvelle tentative. Complète le nécessaire puis utilise **Reprendre**, en renouvelant l’accès temporaire si une nouvelle action système est requise.

### Ce que les contrôles couvrent

| Projet reconnu | Contrôles tentés sur la copie |
| --- | --- |
| Rust avec `Cargo.toml` | Compilation et tests Cargo hors ligne, puis lancement du binaire identifié quand il existe. La chaîne Rust et les dépendances nécessaires doivent être disponibles localement. |
| Python | Compilation des sources, découverte des tests `unittest` et essai de `main.py` s’il existe. La préparation des dépendances accepte un sous-ensemble de `requirements.txt` et jusqu’à six distributions Python compatibles, dépendances incluses. |
| Node.js | Détection de Node, exécution des modules de test avec `node:test`, lecture du bilan TAP et essai de `index.js` s’il existe. Les tests CommonJS et ES partagent un processus. Utilise par exemple `calcul.test.js` ou `test/calcul.mjs`. Prévoir Node et les dépendances nécessaires. |

Un autre langage peut être édité et faire l’objet d’une commande manuelle. Les essais graphiques ciblent certaines fenêtres Tkinter et applications Windows dont les contrôles sont accessibles au pilote. Vérifie le bilan sur la révision concernée. Un test généré qui passe ne démontre pas à lui seul que toute l’application répond au besoin.

Le mode projet s’adresse à de petits ensembles de sources. L’analyse s’arrête au-delà de 6 000 entrées ou à partir de 24 Mio de sources. Un fichier texte est limité à 1 Mio. Les fichiers binaires, les chemins protégés, certains caches et les liens sont écartés. Un fichier dont les fins de ligne sont mixtes s’ouvre en lecture seule. Si le projet est volumineux, ouvre le sous-dossier utile.

## Essayer la vis en Python

1. Choisis **Dev**, détache le projet s’il y en a un, coupe le Web pour cet essai et active **Raisonnement**. Le bouton indique **Multi-agents**. Laisse la connexion **3D** vide.
2. Envoie « Crée une animation 3D d’un vis ». Ouvre les sources, clique sur **Tester**, puis **Lancer l’animation**. Glisse la souris pour pivoter, utilise la molette pour zoomer, **Espace** pour faire une pause et **Échap** pour fermer la fenêtre.
3. Dans le même fil, envoie « Fais-la tourner deux fois plus vite ». L’ancienne version reste disponible. Un nouveau programme peut être créé dans ce fil en commençant par « Crée un nouveau projet ».

Pour les vis et les ressorts simples, Qwen définit les paramètres d’une scène. L’application assemble le programme et fournit son moteur Python 3D, ses tests et son guide dans le ZIP. Les autres demandes de programmation passent par la génération de code générale. L’animation de la conversation est indépendante de la fenêtre Python.

[Projet testé avec la 0.3.0](docs/exemples/vis-0.3.0-9b.zip) · [Capture du résultat](docs/apercus/vis-0.3.0.png) · [Aperçu animé de la vis](docs/apercus/vis-3d.mp4) · [Vis à 45 tr/min](docs/exemples/vis-9b.zip) · [Vis à 90 tr/min](docs/exemples/vis-9b-x2.zip) · [Ressort en compression](docs/exemples/ressort-9b.zip) · [Aperçu de Working avec les agents](docs/apercus/working-equipe.png)

## Créer et modifier une scène

Blender et Unreal Editor sont facultatifs. Ils doivent déjà être installés pour leurs fonctions respectives. [Voir la fenêtre Connexions 3D](docs/apercus/connexions.jpg).

1. Dans Working ou Dev, cliquer sur **3D → Créer avec Blender**. Demander par exemple « Crée une tour de guet en bois, quatre poteaux de trois mètres et un toit en pente rouge ». Issou travaille dans une scène indépendante et propose un aperçu PNG, un fichier Blender et un GLB.
2. Dans **3D**, choisir l’éditeur et ouvrir une scène ou un projet de confiance. Pour une fenêtre déjà ouverte, dérouler **Projet déjà ouvert** et suivre l’indication propre à l’éditeur. Unreal a besoin de ses extensions Python et d’édition. Le bouton **Actualiser** retrouve les sessions.
3. Sélectionner la cible avant de demander une opération, par exemple « Donne une teinte chaude aux trois lumières sélectionnées ». Lire la proposition avant de cliquer sur **Appliquer**. Après changement de sélection ou de projet, refaire l’aperçu.
4. Pour passer de Blender à Unreal, utiliser le GLB autonome puis vérifier l’échelle et les matériaux avant d’enregistrer le niveau. Conserver une copie du projet. Les imports Unreal peuvent créer des ressources dans `/Game/IssouAI/` et leur annulation n’est pas garantie. Tu peux essayer avec [la tour du 9B](docs/exemples/tour-9b.glb) ou [la tour de référence](docs/exemples/tour-temoin.glb).

La connexion agit par commandes définies pour les objets, transformations, matériaux, lumières et échanges GLB. Le modèle ne reçoit pas de console Python libre dans l’éditeur. Une scène connectée suspend la recherche web. La session expire après huit heures et peut être fermée avant.

## Données, Internet et entretien

- Les messages sont traités par le modèle local. **Web** est activé au départ. Pour chaque demande d’information, Issou prépare localement des mots-clés publics et lance ses recherches sans fenêtre d’autorisation. Une consigne comme « sans Internet » coupe les recherches du message. Les calculs simples, les reformulations et les résumés purement locaux restent sur le PC. Si aucun terme sûr ne subsiste, Issou signale qu’il ne peut pas vérifier l’information. Les autorisations des autres outils sont conservées. Le filtrage ne garantit pas l’anonymat. Désactiver **Web** pour un dossier confidentiel. Le [service Exa](https://exa.ai/docs/get-started/exa-mcp) reçoit la requête et l’adresse réseau. Les sites ouverts voient également cette adresse. L’accès sans compte est soumis à [ses conditions et quotas](https://exa.ai/terms).
- **Paramètres → Général → Données locales → Ouvrir** donne accès à `%LOCALAPPDATA%\IssouAI`. On y trouve notamment `issou.sqlite3`, les projets, documents, créations, le Python privé et les rapports `installation-*.json`. L’historique reste lisible par le compte Windows. Fermer l’application avant de sauvegarder ce dossier.
- Les fichiers du projet restent dans le dossier que tu as choisi. Dans le profil local, Windows protège les droits du projet, le journal des changements et l’index de 12 onglets au maximum par projet. Cet index contient les chemins relatifs et l’onglet actif. À la réouverture, l’éditeur relit les fichiers encore accessibles. Les modifications non enregistrées restent en mémoire pendant les changements d’onglet et de fil. Enregistre-les avant de quitter.
- Pour limiter l’espace utilisé, conserve uniquement les modèles dont tu as besoin. Les essais du mode projet recopient temporairement les sources retenues. Il faut plus de 500 Mo libres en plus du volume de ces sources pour préparer une copie. Les outils de compilation peuvent en demander davantage. Les exports, archives et autres livrables enregistrés dans le profil occupent aussi de la place.
- L’installation standard se trouve dans `%LOCALAPPDATA%\Programs\IssouAI`. Les dossiers `application` et `modeles` sont séparés. La maintenance compare le manifeste de l’application active avec le paquet ouvert. Elle bloque une réinstallation de même version et un retour en arrière. Les poids valides restent sur place lors de la mise à jour.
- Le retrait depuis les applications Windows conserve les créations et propose séparément de retirer les modèles téléchargés. Le modèle d’un autre logiciel reste à sa place.

## Reproduire la fabrication

Prévois Windows x64, Rust stable compatible avec l’édition 2024 et la cible MSVC, le SDK Windows, les redistribuables VC143 de Visual Studio 2022 et Python 3.11 ou plus récent via `py -3` pour les outils de livraison. Les tests utilisent aussi Node.js avec `node:test`, Git pour l’épreuve Rust et PyMuPDF pour les rapports. Les dépendances de compilation sont verrouillées dans `Cargo.lock`. Une reconstruction peut utiliser plusieurs Go de cache Cargo.

### Construire et vérifier les fichiers

Depuis la racine du dépôt, ces commandes PowerShell réutilisent les dépendances et l’archive Python en cache. [Le script de fabrication](tools/fabriquer.ps1) écrit toujours dans `target\candidat`, même sans `-Candidat`. Il compile le chat, l’intègre au paquet, compile l’installateur avec `bundle`, écrit le relevé SHA-256 et appelle le vérificateur.

```powershell
.\tools\fabriquer.ps1 -HorsLigne -Candidat -Moteur 'D:\Issou\runtime'
```

Pour revérifier une paire existante sans la reconstruire ni la lancer, choisis la commande correspondant au dossier.

```powershell
py -3 -B tools/verifier_livraison.py --candidat   # target\candidat
py -3 -B tools/verifier_livraison.py              # dist
```

Le [vérificateur](tools/verifier_livraison.py) examine les fichiers attendus, les empreintes, les exécutables Windows, les icônes et le contenu du paquet. Il compare notamment l’application embarquée à celle du dossier. Les essais de fonctionnement se lancent séparément.

Sur un poste sans cache, omets `-HorsLigne` pour récupérer les dépendances et l’archive Python vérifiée. Remplace le chemin d’exemple de `-Moteur` par celui du dossier contenant le sous-dossier `moteur` conforme au [manifeste](resources/llama-b13605.sha256). Sans ce paramètre, le script utilise `ISSOU_MODELS` ou, à défaut, le chemin relatif de `resources/developpement.txt`. Ce fichier reste ignoré par Git. Pour les essais 9B, prévois aussi le dossier `modeles` à côté de `moteur`. Le paramètre `-Redist` permet d’indiquer le dossier VC143 conforme aux [empreintes attendues](resources/vc143.sha256).

Le dossier donné à `-Moteur` contient aussi `licences/llama.cpp-MIT.txt`, `licences/LICENSE-LLVM-OpenMP` et `licences/Qwen3.5-9B-APACHE-2.0.txt`. Conserve les textes originaux des composants référencés dans [les mentions de distribution](resources/Composants.txt). La fabrication du paquet ne nécessite aucun modèle GGUF.

```powershell
.\tools\fabriquer.ps1 -Candidat -Moteur 'D:\Issou\runtime' -Redist 'D:\Issou\Microsoft.VC143.CRT'
```

### Tests automatiques

Dans une session PowerShell dédiée aux essais, reprends les options Rust de la fabrication pour éviter de multiplier les caches. La commande Cargo ci-dessous laisse de côté les tests marqués `#[ignore]`. Le test de publication utilise des dossiers temporaires.

```powershell
$env:CARGO_ENCODED_RUSTFLAGS = (('--remap-path-prefix=' + [IO.Path]::GetFullPath($HOME) + '=~/'), '-Ctarget-feature=+crt-static' -join [char]31)
cargo test --locked --offline --release -j 1 --lib -- --test-threads=1
node --test ui/chat/planning.test.js ui/chat/planning-forms.test.js
node --test ui/chat/activity.test.js ui/chat/energy.test.js ui/chat/dev.test.js ui/chat/preferences.test.js ui/chat/memory.test.js ui/chat/sources.test.js ui/chat/gm.test.js ui/installer/installer.test.js tests/installer_motion.test.js
py -3 -B -m unittest discover -s tests -p 'test_*.py'
py -3 -B tests/test_rapports_diagnostic.py
py -3 -B tests/test_form_data.py
py -3 -B tests/test_form_view.py
py -3 -B tests/test_form_checks.py
```

### Épreuves réelles et contrôles ciblés

Le test 4B utilise le moteur local et un profil temporaire distinct. Il télécharge 2,74 Go depuis Hugging Face, vérifie le fichier, lance les trois contrôles de l’installateur et retire la copie temporaire à la fin de l’essai. L’option `--offline` concerne uniquement Cargo.

```powershell
cargo test --locked --offline --release -j 1 --test qualification_4b -- --ignored --nocapture
```

Les épreuves A, B et C utilisent le **9B local** et le binaire Rust de tests compilé sur la révision à qualifier. Elles peuvent ouvrir des fenêtres. Libère le moteur, conserve la même session PowerShell et exécute les épreuves une par une.

```powershell
cargo test --locked --offline --release -j 1 --lib animation_quatre_demandes_9b -- --ignored --test-threads=1 --nocapture
cargo test --locked --offline --release -j 1 --lib qualification_b_rust -- --ignored --test-threads=1 --nocapture
cargo test --locked --offline --release -j 1 --lib qualification_c_stocks -- --ignored --test-threads=1 --nocapture
```

| Épreuve | Parcours |
| --- | --- |
| A · [Python](src/dev/tests.rs) | Créer puis faire évoluer une animation 3D de vis sur quatre demandes, contrôler les archives et ouvrir les fenêtres Tk. |
| B · [Rust](src/app/qualification.rs) | Reprendre un convertisseur existant sous Git, le corriger et le vérifier après rechargement du modèle. |
| C · [Stocks](src/app/qualification.rs) | Créer une application Tk avec SQLite et tests puis contrôler les mouvements, les données et le CSV. Le scénario précise les interfaces attendues. |

Vérifie dans chaque sortie que le test nommé a réellement été exécuté. Pour un contrôle plus ciblé, remplace son nom en gardant `--ignored`. Les variantes `import_wheel_locale_sans_python_global`, `node_sur_disque`, `cargo_deux_cibles_reelles` et `boucle_reelle_echec_et_rectification` exercent respectivement une dépendance Python locale, Node, un projet Cargo à deux binaires et la correction après un échec. Les essais qui simulent le catalogue WinGet ne valident pas une installation système réelle.

### Parcours des exécutables

Lance chaque diagnostic depuis la racine dans son profil séparé. Exemple pour le panneau Dev et le pilote de l’installateur, à exécuter successivement.

```powershell
$application = (Get-Item -LiteralPath '.\target\candidat\IssouAIV0.5.0[BETA].exe').FullName
$installateur = (Get-Item -LiteralPath '.\target\candidat\IssouInstallV0.5.0.exe').FullName
Start-Process -FilePath $application -ArgumentList '--diagnostic-ui','--essai-ide' -Wait
Start-Process -FilePath $installateur -ArgumentList '--diagnostic-ui','--essai-pilote' -Wait
```

Conserve toujours `--diagnostic-ui` pour ces parcours. Lis `resultat.json` et les captures du profil correspondant sous `target\diagnostics\app-…` ou `target\diagnostics\installer-…`.

| Programme | Option en plus de `--diagnostic-ui` | Ce que le diagnostic contrôle |
| --- | --- | --- |
| Application | Aucune | Affichage, réglages, animations, historique et exports de démonstration. |
| Application | `--essai-repondre` | Clic pendant la réflexion du 9B, délai jusqu’au premier texte, retour du raisonnement au message suivant et relecture du fil. |
| Application | `--essai-gm` | Activation, palette, zoom, profils, restauration et diagnostic d’une vraie réponse locale. |
| Application | `--essai-debit-gm` | Débit sur cinq paires de réponses avec et sans tableau de bord, après chauffe. |
| Application | `--essai-ide` | Onglets, conflit d’écriture, terminal et tailles de fenêtre. L’activité des agents et le diagnostic de navigation sont simulés. |
| Application | `--essai-planning` | Agenda et dialogue locaux, tâches, refus, application, annulation et fenêtres compactes à 150 %. Le clic sur la notification est simulé. |
| Application | `--conversation` | Réponse du 9B, arrêt en cours de génération et rappel du contexte local. |
| Application | `--essai-vis` | Parcours Dev de l’animation Python. |
| Application | `--essai-fonctions` | Chat, Working avec recherche publique sur Exa et trois exports, puis Dev direct. Ce parcours demande une connexion Internet. |
| Application | `--scene-visible` ou `--mesure-scene` | Affichage de l’animation ou mesure de ses performances. |
| Installateur | Aucune | Dix scènes, zoom, pause et reprise des animations. Le transfert et la fin sont simulés. |
| Installateur | `--essai-pilote` | Paquet réel, 9B emprunté en lecture seule, trois réponses et raccourci isolé. Le pilote s’arrête si les poids manquent. Il ne valide ni le 27B ni l’ouverture normale du chat. |

Une fois l’essai pilote terminé et le moteur libre, le [test du premier démarrage](tests/test_demarrage_installe.ps1) accepte le nom du dossier `installer-…` via `-Pilote`. Il contrôle l’empreinte de l’application extraite, initialise un profil local séparé et reproduit les signaux Windows de l’installateur. Il attend l’accusé de la fenêtre et du moteur, puis ferme uniquement son processus d’essai. Ce test n’inscrit rien dans la liste des programmes Windows.

Pour mesurer les réponses à trois niveaux de difficulté sur le modèle local, lance le test Rust `qualite_reponses_locales` comme les épreuves A à C. Relis les réponses aussi bien que les mesures de temps, de longueur et de jetons. Les assertions portent sur quelques valeurs de référence et ne vérifient pas tous les faits.

Pour comparer les exports d’un diagnostic réussi, passe le dossier `app-…` complet à `py -3 -B tests/test_rapports_diagnostic.py`. Le comparateur confronte le contenu Markdown, HTML et PDF, y compris les adresses coupées sur plusieurs lignes dans le PDF et les cibles cliquables présentes.

### Conditions de publication

La préversion GitHub permet de tester l’installateur. La promotion d’une version de référence dans `dist` exige des contrôles sur le candidat final et une **installation normale sur le PC cible**, ainsi qu’un essai de réparation et un redémarrage de l’application hors ligne. Le [script de publication](tools/promouvoir.py) attend un rapport JSON UTF-8. Son aide `py -3 -B tools/promouvoir.py --help` décrit la structure à renseigner avec les mesures réelles.

- Indique `profil` égal à `candidat`, `modele` égal à `9B`, la `version` de l’inventaire et dans `sha256` l’empreinte SHA-256 des octets de `target\candidat\SHA256SUMS.txt` en minuscules. Une nouvelle compilation peut invalider le rapport.
- Renseigne les huit entrées de `controles` selon les essais effectivement réalisés. Le script exige la réussite de `hors_ligne`, `installateur`, `python`, `rust`, `stocks`, `windows_propre`, `reparation` et `relance_hors_ligne`.
- Dans `cible`, reprends l’objet du rapport `installation-*.json` du PC Radeon pour les deux exécutables concernés. Il faut la même édition, les deux empreintes correspondantes, **Qwen 3.8 27B** sans poids empruntés, Vulkan sur RX 7900 XT, les trois essais validés dans l’ordre et l’ouverture confirmée. Le moteur doit avoir confirmé sa fenêtre (`contexte_confirme` à `true` et `contexte_demande` identique à `contexte`, de 4 096 ou 8 192 jetons). N’ajoute aucun identifiant Windows, chemin personnel ni extrait de conversation.

Après qualification seulement, ferme les exécutables de `dist`, puis utilise `py -3 -B tools/promouvoir.py --rapport target/qualification.json` et contrôle le résultat avec `py -3 -B tools/verifier_livraison.py`. L’outil vérifie le rapport et le paquet sans rejouer les essais. Il déplace ensemble les deux exécutables, l’inventaire, les mentions et les empreintes. Il conserve la version précédente sous `target\promotion`. L’option `--recuperer` répare une publication interrompue et `--restaurer` rétablit la paire précédente si elle est encore disponible.

Une compilation simple de l’installateur sans la fonctionnalité `bundle` ne contient aucun paquet. Les sorties de `dist` et `target` sont locales et ignorées par Git. Pour économiser l’espace disque, réutiliser le cache de compilation et l’archive Python vérifiée. Un nettoyage intégral de `target` supprimerait aussi les sauvegardes de publication et les profils d’essai.

## Signaler un problème

Indique la version d’Issou.AI, les étapes à reproduire avec des données fictives et le résultat attendu. Les signalements sur GitHub sont publics. Garde tes bases de données, journaux et conversations sur ton PC. Vérifie les noms, chemins et rendez-vous visibles sur les captures avant de les joindre.

<p align="center">
  <img src="resources/panda.png" width="54" alt=""><br>
  <strong>Issou.AI　·　Donj Dev</strong><br>
  <a href="https://github.com/Donj63000/IssouAI/releases">Toutes les versions</a> ·
  <a href="resources/Composants.txt">Composants et licences</a> ·
  <a href="https://github.com/Donj63000/IssouAI/issues">Signaler un problème</a>
</p>
