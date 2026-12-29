# Recherche automatique et grands contextes

Essais du 24 décembre 2026 sur Windows, avec le modèle local Qwen 3.5 9B et la GeForce RTX 4060 Laptop GPU en Vulkan. La référence locale est la révision `7280c6f`. Les données de test et les profils de diagnostic sont isolés des conversations de l’utilisateur. Aucun installateur n’a été publié.

## Ce que change le réglage Web

- Quand **Web** est activé, chaque demande d’information publique déclenche la préparation de termes publics. Le moteur peut proposer plusieurs pistes. Les recherches et lectures n’ouvrent aucune fenêtre de validation. Les contrôles des commandes, installations et actions 3D restent en place.
- Le mode hors ligne, une consigne comme « sans Internet » et une scène connectée suspendent les appels. Un calcul simple, une traduction, une reformulation ou un résumé purement local ne nécessitent aucune recherche. La sélection des demandes repose sur des règles linguistiques. Pour une conversation confidentielle, désactiver le Web.
- La recherche filtre les termes avant envoi. Elle conserve le sujet public d’une relance dans le même fil et distingue les versions entières et les suffixes. Le filtre évite les chemins, les secrets reconnaissables et les valeurs d’identité. Il ne garantit pas la détection de toute donnée sensible.
- Selon le besoin, le plafond est de 2, 4 ou 8 requêtes différentes, de 8, 12 ou 24 sources et de 35, 60 ou 90 secondes de recherche cumulée. Une piste peut rendre moins de résultats. L’application interroge Exa puis lit jusqu’à six pages avec trois lectures simultanées. Elle garde jusqu’à quatre résultats par requête. Un refus de lecture peut laisser un extrait identifié comme tel. Un quota épuisé arrête les appels.
- À la reprise, une requête dont l’envoi reste incertain est conservée et les recherches automatiques s’arrêtent pour ce tour. Les numéros restent associés aux mêmes pages. Une deuxième lecture peut ajouter des passages sans créer une référence supplémentaire.
- Un contrôle local rapproche les versions, les noms, les valeurs et les unités des passages cités avant affichage. Les phrases insuffisamment justifiées peuvent être écartées. Ce rapprochement lexical ne garantit ni la vérité de la source ni l’absence d’erreur de sens. Une comparaison incomplète doit être signalée.
- Une question documentaire en Dev passe par le Chat. Le mode Working recoupe les sources et conserve les preuves par objectif. Pour une réponse chiffrée explicitement brève et déjà justifiée, il peut reprendre la phrase vérifiée sans la reformuler.

## Essai public avec Exa et le 9B

Le scénario `agent::tests::qualif_web::chat_version_reelle` utilise une seule conversation de trois tours. La version demandée doit figurer dans **chaque requête**. Le résultat attendu doit se trouver dans la réponse affichée et dans une source citée qui mentionne cette version. Le scénario échoue si une autorisation est demandée. Le moteur a chargé 16 384 jetons en 10,20 s avant le premier tour.

| Question du même fil | Valeur vérifiée | Requêtes | Sites lus | Passages retenus | Préparation locale | Web et lecture | Premier fait cité | Fin |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Ligue de Path of Exile 3.25.0 | Settlers of Kalguur | 2 | 3 | 6 | 2,92 s | 3,27 s | 10,103 s | 10,106 s |
| Ville à développer dans cette ligue, sans répéter la version | Kingsmarch | 2 | 3 | 4 | 1,15 s | 3,85 s | 9,122 s | 9,123 s |
| Nouveau numéro explicite 3.24.0 | Necropolis | 2 | 3 | 5 | 1,17 s | 2,90 s | 8,123 s | 8,123 s |

Deux appels au modèle par tour. La rédaction a pris entre 3,85 et 4,10 s avec un débit de sortie rapporté d’environ 40 jetons/s. La réponse étant brève, le premier fait justifié apparaît presque en même temps que la fin. Le temps Web comprend l’attente d’Exa et la lecture des sites. Les tests ne chronomètrent pas séparément chaque contrôle lexical.

Ces mesures portent sur un passage complet après corrections. Les réponses aux trois demandes de noms anglais étaient rédigées en anglais. Le premier site cité était patchnotes.games pour les deux premières questions puis le site officiel de Path of Exile pour la troisième. Un site lu n’équivaut pas à une confirmation indépendante de chaque fait. Les résultats d’Exa, les refus HTTP et les formulations du modèle varient. Il n’existe pas de mesure comparable de ce scénario sur la version initiale.

Après la correction de la lecture HTML, un second passage a confirmé les trois résultats avec six requêtes, trois sites lus par tour et aucune demande de validation. Les durées respectives ont été de **11,133 s**, **8,252 s** et **8,243 s** après un chargement de 12,941 s. La compilation de l’application était en cours pendant ce second passage. Certains sites ont refusé la lecture ou renvoyé une erreur. Les passages des pages citées ont été lus et vérifiés malgré ces refus.

### Ajustements issus des essais

- Une relance sur la ville avait repris une partie du titre de la ligue. La sélection donne davantage de poids aux termes rares, rapproche certaines formulations françaises et anglaises et fusionne les passages complémentaires d’une même page. La vérification contrôle la relation entre le nom et sa catégorie dans le texte.
- Une page peut répéter un titre long suivi de sa forme abrégée dans le sommaire. Ce cas est testé séparément. Si une citation pointe vers une page trop générale, un nom peut être rapproché d’une autre page déjà lue où la relation est explicite.
- Un premier essai Working avait lu une page et conservé trois extraits sur la tour Eiffel. La réponse contenait 330 mètres et le rapport avait perdu une partie des preuves. Après modification, la mission réelle a lu trois pages et conservé un extrait. Les sorties Markdown et HTML avec 330 mètres sont passées en 37,01 s après chargement. Un essai avec PDF a ensuite révélé une nouvelle omission lors de la réécriture, à l’origine du contrôle des réponses chiffrées brèves.
- Dans un autre essai, le modèle a combiné l’année, l’ancienne hauteur, l’ajout et la hauteur actuelle dans une seule phrase. Aucun passage individuel ne la prouvait intégralement. Le contrôle a écarté la phrase. Pour une mesure brève, Working peut maintenant isoler la valeur demandée en relisant les mêmes extraits. Un test avec deux sites simulés vérifie une requête unique et deux appels au modèle en cas de réponse directe, trois si la mesure doit être isolée.

## Capacité du contexte

Le plafond du profil et la mémoire disponible sont distincts. Un ancien profil manuel reste inchangé. Le mode automatique calcule un besoin et réutilise le moteur quand il convient. Le moteur lit la capacité déclarée dans le GGUF, estime le cache, vérifie la mémoire avant et après démarrage et demande au serveur quelle fenêtre il a obtenue. La synthèse, le raisonnement et la réponse consomment une partie de cette fenêtre.

| Palier | Contrôle effectué | Résultat |
| --- | --- | --- |
| 8 192 | Conversation, calculs et rédaction avec le 9B | Validés |
| 16 384 | Trois tours de recherche publique | Validés |
| 32 768 | Numéro au milieu d’une entrée de 17 048 jetons mesurés | Numéro correct en 22,07 s, préfixe ajouté malgré la consigne de format strict |
| 65 536 | Démarrage en 14,42 s et rappel très court | Fenêtre confirmée et réponse exacte. 1 443 Mio de RAM libre après chargement |
| 131 072 | Essai de montée depuis 65 536 | Mémoire insuffisante après démarrage, retour à 65 536 en 27,04 s pour l’ensemble de la tentative |
| 262 144 | Profil, interface, modèle simulé, trois fichiers, 24 sources, suite du rapport | Validation logicielle. Charge réelle non qualifiée sur ce PC |

Le modèle 9B déclare 262 144 jetons. Les paliers d’essai s’arrêtent au premier repli. Après ajout du contrôle avant déchargement, une tentative de montée sous pression a conservé le moteur à 32 768 sans le redémarrer. Le choix du profil reste enregistré. La taille réellement utilisable dépend de la mémoire libre au moment de la demande.

Au palier 32 768, après l’entrée longue, les trois premiers textes des demandes courtes sont arrivés en 172, 148 et 145 ms. La médiane était de 148 ms, le maximum de 172 ms. Le pic de RAM mesuré pour le moteur était de 6 075 Mio et le maximum de VRAM dédiée échantillonnée de 6 009 Mio. Ces trois demandes consistent à recopier une version. Ces chiffres ne prédisent pas le délai d’une réponse rédigée.

## Vérifications reproductibles

Les tests Rust avec modèle simulé couvrent les trois modes, les versions voisines, les comparaisons incomplètes, les données privées, les recherches en double, le quota, l’arrêt, la reprise et la conservation des références. Le scénario de grande taille utilise une entrée estimée supérieure à 131 072 jetons et réserve au moins 32 768 jetons de sortie dans une fenêtre simulée de 262 144. Il teste la reprise d’une phrase interrompue en cours de rédaction.

Le diagnostic Windows a enregistré puis relu le choix de 262 144 jetons dans un profil de test. Il a cliqué sur les renvois dans le chat et vérifié la bonne entrée, la distinction page lue ou extrait et la réouverture de la liste complète. Le test de conversation a également contrôlé l’annulation de la génération et le retour dans un fil long.

Le diagnostic Windows `--diagnostic-ui --essai-fonctions` a validé Working en 39,688 s avec le Web activé. La réponse « La hauteur totale de la tour est de 330 mètres » a conservé trois renvois sur quatre sources. Les trois exports concordent. Ensuite, avec le Web désactivé, Dev a généré un convertisseur de températures Python et son archive en 25,232 s. Les deux tests générés, la prévisualisation et le lancement ont réussi. Le panneau des sources a révélé des fragments d’attributs HTML contenant le caractère `>`. Le lecteur laisse maintenant l’analyseur HTML traiter les attributs complets. Un test couvre les événements de souris, les balises imbriquées, les séparateurs de tableau et les inégalités.

Sur l’exécutable final, le même diagnostic complet a réussi. Working a terminé en **39,281 s**. Les trois pages lues et l’extrait du quatrième site mentionnaient tous 330 mètres. L’extrait de Paris.fr était débarrassé des attributs HTML. Les exports Markdown, HTML et PDF concordaient pour les deux rapports vérifiés. Dev a terminé en **37,109 s** avec quatre tests Python réussis et une archive ZIP vérifiée.

| Calcul dans le même fil | Avant | Après | Recherches ou autorisations |
| --- | ---: | ---: | ---: |
| Premier résultat de 75 pions bleus | 19,378 s | 16,500 s | 0 |
| Relance à 67 pions bleus | 19,575 s | 16,831 s | 0 |

Une limite expérimentale de 192 jetons de réflexion avait donné un résultat faux au premier problème. Elle est désormais réservée aux opérations symboliques simples. Les problèmes rédigés ont reçu 640 jetons de réflexion sur ce parcours. Les deux mesures avant et après sont des passages uniques, sans prétention de gain systématique.

### Qualité locale avec le 9B

Le scénario `qualite_reponses_locales` contrôle les consignes, les unités, les résultats et le traitement de deux mesures contradictoires. Les colonnes indiquent le premier texte puis le temps total, hors chargement du modèle.

| Cas | Avant | Après | Résultat final |
| --- | ---: | ---: | --- |
| Définition du centimètre en une phrase | 21,807 / 22,581 s | 12,014 / 12,600 s | 10 millimètres en chiffres, 16 mots |
| Explication et vérification inverse | 44,957 / 61,703 s | 23,864 / 42,224 s | 12 cm et 120 mm, 421 mots |
| Brouillon et fiche signée | 49,943 / 52,877 s | 23,507 / 26,341 s | Les deux valeurs sont présentes, 48 mm retenus, 68 mots |

La première référence donnait le nombre en toutes lettres. Une itération a aussi produit deux équivalences incompatibles. Le contrôle des conversions simples a été ajusté et les trois cas ont réussi sur la dernière exécution. Le temps de réflexion a été réduit pour les petits exercices. La longueur de la rédaction varie entre deux générations. Ces mesures sur un passage ne constituent pas une moyenne.

### Résultats automatisés

La suite Rust complète a donné **231 réussites, 0 échec et 42 essais spécialisés exclus par défaut**. Après les derniers ajustements, les 11 contrôles Working, les 28 autres tests standard des parcours de l’agent et les 21 contrôles du filtre `search::` ont réussi. Deux nouveaux cas portent le total à **233 tests Rust distincts réussis**. Pour ces itérations en profil release, le niveau d’optimisation de la seule bibliothèque de test était ramené à zéro. L’application livrée est compilée en release optimisée. Le test des liens physiques a demandé une exécution hors du bac à sable Windows dans les dossiers de test. Il a réussi dans ces conditions.

Les 48 tests Node couvrent le suivi, Dev, les réglages et les renvois dans les réponses. Les contrôles Windows emploient des profils jetables. Le contrôle de cohérence des exports compare le Markdown, le texte du HTML et du PDF, les lignes de tableaux et les destinations des liens. Sur un essai du rapport de la tour Eiffel, les trois formats concordent sur une page avec quatre sources répertoriées. Le rapport long de référence compte cinq pages et 36 lignes de tableau.

Les six essais Rust spécialisés de cette fonctionnalité ont été lancés séparément au cours des itérations. Ils couvrent la lecture web réelle, le moteur 9B, ses paliers de contexte, les tours sur Path of Exile, la mission Working et la qualité des réponses locales. Les autres essais exclus par défaut concernent notamment des intégrations externes, des installations, des fenêtres interactives et des générations de projets. Les parcours Dev avec tous les types de projets et le 27B ne sont pas qualifiés en conditions réelles.

### Relancer les contrôles

Depuis le dossier du projet, suivre les réglages de compilation du [guide de compilation](fabrication.md#tests-automatiques). Les tests ignorés sont à lancer séparément. Le diagnostic graphique complet se lance depuis la racine du projet une fois l’exécutable compilé, avec le modèle 9B, ses dépendances et la distribution Python du projet. Ceux qui interrogent Exa utilisent des requêtes publiques et consomment le quota du service.

```powershell
cargo test --locked --release --lib -- --test-threads=1
node --test ui/chat/activity.test.js ui/chat/dev.test.js ui/chat/preferences.test.js ui/chat/sources.test.js
cargo test --locked --release --lib agent::tests::qualif_web::chat_version_reelle -- --ignored --nocapture
cargo test --locked --release --lib agent::tests::qualite_reponses_locales -- --ignored --nocapture
cargo test --locked --release --lib agent::tests::mission_reelle -- --ignored --nocapture
$env:ISSOU_TEST_LONG = '1'
$env:ISSOU_TEST_CONTEXT = '262144'
cargo test --locked --release --lib runtime::tests::qualification_fenetres_9b -- --ignored --nocapture
Start-Process -FilePath '.\target\release\IssouAI.exe' -ArgumentList '--diagnostic-ui','--essai-fonctions' -WindowStyle Hidden -Wait
```

Le modèle 27B était absent des emplacements configurés. Son profil a été testé en simulation. Les essais de mémoire ne couvrent pas de remplissage réel de 65 536 à 262 144 jetons ni d’autres configurations matérielles. Les tests de scènes 3D, d’installation et de livraison ne font pas partie des mesures de performance présentées ici.
