# Issou.AI · Répondre maintenant

**Windows x64, 0.2.0, candidat local `beta-20261225.2`, 25 décembre 2026.** Cette édition fait suite à [la validation des corrections](validation-corrections-2026-12-25.md). Le dossier `target/candidat` contient l’application et l’installateur. Les fichiers de développement dans `target/release` correspondent aux mêmes exécutables.

## Ce que fait le bouton

Le moteur signale une réflexion dès qu’il reçoit un fragment de raisonnement du modèle. La commande reste disponible jusqu’à la fin de cette phase ou au premier fragment de texte, y compris un fragment JSON ou un brouillon en attente de vérification. La conversation, la demande et l’étape doivent toutes correspondre au clic.

Le serveur fixe le budget de réflexion au début de chaque génération. IssouAI ferme le flux concerné puis relance une seule fois la génération sur le serveur déjà chargé avec les mêmes messages, le même schéma et les mêmes réglages d’échantillonnage. Les droits de mémoire sont revérifiés. Le modèle reçoit le budget de texte prévu et aucune réserve de réflexion. Les deux appels comptent dans la limite GM. Si cette limite ou le délai ne permet pas de relancer, la génération continue et un message l’indique.

Le choix reste en mémoire vive pour la demande entière. Les opérations du projet, les rôles et les vérifications continuent. L’arrêt global garde la priorité. Les préférences sont conservées au message suivant et à la reprise manuelle.

## Vérifications

- Les tests Rust couvrent notamment le double clic, le mauvais fil, l’étape périmée, l’arrivée de texte, les plafonds GM, l’arrêt simultané et l’échec de la relance.
- En Working, un scénario avec réponses simulées vérifie une seule recherche, deux sources distinctes et un seul fichier Markdown relu sur disque.
- En Dev, le plan est simulé. Le projet est réellement produit dans un dossier temporaire, testé avec Python en AppContainer et archivé une seule fois. L’essai s’exécute séparément avec `repondre_maintenant_dev_plan_edition_unique --ignored`.
- Le diagnostic graphique vérifie le clavier, le suivi en fenêtre étroite, le zoom à 150 % et la disparition du bouton pendant les tests. Les commandes et les données de démonstration sont isolées de la session habituelle.

La suite standard a réussi avec 353 tests Rust, 91 tests JavaScript et 40 tests Python avant les derniers ajustements. Les 52 tests Rust à lancement explicite étaient exclus de la suite standard. Les scénarios utiles à cette livraison ont été lancés séparément. Après les ajustements, 25 tests JavaScript du suivi et 16 tests Rust ciblés ont réussi, dont un nouveau test de calcul sur plusieurs cas. Clippy a relevé 19 avertissements, le même nombre que lors de la validation précédente.

## Mesure sur le 9B

Le parcours `--diagnostic-ui --essai-repondre` déclenche le bouton sur une vraie réponse du 9B. Il chronomètre le premier texte visible et la fin de la réponse à partir du clic, vérifie le retour de la réflexion à la deuxième question puis rouvre le fil. Le temps de chargement initial est exclu des deux mesures. La justesse des calculs est vérifiée séparément.

Les deux premiers essais ont donné 90 au lieu de 80 pour un problème de passagers. Demander au modèle d’écrire le calcul avant de conclure a encore donné des totaux erronés. Cette consigne a été retirée. Le calcul local existant a été étendu aux énoncés simples où un nombre initial de personnes et chaque entrée ou sortie sont reconnus sans ambiguïté. Un changement d’unité, un effectif négatif, un dépassement ou un mouvement non reconnu empêchent de fournir ce total. Cette aide ne garantit pas la justesse des autres calculs du modèle.

Un premier diagnostic de disposition avait contrôlé une image avant son chargement. Le contrôle attend désormais que l’image soit prête. Les captures suivantes ont aussi confirmé que le bouton et le chrono passent ensemble à la ligne sur une fenêtre étroite.

| Essai sur l’exécutable final | Clic au premier texte | Clic à la fin | Résultat demandé | Question suivante avec réflexion |
|---|---:|---:|---|---|
| 1 | 1,029 s | 2,477 s | 80 passagers | 17 × 6 = 102 |
| 2 | 1,433 s | 2,491 s | 80 passagers | 17 × 6 = 102 |

Les mesures proviennent de deux démarrages séparés. La phase de chargement initial a duré respectivement 27,2 et 17,5 secondes. Chaque fil contient bien deux tours, avec deux appels pour le premier tour et un seul pour le suivant. Le diagnostic mesure l’apparition du texte dans la vue. La durée varie selon le matériel et la taille du contexte. Le modèle 27B n’était pas disponible dans les emplacements utilisés par IssouAI sur ce PC.

Les rapports et captures de cette campagne sont sous `target/diagnostics` dans les profils `app-447ca44a7c811d64724356cf` et `app-30be77630fe149a5a61b6005`. Les contrôles de disposition sont dans `app-deeff33a97d921a959ab741b`. La dernière modification après ce contrôle de disposition concernait uniquement le calcul local et ses tests.

## Contrôle du paquet

Le manifeste `target/validation-repondre-20261225/sources.txt` couvre les 200 fichiers de l’instantané de fabrication. La copie du candidat précédent se trouve sous `target/validation-repondre-20261225/avant`. Les empreintes de livraison figurent aussi dans `target/candidat/SHA256SUMS.txt`.

Le contrôle de livraison a vérifié les 193 fichiers du paquet et la correspondance des exécutables. L’application testée est identique à la copie embarquée dans l’archive de l’installateur. L’essai isolé de réparation et de retrait a réussi.

Le pilote `installer-eacb503954d205ec650ec7fb` a utilisé les poids locaux du 9B en lecture seule. La fenêtre d’installation, les trois essais du modèle, la création du raccourci de test et le lancement de l’application installée dans un profil neuf ont réussi. L’application a signalé qu’elle était prête en 24,406 secondes avec un contexte de 8 192 jetons. L’installation personnelle et la diffusion publique sont restées inchangées.

| Fichier | Taille en octets | SHA-256 |
|---|---:|---|
| `IssouAIV0.2.0[BETA].exe` | 19 524 096 | `acc238195ca3356d9442896fde10d8c3d029e9a9249e546a265a400df8e5213d` |
| `IssouInstallV0.2.0.exe` | 77 539 328 | `e587f7dbf1b30ef4af6950d277ff832083bea5fe1c6475e179cf715920fae73b` |
