<p align="center">
  <img src="images/panda.png" width="92" alt="Panda à l’écharpe rouge">
</p>

<h1 align="center">Issou.AI</h1>
<p align="center">Assistant IA local en français pour Windows x64 · Donj Dev</p>

<p align="center">
  <a href="https://github.com/Donj63000/IssouAI/releases/download/v0.2.0-beta/IssouInstallV0.2.0.exe"><strong>⬇ Télécharger Issou.AI pour Windows · 76,2 Mo</strong></a><br>
  <a href="https://github.com/Donj63000/IssouAI/releases/tag/v0.2.0-beta">V0.2.0 BÊTA</a> ·
  <a href="https://github.com/Donj63000/IssouAI/releases/download/v0.2.0-beta/IssouInstallV0.2.0.exe.sha256">Empreinte SHA-256</a> ·
  <a href="#installation">Installation</a>
</p>

![Accueil d’Issou.AI avec le modèle local](images/chat.jpg)

**Chat et recherches** répond en français et peut consulter le Web avec ton accord. **Working** organise une recherche, vérifie ses sources et prépare des rapports PDF, HTML ou Markdown. **Dev** ouvre un projet, prépare des correctifs et exécute des tests dans les limites des accès accordés.

## Installation

1. Télécharge [IssouInstallV0.2.0.exe](https://github.com/Donj63000/IssouAI/releases/download/v0.2.0-beta/IssouInstallV0.2.0.exe). C’est le seul fichier nécessaire pour lancer l’installation.
2. Prévois une connexion Internet et environ **20 Go libres** pour le modèle principal. Choisis **Qwen 3.8 27B** (16,56 Go) ou le modèle plus léger **Qwen 3.5 9B** (5,68 Go).
3. Clique sur **Installer et ouvrir**. L’installateur prépare le moteur llama.cpp, Python et les composants de base. Si WebView2 manque, Windows peut demander un accord supplémentaire.
4. Après le premier démarrage, désactive **Web** pour discuter hors ligne. Les outils de développement supplémentaires se préparent à la demande.

> **Bêta Windows x64** · L’installateur n’est pas signé. Windows peut indiquer un éditeur inconnu. Le parcours local a été testé avec le 9B sur RTX 4060 Laptop. L’installation sur Windows vierge et le 27B sur Radeon RX 7900 XT restent à valider.

<details>
<summary>Vérifier le téléchargement avec PowerShell</summary>

Dans le dossier du fichier téléchargé, exécute cette commande et compare le résultat à l’empreinte ci-dessous.

```powershell
(Get-FileHash -LiteralPath .\IssouInstallV0.2.0.exe -Algorithm SHA256).Hash
```

`162f8e9c609809c126257f61d7710b681af3249dd60fc406bba76d52c9b04e6f`

</details>

## Trois modes pour travailler

| Mode | Exemple de demande |
| --- | --- |
| Chat et recherches | « Explique-moi comment fonctionne un moteur de rendu, avec un exemple. » |
| Working | « Compare deux moteurs de rendu, cite tes sources et crée un tableau dans un PDF. » |
| Dev | « Crée un convertisseur de températures en Python avec une fenêtre et des tests unitaires. » |

Le raisonnement peut être ajusté pour chaque demande. En Working et Dev, les rôles se relaient sur un modèle commun. Les instructions et les profils de génération sont personnalisables dans **Paramètres**.

## Confidentialité et accès

Les conversations sont conservées sur le PC. Si la recherche Web est active, des termes de recherche sont transmis à un service externe. Désactive **Web** pour des échanges hors ligne. En Dev, commence avec les droits du projet et conserve une sauvegarde avant de laisser l’assistant modifier tes fichiers.

[Notes de version](https://github.com/Donj63000/IssouAI/releases/tag/v0.2.0-beta) · [Composants et licences](Composants.txt) · [Toutes les versions](https://github.com/Donj63000/IssouAI/releases)
