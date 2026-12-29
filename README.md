<p align="center">
  <img src="docs/apercus/issou.png" alt="Issou.AI, l’assistant local de Donj Dev pour Windows x64" width="100%">
</p>

<p align="center">
  <strong>Pose une question, prépare un rapport ou crée un programme en français.</strong><br>
  Avec Issou.AI, Qwen tourne sur ton PC et reste disponible hors ligne.
</p>

<p align="center">
  <a href="https://github.com/Donj63000/IssouAI/releases/download/v0.4.0-beta/IssouInstallV0.4.0.exe"><img src="docs/apercus/installer.svg" alt="Installer Issou.AI 0.4.0 bêta pour Windows x64" width="290"></a>
  <a href="https://github.com/Donj63000/IssouAI/archive/refs/heads/main.zip"><img src="docs/apercus/sources.svg" alt="Télécharger les sources 0.5.0 bêta avec Planning au format ZIP" width="290"></a>
</p>

<p align="center">
  <a href="https://github.com/Donj63000/IssouAI/releases/download/v0.4.0-beta/IssouAI-apercu.mp4">Démo&nbsp;de&nbsp;23&nbsp;s</a> ·
  <a href="#installation">Installer</a> ·
  <a href="#les-modes-de-travail">Exemples</a> ·
  <a href="#planning">Planning</a> ·
  <a href="#confidentialité">Confidentialité</a> ·
  <a href="#compiler">Compiler</a>
</p>

**Quelle version choisir ?** L’[installateur Windows 0.4.0 bêta](https://github.com/Donj63000/IssouAI/releases/tag/v0.4.0-beta) inclut Chat, Working et Dev. Pour essayer le **Planning**, utilise les [sources 0.5.0 bêta](#compiler) de la branche `main`. Le ZIP contient le code à compiler.

## Comment ça marche ?

Au premier message, Issou charge le modèle que tu as installé. Il lui fournit ta demande, les éléments utiles de la conversation et, si tu en joins, des passages de tes documents. Le moteur **llama.cpp** calcule la réponse sur ton PC et l’affiche au fur et à mesure. Le premier message peut donc prendre plus de temps que les suivants.

**Pour essayer hors ligne**, choisis **Chat et recherches**, désactive **Web** sous la zone de saisie et envoie ce message avec **Entrée**.

> Transforme cette note en liste de courses pour quatre personnes. Pour deux personnes, il me faut 150 g de riz, 2 œufs et 1 poivron.

Vérifie que la réponse donne **300 g de riz, 4 œufs et 2 poivrons**. Dans le même fil, écris « Et pour six personnes ? ». Issou retrouve la recette dans la conversation. Pour changer de sujet, ouvre un nouveau fil avec **Ctrl + N**.

<p align="center">
  <a href="docs/apercus/accueil-040.png"><img src="docs/apercus/accueil-040.png" width="100%" alt="Accueil de la version 0.4.0 avec les trois modes et les boutons Web et Raisonnement sous le message"></a>
</p>

> [!IMPORTANT]
> **Web est activé par défaut.** Pour une question d’actualité, Issou peut lancer une recherche sans demander d’accord supplémentaire. Coupe **Web avant l’envoi** si tu travailles sur un sujet confidentiel. [Voir les données transmises](#confidentialité).

<a name="installation"></a>

## Installer Issou sur Windows

1. **Télécharge l’[installateur Windows x64](https://github.com/Donj63000/IssouAI/releases/download/v0.4.0-beta/IssouInstallV0.4.0.exe)** et ferme Issou s’il est déjà ouvert. Windows peut proposer l’installation de WebView2, le composant qui affiche l’interface.
2. **Choisis un modèle.** L’installateur examine la mémoire et l’espace disponible. Si tu hésites, commence par le modèle conseillé sur ton PC.
3. **Clique sur Installer et ouvrir.** Issou télécharge uniquement le modèle choisi depuis Hugging Face, vérifie son empreinte et lui fait passer trois essais. Si le transfert s’interrompt, relance l’installateur avec le même dossier et le même modèle.

<a name="modeles"></a>

| Modèle | Taille et usage conseillé |
| :--- | :--- |
| [Qwen 3.5 **4B**](https://huggingface.co/unsloth/Qwen3.5-4B-GGUF) | **2,74 Go** · Questions courtes et reformulation sur un PC avec peu de mémoire |
| [Qwen 3.5 **9B**](https://huggingface.co/unsloth/Qwen3.5-9B-GGUF) | **5,68 Go** · Conversations, recherche et rédaction au quotidien |
| [Qwen 3.8 **27B**](https://huggingface.co/unsloth/Qwen3.8-27B-GGUF) | **16,56 Go** · Analyse et code sur un PC avec davantage de mémoire |

Ces tailles correspondent au fichier du modèle. Prévois aussi de la place pour l’application, son moteur et les fichiers temporaires. Tu pourras changer de modèle dans **Paramètres → Général → Modèle local**.

<p align="center">
  <a href="docs/apercus/installer-modeles.png"><img src="docs/apercus/installer-modeles.png" width="49%" alt="Choix du modèle selon la mémoire du PC"></a>
  <a href="docs/apercus/installer-maintenance.png"><img src="docs/apercus/installer-maintenance.png" width="49%" alt="Options de mise à jour et de désinstallation"></a>
</p>

<details>
<summary><strong>Vérifier le téléchargement, mettre à jour ou utiliser l’EXE seul</strong></summary>

Les exécutables ne sont pas signés. Windows peut indiquer un éditeur inconnu. Depuis ton dossier de téléchargement, exécute la commande correspondant à ton fichier dans PowerShell et compare le résultat aux [empreintes SHA-256 publiées](https://github.com/Donj63000/IssouAI/releases/download/v0.4.0-beta/SHA256SUMS.txt).

```powershell
Get-FileHash -Algorithm SHA256 -LiteralPath '.\IssouInstallV0.4.0.exe'
Get-FileHash -Algorithm SHA256 -LiteralPath '.\IssouAI-v0.4.0-beta.exe'
```

**Mise à jour.** Ouvre le dernier installateur. Le bouton **Mettre à jour** apparaît si la version proposée est plus récente. Tu peux conserver ton modèle. Lors de la désinstallation, le retrait des modèles est un choix séparé.

L’[application seule](https://github.com/Donj63000/IssouAI/releases/download/v0.4.0-beta/IssouAI-v0.4.0-beta.exe) suppose que tu disposes déjà de WebView2, du moteur llama.cpp b13605 pour Windows Vulkan et des poids compatibles. Place les dossiers `moteur` et `modeles` à côté de l’EXE. Pour une première installation ou pour les outils Python de Dev, privilégie l’installateur.

</details>

## Les modes de travail

### Chat et recherches

> Compare les deux versions de ce texte. Quelles obligations ont changé ? Cite chaque passage concerné.

Joins tes fichiers avec le trombone. Issou accepte jusqu’à six fichiers de texte ou de code UTF-8 de 2 Mo chacun. Sur un long document, précise la section à examiner. Issou peut ne lire que les extraits pertinents.

Pour une recherche publique, active **Web** et précise le sujet, la date ou la version. Ouvre **Sources** pour distinguer une page consultée d’un extrait du moteur de recherche. Vérifie le passage qui justifie la réponse.

### Working · Rédiger un rapport

> Prépare une note d’une page sur l’évolution de la hauteur de la tour Eiffel. Ajoute une chronologie et les liens vers tes sources.

Active **Web** pour cette recherche. Dans **Documents**, choisis **PDF**, **HTML**, **Markdown** ou plusieurs formats. Déplie la ligne d’activité pour suivre le travail. Tu peux demander une correction dans le même fil ou refaire un export depuis la réponse.

[Voir un rapport d’exemple en PDF](docs/exemples/working-0.3.0-9b.pdf) · [Lire sa version Markdown](docs/exemples/working-0.3.0-9b.md)

### Dev · Créer ou modifier un programme

> Crée un convertisseur Celsius → Fahrenheit en Python. Ajoute des tests pour 0 °C et −40 °C.

**Sans dossier ouvert**, Issou peut produire une [archive Python](docs/exemples/convertisseur-9b.zip). Ouvre les sources, puis utilise **Tester**. Les deux valeurs attendues sont 32 °F et −40 °F.

**Avec un projet**, passe par **Dev → Projet et code → Ouvrir un dossier**. Issou peut modifier les vrais fichiers de ce dossier. Pour un premier essai, travaille sur une copie ou enregistre tes changements dans Git. Les tests ordinaires utilisent une copie temporaire isolée. Lis les commandes avant d’autoriser une exécution hors isolation.

<p align="center">
  <a href="docs/apercus/working-equipe.png"><img src="docs/apercus/working-equipe.png" width="46%" alt="Working avec Raisonnement activé et le sélecteur Documents"></a>
  <a href="docs/apercus/ide-0.3.0.png"><img src="docs/apercus/ide-0.3.0.png" width="52%" alt="Éditeur Dev avec les sources d’un projet de démonstration et le suivi des agents"></a>
</p>

**Que fait le bouton Raisonnement ?** Dans Working et Dev, il active le mode **Multi-agents**. Les agents se relaient sur un seul modèle pour préparer un plan, réaliser la tâche et vérifier le résultat. En **Direct**, Issou commence par une première proposition et garde accès aux outils. Chat conserve un seul assistant.

[Suivre les agents](docs/utilisation.md#suivre-les-agents) · [Choisir les droits du projet](docs/utilisation.md#choisir-les-droits) · [Essayer la 3D avec Blender ou Unreal](docs/utilisation.md#créer-et-modifier-une-scène)

<a name="planning"></a>

## Planning · Organiser ta semaine

**Disponible dans les sources 0.5.0 bêta.** Ouvre **Planning** depuis l’accueil ou la barre latérale. Utilise **Ajouter** pour saisir une tâche ou un rendez-vous à la main, même sans modèle. Pour le faire par écrit, ouvre **Conversation** et essaie cet échange.

| Ce que tu écris | Ce que fait Issou |
| --- | --- |
| « Demain à 11 h, j’ai tennis. » | Il te demande combien de temps prévoir. |
| « 30 minutes » | Il propose le créneau de 11 h à 11 h 30. Tu peux encore le corriger ou le refuser. |
| « Oui » | Il enregistre la séance. Vérifie-la dans **Jour** ou **Semaine**. |

<p align="center">
  <a href="docs/apercus/planning-050.png"><img src="docs/apercus/planning-050.png" width="100%" alt="Agenda de démonstration après confirmation. La séance de tennis figure à gauche et le dialogue apparaît à droite."></a>
</p>

Une demande complète peut être enregistrée directement si le créneau est libre. Les suppressions et réorganisations passent par un aperçu à confirmer. Dans **À placer**, donne une durée à tes tâches, puis clique sur **Organiser la semaine** pour examiner la répartition proposée.

Le Planning utilise l’agenda de ce PC, sans recherche Web ni synchronisation avec un calendrier externe. Les rappels après fermeture nécessitent une installation compatible et les autorisations Windows. Vérifie leur fonctionnement sur ton poste avant de compter dessus.

[Guide du Planning](docs/planning.md) · [Rappels](docs/rappels-planning.md) · [Voix en français](docs/voix-planning.md) · [Essais et limites](docs/validation-planning.md)

## Confidentialité

| Fonction | Où vont les données ? |
| --- | --- |
| **Réponse de Qwen** | Le moteur llama.cpp exécute le modèle sur ton PC, sur le processeur ou avec l’accélération Vulkan. Un seul modèle est chargé à la fois. |
| **Recherche Web** | Issou prépare les termes sur le PC et les transmet à [Exa](https://exa.ai/docs/get-started/exa-mcp). Exa et les sites consultés voient ton adresse réseau. Le filtrage ne garantit pas l’anonymat. |
| **Historique et mémoire** | Le profil Windows conserve conversations, brouillons et agenda. Tu choisis les dossiers accessibles à la [mémoire permanente](docs/memoire-permanente.md). |
| **Réseau** | L’installation, l’ajout d’un modèle et certains outils nécessitent Internet. Désactiver Web coupe les recherches automatiques. Les téléchargements restent possibles. |

**Pour faire une sauvegarde**, ouvre **Paramètres → Général → Données locales → Ouvrir**, puis ferme Issou et copie le dossier `%LOCALAPPDATA%\IssouAI`. Les fichiers de tes projets restent dans leurs propres dossiers. Les données locales sont lisibles par ton compte Windows.

<a name="compiler"></a>

## Lancer une compilation locale

Sur **Windows x64**, prévois Git, Rust stable avec la cible MSVC, les outils de compilation Visual C++, le SDK Windows et WebView2. Ferme Issou avant le lancement. La version installée et celle du dépôt utilisent le même profil Windows.

```powershell
git clone https://github.com/Donj63000/IssouAI.git
Set-Location IssouAI
cargo run --locked --bin IssouAI
```

Si tu as téléchargé le ZIP, extrais-le et lance seulement la dernière commande dans le dossier contenant `Cargo.toml`. Tu peux déjà utiliser le Planning manuel. Pour discuter avec Qwen, [configure le moteur et les poids du modèle](docs/fabrication.md#activer-le-chat-local-avec-le-9b). Ces fichiers sont distribués séparément.

<details>
<summary><strong>Comment le code est-il organisé ?</strong></summary>

L’[interface WebView2](ui/chat/) envoie ta demande à l’[application Rust](src/app.rs). Le [module de dialogue](src/agent.rs) prépare le contexte et les outils. Le [moteur local](src/runtime.rs) charge Qwen et renvoie la réponse au fil de sa génération.

Le [Planning](src/planning/) suit un parcours distinct. Les commandes simples peuvent être traitées directement. Pour une formulation plus libre, Qwen propose une action que l’application vérifie avant de modifier l’agenda.

[Installateur](src/install.rs) · [Stockage local](src/storage.rs) · [Recherche Web](src/search.rs) · [Intégrations 3D](integrations/)

</details>

## Documentation

- [Guide d’utilisation](docs/utilisation.md) · [Instructions et mémoire](docs/utilisation.md#régler-les-réponses-et-retrouver-le-contexte) · [Administration du modèle](docs/mode-gm.md)
- [Fabrication de l’installateur](docs/fabrication.md#reproduire-la-fabrication) · [Tests automatiques](docs/fabrication.md#tests-automatiques) · [Diagnostics Windows](docs/fabrication.md#parcours-des-exécutables)
- [Version 0.4.0 bêta](docs/version-0.4.0-beta.md) · [Version 0.2.0 bêta](docs/version-0.2.0-beta.md) · [Illustrations](docs/illustrations.md)

## Signaler un problème

Indique la version d’Issou.AI, les étapes à reproduire avec des données fictives et le résultat attendu. Les signalements sur GitHub sont publics. Garde tes bases de données, journaux et conversations sur ton PC. Vérifie les noms, chemins et rendez-vous visibles sur les captures avant de les joindre.

<p align="center">
  <img src="resources/panda.png" width="54" alt=""><br>
  <strong>Issou.AI　·　Donj Dev</strong><br>
  <a href="https://github.com/Donj63000/IssouAI/releases">Toutes les versions</a> ·
  <a href="resources/Composants.txt">Composants et licences</a> ·
  <a href="https://github.com/Donj63000/IssouAI/issues">Signaler un problème</a>
</p>
