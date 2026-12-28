# Contrôles du Planning local

Le mode Planning porte le numéro **0.5.0 bêta** dans l’application et l’installateur. L’édition locale du correctif est `beta-20261227.4`.

La configuration du 27 décembre 2026 comprend Windows x64 26H2, build 26300.10251, une GeForce RTX 4060 Laptop de 8 Go et 16 Go de RAM. Les tests utilisent des profils distincts de l’agenda personnel.

## Premier message et reprise après erreur en 0.5.0 bêta

Sur l’édition précédente, un échec pouvait laisser le texte dans la saisie après disparition de l’alerte. La cause exacte de l’échec signalé n’a pas été conservée. Les vérifications suivantes couvrent la demande sans durée et le retour en cas d’erreur.

- Les 14 tests Rust du dialogue et de la liaison avec l’application ont réussi. Ils vérifient entre autres la reprise de la question dans le bon fil, le refus d’une durée invalide, l’abandon sans toucher aux autres événements, la conservation d’une alarme et le rejet d’une deuxième confirmation.
- Le test supplémentaire `qualification_planning_9b` a soumis directement une demande de rendez-vous sans durée à Qwen 3.5 9B avec un contexte de 4 096 jetons. Le modèle a identifié le jour et l’heure de début sans inventer de fin. Issou a demandé la durée et l’agenda est resté vide. Ce même test a vérifié la lecture, le décalage, la demande de suppression, l’alarme et la répartition d’une tâche.
- Les 41 tests JavaScript ciblés ont réussi. Dans Edge, une erreur simulée laisse la saisie et le bouton **Réessayer** accessibles à 1 290 × 820 et à 440 × 327. La reprise produit une seule réponse.
- Dans la fenêtre Windows, `--diagnostic-ui --essai-planning` a validé les six groupes de contrôles. Le premier envoi vide la saisie et affiche la demande de durée. « 30 minutes » ouvre un aperçu sans créer de rendez-vous. Après « Oui », la relecture de l’agenda confirme une seule entrée de la durée demandée. Les captures `planning-duree.png` et `planning-rendez-vous.png` montrent ces deux étapes dans le dossier du diagnostic.

Les sections suivantes décrivent les essais antérieurs, sur les deux éditions locales du Planning en 0.4.0 bêta dont la révision `beta-20261227.2`.

## Contre-vérification de la deuxième édition

Sur cette révision, **67 tests Rust ciblés** ont réussi pour le Planning et la maintenance. Les deux essais facultatifs Qwen 9B et SAPI ont ensuite été exécutés séparément avec succès. Les **51 tests JavaScript** des formulaires, de la conversation et des contrôles de retour au chat ont réussi. Ces nombres recouvrent en partie ceux de la première édition.

| Parcours reproduit | Résultat du contrôle après correction |
| --- | --- |
| Trois rappels arrivent pendant une saisie. | Dans Edge, le premier essai masquait la saisie et l’envoi à 440, 891 et 1 400 pixels de large. Après correction, le contrôle du point central de chaque bouton confirme l’accès au micro, à l’envoi et à la cloche avant et après le clic sur **Répondre**. Le brouillon reste présent. |
| Un utilisateur répond « oui » à un rappel alors qu’une suppression attend son accord. | La réponse ne supprime plus le rendez-vous. La validation explicite dans le fil conserve les mots saisis et laisse le brouillon vide après réouverture. |
| Le modèle ignore une condition, une demande de rappel ou une partie du titre. | Le test injecte une commande incomplète. Les trois demandes passent par un aperçu, sans écriture dans le calendrier avant accord. |
| Le poste de travail va de 11 h à 16 h. | « Quand suis-je libre demain après le travail ? » restitue la plage de 16 h à 20 h. La version précédente incluait aussi la matinée. |
| Une modification des préférences suit une répartition de tâches. | L’annulation de la dernière réorganisation vise le bon lot et conserve le réglage de volume. Une ancienne entrée impossible à identifier demande une vérification manuelle dans l’historique. |
| Une série contient des exceptions, puis change pour les dates suivantes. | Les occurrences antérieures ne prolongent plus la série. La restauration partielle protège les deux parties de la série, y compris à la relecture d’un ancien journal. |
| Une tâche placée avance ou une fiche reste ouverte pendant un changement. | La répartition tient compte des minutes déjà réalisées. Une sauvegarde obsolète conserve le formulaire et affiche une erreur. |
| Report d’une minute à la fin de la minute courante et clic après report. | Le moteur conserve les secondes, même au passage à minuit. Il relit aussi les anciens reports à la minute et rejette un clic périmé. Les rappels silencieux signalent le changement du centre de notifications. |
| Rappel sur tâche sans échéance et règle silencieuse. | Les formulaires indiquent quand une règle ne peut pas se déclencher ou reste silencieuse. L’ajout de plusieurs délais et la désactivation des heures silencieuses après effacement d’une heure sont contrôlés. |

Le parcours natif WebView2 passe sur un nouveau profil SQLite. Il utilise les boutons de l’application pour ajouter un rendez-vous et une tâche, refuser puis appliquer une organisation, l’annuler, décaler une séance par écrit et simuler une autre modification avant validation. L’ancien aperçu se désactive. L’essai vérifie ensuite un conflit, une nouvelle demande de suppression avec accord, une recherche qui change de titre, l’absence de résultat et la conservation du brouillon du chat. Pour les trois rappels simultanés, seuls les messages d’arrivée sont simulés. Le test vérifie les zones réellement cliquables aux zooms prévus et revient dans le chat.

Les captures de cette passe et le compte rendu du diagnostic sont regroupés localement dans `target/planning-verification/Correctifs`. Le dossier `Comparaison` montre les tailles identiques avant et après correction dans Edge. Le dossier `Planning` contient les captures natives et `Fiches` les formulaires.

Le paquet correctif de `target/planning-local` a passé la vérification des empreintes et de ses 193 fichiers. La comparaison de versions accepte la mise à jour depuis `beta-20261225.3` et `beta-20261227.1`. Le premier essai pilote de l’installateur s’est arrêté faute de mémoire disponible, avec environ 1 Go de RAM libre juste après l’arrêt. Au second essai, le même installateur a validé trois échanges Qwen 9B sur Vulkan avec 8 192 jetons confirmés. Les seuils de mémoire sont restés inchangés. Les deux résultats figurent dans `Correctifs/Pilote`. Le raccourci de test est isolé et le lancement sur le bureau personnel reste désactivé.

## Première édition et vérifications initiales

La suite Rust et les contrôles ciblés après correction totalisent **417 tests ordinaires réussis**. Deux essais facultatifs supplémentaires ont été exécutés, sur le modèle 9B et sur SAPI. Les 52 autres essais facultatifs de la bibliothèque ne sont pas inclus dans ce bilan. Les bancs JavaScript et Python comptent **121** et **40** tests réussis. Les relances ne sont comptées qu’une fois.

| Parcours et entrée | Résultat attendu | Observation et preuve |
| --- | --- | --- |
| Créer une séance de sport, demander le programme du lendemain, décaler de 30 minutes puis demander la suppression | Relire la bonne date, conserver la durée, attendre l’accord pour supprimer | Le 9B a produit les commandes de création, de lecture et de suppression. Le suivi local a déplacé la séance de 14 h – 15 h à 14 h 30 – 15 h 30. Une séance subsiste avant confirmation. Test `qualification_planning_9b`. |
| Demander dans un nouveau fil une alarme vingt minutes avant le sport | Retrouver la séance modifiée sans historique partagé | Avec le 9B, l’aperçu puis l’enregistrement ciblent la même fiche. Une seule séance et un délai de 20 minutes après relecture de la base. |
| « J’ai besoin de deux heures pour DONJ, place ça la semaine prochaine. » | Calculer la bonne semaine et proposer une répartition sans écriture anticipée | Le 9B a proposé une tâche de 120 minutes et une organisation. Le service a corrigé les bornes de semaine, préparé les blocs et laissé la liste réelle des tâches vide avant accord. |
| Silence de 20 h à 8 h, durée du sport ce mois-ci et projet à terminer avant vendredi | Garder le son hors de la plage de tranquillité, filtrer le total et borner le travail au jeudi soir | Les tests locaux vérifient les réglages avant et après aperçu, la requête filtrée sur décembre et la limite du 31 décembre pour un vendredi 1er janvier. |
| Médecin, repos et trajet, puis correction du délai | Remplacer le rappel de 15 h 20 par 15 h 15 en conservant le départ et le rendez-vous | Sur SQLite temporaire et moteur simulé, l’ancienne validation échoue, la nouvelle fonctionne après réouverture et un second accord ne crée rien. Repos jusqu’à 14 h, départ à 15 h 30, rendez-vous de 16 h à 17 h. Test `medecin_trajet_correction_puis_confirmation_apres_reouverture`. |
| Tâches, séries, congés, nuits, conflits et calendrier chargé | Écarter les plages passées ou interdites, protéger les rendez-vous et conserver le travail restant | Les tests de `planning::calendar` contrôlent les plages disponibles, une exception de série, les nuits, les réservations déjà faites, les changements d’heure et les recherches au-delà de la première page. |
| Interruption en écriture, annulation et modification manuelle | Aucun enregistrement partiel ou doublon. Une fiche retouchée est préservée | Les tests du journal déclenchent un échec au second enregistrement et vérifient les données relues. Un même identifiant ne rejoue pas le lot. |
| Alarme, bulle et notification pour un événement, report puis déplacement | Trois canaux indépendants, échéance unique et référence périmée refusée | Les tests de `planning::reminders` utilisent une horloge et des profils temporaires. Le clic est simulé jusqu’à l’ouverture du centre. Le contenu de la notification et le raccourci sont vérifiés sans programmer de tâche personnelle. |
| Voix de bureau française | Une phrase nette peut être envoyée, la dictée incertaine reste à relire | Synthèse vers un tampon PCM, puis reconnaissance SAPI en mémoire. « Oui je confirme » et « Mardi à 10h30 » ont été acceptés. Deux phrases sont restées en relecture, dont une confusion entre « est » et « et ». Aucun périphérique physique utilisé. |
| Utilisation de l’application | Créer par formulaire, accepter ou refuser une organisation, annuler, modifier par dialogue, revenir au chat | Le diagnostic natif WebView2 passe de 1 500 × 900 à 660 × 490, y compris au zoom de 150 %. Les captures et les assertions sont produites avec `--diagnostic-ui --essai-planning`. |
| Compatibilité | Préserver Chat, Working, Dev, les brouillons, la détection vocale et les choix de l’installateur | Les diagnostics de l’accueil, de Dev et de l’installateur réussissent en profil isolé. Les contrôles du paquet comparent les exécutables, l’inventaire et les empreintes des fichiers. |
| Révision de l’installateur | Proposer la mise à jour depuis `beta-20261225.3` et reconnaître la nouvelle édition une fois présente | Le test de comparaison confirme les deux décisions. Les 55 contrôles ciblés de la dernière passe, Planning et maintenance compris, ont réussi. L’identifiant d’édition est le seul changement de production depuis les essais de dialogue. |
| Installation pilote du paquet final | Contrôler les fichiers et activer un profil temporaire distinct | Les 193 fichiers du paquet ont été vérifiés. Les trois échanges d’installation passent avec le 9B via Vulkan à 8 192 jetons confirmés. Le raccourci reste dans le profil pilote. Le lancement sur le bureau personnel est désactivé pendant ce contrôle. |

## Correctifs guidés par les essais

- Les commandes de changement de vue de Dev s’appliquaient aussi au calendrier. Les sélecteurs ciblent maintenant les boutons de Dev. La petite fenêtre a aussi révélé un bouton partiellement hors champ, corrigé puis contrôlé à 150 %.
- Deux démarrages du 9B ont dépassé 180 secondes avec peu de RAM libre. Le chargement sans mappage du fichier complet a atteint l’état prêt en 15 secondes lors de l’essai séparé. Il est sélectionné pour le 9B quand la carte dédiée a la place nécessaire et que la RAM disponible est limitée. Le dialogue a ensuite réussi dans le moteur d’Issou avec une fenêtre de 4 096 jetons.
- Le premier essai du modèle omettait la fin et décalait la date du lendemain. Le moteur génère maintenant les paramètres sans ordre imposé, puis le service vérifie le schéma complet et calcule les périodes relatives. Les heures de tranquillité et la durée réservée à une activité possèdent des contrôles dédiés.
- Trois tests de fichiers et d’installation ont échoué avec les chemins et les droits du bac à sable. Rejoués dans les dossiers temporaires normaux de Windows, tous les trois ont réussi.

## Limites de la qualification

Le modèle local disponible est **Qwen 3.5 9B Q4_K_M**. Aucun poids 4B, 27B ou Whisper n’a été téléchargé. La voix utilise les composants français de bureau Windows, contrôlés à la demande. Les essais ne couvrent pas la précision avec une personne au micro, le bruit réel, le rendu des haut-parleurs ni l’installation d’un pack vocal sur un autre PC.

Pour qualifier les interruptions Windows, il reste à installer le paquet sur un compte Windows d’essai, autoriser les notifications, fermer réellement Issou, constater l’apparition des notifications et cliquer dessus. Refaire le contrôle après veille, redémarrage, déplacement d’un rendez-vous, mise à jour et désinstallation. Le [guide des rappels](rappels-planning.md) donne le protocole. Les tests isolés ne qualifient pas une mise à niveau de la version déjà installée sur ce PC.

Les commandes de reproduction sont dans le [guide du Planning](planning.md). Chaque diagnostic produit ses propres captures et son fichier `resultat.json` sous `target/diagnostics`. Ces données de développement sont exclues des paquets.
