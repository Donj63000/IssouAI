# Compiler et tester Issou.AI sous Windows

[Accueil du projet](../README.md) · [Fabriquer l’installateur](#reproduire-la-fabrication) · [Tests automatiques](#tests-automatiques) · [Diagnostics Windows](#parcours-des-exécutables) · [Publication](#conditions-de-publication)

## Ouvrir l’application depuis les sources

Sur Windows x64, installe Git, Rust stable avec la cible MSVC et les outils de compilation Visual C++ avec le SDK Windows. L’interface utilise WebView2. Ferme l’instance installée avant de lancer celle du dépôt. Les deux utilisent le profil Windows `%LOCALAPPDATA%\IssouAI`. Si tu veux garder des données séparées, utilise un autre compte Windows.

```powershell
git clone https://github.com/Donj63000/IssouAI.git
Set-Location IssouAI
cargo run --locked --bin IssouAI
```

Si tu as déjà le dépôt ou le ZIP extrait, commence dans le dossier contenant `Cargo.toml` et exécute seulement la dernière ligne. Cargo récupère les dépendances manquantes au premier lancement. Tu peux ouvrir le Planning et saisir des événements à la main sans télécharger de modèle.

### Activer le chat local avec le 9B

Le projet ne contient ni le moteur compilé ni les poids. Pour la configuration de développement avec `ISSOU_MODELS`, prépare cette structure dans un dossier de ton choix.

```text
D:\Issou\runtime\
├── moteur\
│   ├── llama-server.exe
│   └── … autres fichiers du manifeste Vulkan b13605
└── modeles\
    └── Qwen3.5-9B-Q4_K_M.gguf
```

Vérifie les fichiers du moteur avec le [manifeste](../resources/llama-b13605.sha256) et le nom, l’adresse de téléchargement et l’empreinte des poids dans le [catalogue](../src/model.rs). Le dossier d’une installation Windows standard a une autre organisation. Son moteur se trouve dans `application\moteur`.

```powershell
$env:ISSOU_MODELS = 'D:\Issou\runtime'
cargo run --locked --bin IssouAI
```

Pour les outils Python du mode Dev, conserve l’archive intacte `target\python-3.14.11-amd64.zip`. Le script de fabrication la récupère et vérifie son empreinte lorsqu’il a accès à Internet.

## Reproduire la fabrication

Prévois Windows x64, Rust stable compatible avec l’édition 2024 et la cible MSVC, le SDK Windows, les redistribuables VC143 de Visual Studio 2022 et Python 3.11 ou plus récent via `py -3` pour les outils de livraison. Les tests utilisent aussi Node.js avec `node:test`, Git pour l’épreuve Rust et PyMuPDF pour les rapports. Les dépendances de compilation sont verrouillées dans `Cargo.lock`. Une reconstruction peut utiliser plusieurs Go de cache Cargo.

### Construire et vérifier les fichiers

Depuis la racine du dépôt, ces commandes PowerShell réutilisent les dépendances et l’archive Python en cache. [Le script de fabrication](../tools/fabriquer.ps1) écrit toujours dans `target\candidat`, même sans `-Candidat`. Il compile le chat, l’intègre au paquet, compile l’installateur avec `bundle`, écrit le relevé SHA-256 et appelle le vérificateur.

```powershell
.\tools\fabriquer.ps1 -HorsLigne -Candidat -Moteur 'D:\Issou\runtime'
```

Pour revérifier une paire existante sans la reconstruire ni la lancer, choisis la commande correspondant au dossier.

```powershell
py -3 -B tools/verifier_livraison.py --candidat   # target\candidat
py -3 -B tools/verifier_livraison.py              # dist
```

Le [vérificateur](../tools/verifier_livraison.py) examine les fichiers attendus, les empreintes, les exécutables Windows, les icônes et le contenu du paquet. Il compare notamment l’application embarquée à celle du dossier. Les essais de fonctionnement se lancent séparément.

Sur un poste sans cache, omets `-HorsLigne` pour récupérer les dépendances et l’archive Python vérifiée. Remplace le chemin d’exemple de `-Moteur` par celui du dossier contenant le sous-dossier `moteur` conforme au [manifeste](../resources/llama-b13605.sha256). Sans ce paramètre, le script utilise `ISSOU_MODELS` ou, à défaut, le chemin relatif de `resources/developpement.txt`. Ce fichier reste ignoré par Git. Pour les essais 9B, prévois aussi le dossier `modeles` à côté de `moteur`. Le paramètre `-Redist` permet d’indiquer le dossier VC143 conforme aux [empreintes attendues](../resources/vc143.sha256).

Le dossier donné à `-Moteur` contient aussi `licences/llama.cpp-MIT.txt`, `licences/LICENSE-LLVM-OpenMP` et `licences/Qwen3.5-9B-APACHE-2.0.txt`. Conserve les textes originaux des composants référencés dans [les mentions de distribution](../resources/Composants.txt). La fabrication du paquet ne nécessite aucun modèle GGUF.

```powershell
.\tools\fabriquer.ps1 -Candidat -Moteur 'D:\Issou\runtime' -Redist 'D:\Issou\Microsoft.VC143.CRT'
```

### Lancer la version compilée dans le dossier candidat

La fabrication locale crée les deux exécutables de la [version 0.5.0 bêta avec Planning](planning.md) sous `target\candidat` selon les [noms de l’édition](../tools/edition.txt). L’installateur propose la mise à jour depuis la [0.4.0 bêta](version-0.4.0-beta.md), y compris ses révisions locales avec Planning. Les modèles, les sorties de compilation, les rapports privés et les préférences locales sont exclus du dépôt. Les illustrations et les projets d’exemple historiques restent disponibles pour découvrir les parcours.

Depuis la racine du dépôt, après [fabrication du candidat](#reproduire-la-fabrication), utilise PowerShell avec `-LiteralPath` pour conserver les crochets du nom.

```powershell
$application = (Get-Item -LiteralPath '.\target\candidat\IssouAIV0.5.0[BETA].exe').FullName
& $application
```

Pour les essais avec le 9B, utilise la configuration décrite [plus haut](#activer-le-chat-local-avec-le-9b). Le fichier facultatif `resources/developpement.txt` permet aussi d’indiquer un chemin relatif au dossier parent du dépôt. Ce réglage reste sur ton poste. Il relit les fichiers existants, sans les déplacer ni recopier les 5,68 Go de poids. Le premier message déclenche la vérification du fichier puis le chargement du modèle. Tu peux couper **Web** et essayer « Combien font 17 × 6 ? ».

Si une autre application utilise déjà `llama-server.exe`, Issou attend que tu libères son moteur dans cette application. Il ne l’arrête jamais à ta place. Dans Issou, **Paramètres → Général → Mémoire vive → Libérer** décharge son propre modèle. Le déchargement est aussi automatique après environ six minutes sans activité.

Laisse l’exécutable sous le projet, avec `target\python-3.14.11-amd64.zip`. L’archive sert au démarrage des outils Python de Dev. La version installée contient déjà les composants nécessaires.

### Composants et vérifications de l’installation

L’installateur contient l’application, le moteur Vulkan, l’archive Python, les passerelles, les illustrations et les licences. Sur un PC neuf, WebView2 demande un accord séparé s’il manque. L’installateur présente ensuite les trois modèles et vérifie aussi la place disponible sur le disque du profil Windows. Le bouton de pause des animations agit indépendamment du transfert et des réglages du chat.

Le contrôle compare le SHA-256 du fichier aux métadonnées figées dans [le catalogue](../src/model.rs). Le moteur doit confirmer le contexte et réussir une salutation en français, un calcul structuré puis une réponse avec raisonnement. L’installateur attend le signal de démarrage de l’application et enregistre le rapport local `installation-*.json`.

Le 9B de développement peut être réutilisé en lecture seule. La copie empruntée reste hors du dossier de l’installation. Dans ce cas particulier, le téléchargement de modèles dans le chat est désactivé. Les profils de réglages restent indépendants pour les trois tailles.

[Composants et licences](../resources/Composants.txt) · [Détails du contrôle du paquet](../tools/verifier_livraison.py)

## Tests automatiques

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
| A · [Python](../src/dev/tests.rs) | Créer puis faire évoluer une animation 3D de vis sur quatre demandes, contrôler les archives et ouvrir les fenêtres Tk. |
| B · [Rust](../src/app/qualification.rs) | Reprendre un convertisseur existant sous Git, le corriger et le vérifier après rechargement du modèle. |
| C · [Stocks](../src/app/qualification.rs) | Créer une application Tk avec SQLite et tests puis contrôler les mouvements, les données et le CSV. Le scénario précise les interfaces attendues. |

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

Une fois l’essai pilote terminé et le moteur libre, le [test du premier démarrage](../tests/test_demarrage_installe.ps1) accepte le nom du dossier `installer-…` via `-Pilote`. Il contrôle l’empreinte de l’application extraite, initialise un profil local séparé et reproduit les signaux Windows de l’installateur. Il attend l’accusé de la fenêtre et du moteur, puis ferme uniquement son processus d’essai. Ce test n’inscrit rien dans la liste des programmes Windows.

Pour mesurer les réponses à trois niveaux de difficulté sur le modèle local, lance le test Rust `qualite_reponses_locales` comme les épreuves A à C. Relis les réponses aussi bien que les mesures de temps, de longueur et de jetons. Les assertions portent sur quelques valeurs de référence et ne vérifient pas tous les faits.

Pour comparer les exports d’un diagnostic réussi, passe le dossier `app-…` complet à `py -3 -B tests/test_rapports_diagnostic.py`. Le comparateur confronte le contenu Markdown, HTML et PDF, y compris les adresses coupées sur plusieurs lignes dans le PDF et les cibles cliquables présentes.

### Conditions de publication

La préversion GitHub permet de tester l’installateur. La promotion d’une version de référence dans `dist` exige des contrôles sur le candidat final et une **installation normale sur le PC cible**, ainsi qu’un essai de réparation et un redémarrage de l’application hors ligne. Le [script de publication](../tools/promouvoir.py) attend un rapport JSON UTF-8. Son aide `py -3 -B tools/promouvoir.py --help` décrit la structure à renseigner avec les mesures réelles.

- Indique `profil` égal à `candidat`, `modele` égal à `9B`, la `version` de l’inventaire et dans `sha256` l’empreinte SHA-256 des octets de `target\candidat\SHA256SUMS.txt` en minuscules. Une nouvelle compilation peut invalider le rapport.
- Renseigne les huit entrées de `controles` selon les essais effectivement réalisés. Le script exige la réussite de `hors_ligne`, `installateur`, `python`, `rust`, `stocks`, `windows_propre`, `reparation` et `relance_hors_ligne`.
- Dans `cible`, reprends l’objet du rapport `installation-*.json` du PC Radeon pour les deux exécutables concernés. Il faut la même édition, les deux empreintes correspondantes, **Qwen 3.8 27B** sans poids empruntés, Vulkan sur RX 7900 XT, les trois essais validés dans l’ordre et l’ouverture confirmée. Le moteur doit avoir confirmé sa fenêtre (`contexte_confirme` à `true` et `contexte_demande` identique à `contexte`, de 4 096 ou 8 192 jetons). N’ajoute aucun identifiant Windows, chemin personnel ni extrait de conversation.

Après qualification seulement, ferme les exécutables de `dist`, puis utilise `py -3 -B tools/promouvoir.py --rapport target/qualification.json` et contrôle le résultat avec `py -3 -B tools/verifier_livraison.py`. L’outil vérifie le rapport et le paquet sans rejouer les essais. Il déplace ensemble les deux exécutables, l’inventaire, les mentions et les empreintes. Il conserve la version précédente sous `target\promotion`. L’option `--recuperer` répare une publication interrompue et `--restaurer` rétablit la paire précédente si elle est encore disponible.

Une compilation simple de l’installateur sans la fonctionnalité `bundle` ne contient aucun paquet. Les sorties de `dist` et `target` sont locales et ignorées par Git. Pour économiser l’espace disque, réutiliser le cache de compilation et l’archive Python vérifiée. Un nettoyage intégral de `target` supprimerait aussi les sauvegardes de publication et les profils d’essai.
