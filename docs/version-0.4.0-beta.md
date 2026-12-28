# Issou.AI 0.4.0 bêta · Windows x64

L’édition `beta-20261225.3` conserve le moteur llama.cpp b13605 et ajoute Qwen 3.5 4B aux profils 9B et 27B. L’installateur choisit un seul téléchargement et vérifie l’empreinte du fichier. La comparaison de versions lit le manifeste du programme actif, y compris pour les installations dont le marqueur initial est plus ancien.

## Fichiers distribués

| Fichier GitHub | Octets | SHA-256 |
| --- | ---: | --- |
| `IssouInstallV0.4.0.exe` | 77 592 064 | `9faa73b616a04b55ef6abc4f982f888c0e7cf9943526937e4cb2b3120fb06606` |
| `IssouAI-v0.4.0-beta.exe` | 19 439 616 | `ade0ea6519d5fec17b2063980fe1a6e9054685fc968fdc92af93385fe5986b23` |

L’application locale `IssouAIV0.4.0[BETA].exe` et la copie disponible sur GitHub ont la même empreinte. Seul le nom externe diffère. L’installateur embarque le nom local attendu par le registre et les raccourcis. Le [relevé de la version](https://github.com/Donj63000/IssouAI/releases/download/v0.4.0-beta/SHA256SUMS.txt) utilise les noms publics.

## Contrôles effectués

| Périmètre | Résultat |
| --- | --- |
| Tests Rust de la bibliothèque | 364 tests actifs réussis, dont la migration du catalogue GM, les profils indépendants, les états de maintenance, les anciens noms d’application et le retour arrière des raccourcis. |
| Interface et scripts | 106 tests Node.js et 40 tests Python réussis. |
| Paquet | 193 fichiers vérifiés, 213 dépendances Cargo recensées, deux exécutables Windows x64 et leurs icônes. Réparation d’une DLL manquante puis retrait sur un dossier isolé. Les fichiers témoins sont préservés. |
| Application | Diagnostic WebView2 réussi sur les trois modes, les paramètres, les exports, les références et la sphère centrée après déplacement du pointeur. |
| Installateur | Diagnostic WebView2 réussi sur les trois cartes de modèles, la maintenance simulée, les dix scènes et le zoom à 150 %. |
| 4B | Transfert complet en dossier temporaire, validation du SHA-256, chargement Vulkan sur RTX 4060 Laptop, contexte confirmé de 8 192 jetons, trois réponses valides. Copie temporaire retirée. |
| 9B | Installation pilote du paquet réel sur un profil isolé. Le 9B a été emprunté en lecture seule. Les trois échanges ont réussi sur RTX 4060 Laptop avec un contexte confirmé de 8 192 jetons. Le raccourci de test est resté dans le dossier du pilote. |
| Démarrage installé | Le test séparé `tests/test_demarrage_installe.ps1` a confirmé le signal de disponibilité de l’application et du moteur en 50,227 s dans un profil neuf, puis la fermeture normale de la fenêtre. |

Les trois tests qui ont rencontré les contraintes du bac à sable Windows ont été relancés avec le même exécutable de tests, dans les conditions ordinaires du compte Windows. Le chemin temporaire du premier essai dépassait la limite de l’installateur et deux essais de liens physiques avaient reçu un refus d’accès. Les trois ont réussi au second passage.

## Limites

Les écrans de présentation utilisent des données de démonstration. La migration depuis la bêta publique est couverte avec une installation témoin, des fichiers locaux et des raccourcis de test. Aucune inscription personnelle ni aucune désinstallation du poste de travail n’a été utilisée pour ces essais.

Les essais spécialisés marqués `#[ignore]` ne font pas tous partie de cette vérification. La qualification sur Windows vierge et le parcours complet du 27B sur Radeon RX 7900 XT restent à faire. Les exécutables sont non signés. La publication reste une préversion. Le dossier local `dist` est conservé en l’état.
