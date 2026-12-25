<p align="center">
  <img src="images/issou.png" alt="Issou.AI • Ton assistant IA en local • Donj Dev pour Windows x64" width="100%">
</p>

<p align="center">
  <strong>Discute en français, prépare un rapport ou travaille sur ton code avec Qwen sur ton PC.</strong><br>
  Choisis ton modèle au premier lancement de l’installateur. Une fois les fichiers prêts, tu peux discuter hors ligne.
</p>

<p align="center">
  <a href="https://github.com/Donj63000/IssouAI/releases/download/v0.4.0-beta/IssouInstallV0.4.0.exe"><img src="images/installer.svg" alt="Télécharger l’installateur Windows x64" width="290"></a>
  &nbsp;
  <a href="https://github.com/Donj63000/IssouAI/releases/download/v0.4.0-beta/IssouAI-v0.4.0-beta.exe"><img src="images/application.svg" alt="Télécharger l’EXE seul, moteur et modèle requis" width="248"></a>
</p>

<p align="center">
  <a href="https://github.com/Donj63000/IssouAI/releases/tag/v0.4.0-beta"><strong>V0.4.0 BÊTA</strong></a> ·
  <a href="https://github.com/Donj63000/IssouAI/releases/download/v0.4.0-beta/IssouAI-apercu.mp4">Démo de 23 s</a> ·
  <a href="#modeles">Comparer les modèles</a> ·
  <a href="#installation">Mettre à jour</a> ·
  <a href="https://github.com/Donj63000/IssouAI/releases/download/v0.4.0-beta/SHA256SUMS.txt">SHA-256</a>
</p>

<a name="modeles"></a>

## Choisir son modèle

| Modèle | Taille | Usage conseillé |
| :--- | ---: | :--- |
| [Qwen 3.5 **4B**](https://huggingface.co/unsloth/Qwen3.5-4B-GGUF) | **2,74 Go** | Reformulation et questions courtes sur un PC avec peu de mémoire. |
| [Qwen 3.5 **9B**](https://huggingface.co/unsloth/Qwen3.5-9B-GGUF) | **5,68 Go** | Conversations, recherche et rédaction au quotidien. |
| [Qwen 3.8 **27B**](https://huggingface.co/unsloth/Qwen3.8-27B-GGUF) | **16,56 Go** | Analyse et code sur un PC avec davantage de mémoire. |

L’installateur tient compte de la mémoire disponible, de la place sur le disque et des fichiers déjà présents. **Seul le modèle choisi est téléchargé.** Les tailles indiquées correspondent aux poids du modèle. L’application, le moteur et les fichiers temporaires demandent de la place en plus.

<p align="center">
  <a href="images/installer-modeles.png"><img src="images/installer-modeles.png" width="49%" alt="Choix entre les trois modèles et estimation du transfert"></a>
  <a href="images/installer-maintenance.png"><img src="images/installer-maintenance.png" width="49%" alt="Mise à jour de la version 0.2.0 vers la 0.4.0, désinstallation ou fermeture"></a>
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

## Trois façons de travailler

<a href="images/accueil.png"><img src="images/accueil.png" width="100%" alt="Accueil du chat avec la sphère lumineuse centrée et les options Web et Raisonnement"></a>

| | À essayer dans Issou.AI |
| :--- | :--- |
| **Chat et recherches** | « Aide-moi à comprendre la différence entre la RAM et la mémoire vidéo. Donne-moi un exemple avec mon PC. » |
| **Working** | « Compare deux moteurs de rendu, cite tes sources et crée une synthèse en PDF. » |
| **Dev** | « Ouvre mon projet, trouve pourquoi le calcul est faux et ajoute un test de non-régression. » |

[Voir les trois modes en vidéo](https://github.com/Donj63000/IssouAI/releases/download/v0.4.0-beta/IssouAI-apercu.mp4) · Capture de l’interface avec une conversation simulée.

La sphère lumineuse reste au centre de l’écran. Son intensité suit l’activité du chat. Dans **Paramètres → Général**, tu peux désactiver les animations ou suivre les préférences de Windows.

**Mémoire permanente** te laisse organiser des fiches de texte et choisir les dossiers accessibles. **Répondre** permet de demander une réponse pendant la réflexion en cours. Dans **Dev**, vérifie les droits du projet et les changements proposés avant de les appliquer.

## Ce qui reste sur ton PC

Le calcul du modèle, l’historique et les fiches de mémoire sont locaux. **Web est activé par défaut.** Les recherches transmettent des termes à Exa et les sites consultés voient ton adresse réseau. Pour un échange confidentiel, coupe **Web** avant d’envoyer ton message. L’installation et les téléchargements d’outils requièrent une connexion.

Cette version reste une bêta. Les performances dépendent du matériel et de la taille du contexte. Vérifie les informations importantes et sauvegarde tes projets avant toute modification.

<p align="center">
  <img src="images/panda.png" width="54" alt=""><br>
  <strong>Issou.AI　·　Donj Dev</strong><br>
  <a href="https://github.com/Donj63000/IssouAI/releases">Toutes les versions</a> ·
  <a href="Composants.txt">Composants et licences</a> ·
  <a href="https://github.com/Donj63000/IssouAI/issues">Signaler un problème</a>
</p>
