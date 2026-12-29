# Issou.AI V0.2.0 BÊTA

**[Télécharger l’installateur Windows x64](https://github.com/Donj63000/IssouAI/releases/download/v0.2.0-beta/IssouInstallV0.2.0.exe)** · 76 230 144 octets · [SHA-256](https://github.com/Donj63000/IssouAI/releases/download/v0.2.0-beta/IssouInstallV0.2.0.exe.sha256)

Issou.AI exécute Qwen sur votre ordinateur. Cette bêta propose trois modes, des consignes personnalisables et une mémoire distincte par conversation et par projet.

- **Chat et recherches** propose des réponses progressives et une recherche Web facultative.
- **Working** décompose les objectifs, vérifie les références et exporte en PDF, HTML et Markdown.
- **Dev** rassemble l’éditeur, les correctifs, le terminal et les tests. Les accès au projet sont réglables. Vérifiez les permissions avant de lancer une commande.

## Premier démarrage

Téléchargez uniquement `IssouInstallV0.2.0.exe`, puis choisissez **Installer et ouvrir**. Le paquet contient l’application, llama.cpp b13605 avec Vulkan, un environnement Python privé et les connecteurs Blender et Unreal. Les logiciels 3D eux-mêmes restent facultatifs. WebView2 peut nécessiter un accord Windows.

Le téléchargement du modèle se fait pendant l’installation. Prévoyez Internet et environ 20 Go disponibles pour Qwen 3.8 27B (16,56 Go). Le modèle alternatif Qwen 3.5 9B pèse 5,68 Go. Une fois le modèle installé, le chat peut fonctionner hors ligne.

## État des essais

L’édition `beta-20261224.7` a été testée avec Qwen 3.5 9B sur une GeForce RTX 4060 Laptop sous Windows x64. La vérification du paquet couvre 193 composants. Les essais ont inclus l’ouverture du chat, une recherche Web avec quatre sources et trois exports, la génération d’un programme Python et la réparation de l’installation en profil isolé.

La qualification sur Windows vierge et le parcours complet avec le 27B sur Radeon RX 7900 XT restent à effectuer. Le modèle peut produire des erreurs. Vérifiez les informations importantes et les changements proposés dans vos projets.

L’exécutable n’est pas signé. Windows peut indiquer un éditeur inconnu. Son empreinte SHA-256 est `162f8e9c609809c126257f61d7710b681af3249dd60fc406bba76d52c9b04e6f`.

## Contrôles de développement

| Périmètre | Résultat observé |
| --- | --- |
| Suites automatiques | 186 tests Rust courants, 48 JavaScript et 35 Python réussis |
| Installation pilote | 193 fichiers, chargement Vulkan avec 8 192 jetons, trois réponses de qualification et raccourci isolé |
| Démarrage | Confirmation de la fenêtre et du moteur en 17,15 s dans un profil neuf avec un parent de test |
| Chat | Suivi d’une quantité de 75 à 67 pions et de la couleur, sans accès Web |
| Working | Texte et liens concordants dans les exports PDF, HTML et Markdown |
| Dev | Animation Python sur quatre demandes, correction d’un convertisseur Rust et application de stocks Tk/SQLite |
| Réparation | Restauration d’une DLL du moteur et conservation des données témoins au retrait de la copie de test |

Les journaux bruts restent sur la machine de test. [Reproduire les essais](fabrication.md#tests-automatiques) · [Composants et licences](../resources/Composants.txt)
