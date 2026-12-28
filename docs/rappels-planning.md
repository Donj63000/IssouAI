# Rappels du Planning

## Choisir une alerte

Sur la fiche d’un rendez-vous ou d’une tâche, **Ajouter un rappel** permet de combiner plusieurs délais et plusieurs modes. Par exemple, ajoute une notification la veille à 18 h, une bulle 30 minutes avant, puis une alarme au début du rendez-vous. L’aperçu indique les dates et heures prévues.

| Mode | Quand Issou.AI est ouvert | Quand Issou.AI est fermé |
| --- | --- | --- |
| Alarme | Alerte dans l’application avec deux impulsions courtes si le son est activé | Notification Windows si le relais est autorisé |
| Bulle | Message court avec une tonalité si le son est activé | Notification Windows si le relais est autorisé |
| Windows | Notification système ou affichage dans l’application si Windows est indisponible | Notification système si les autorisations et la session Windows le permettent |

Ouvre le **Centre de notifications** avec la cloche. **Compris** marque le rappel comme lu. **Reporter** permet d’indiquer un délai de 1 à 1 440 minutes sans déplacer le rendez-vous. **Répondre** rattache la prochaine demande au rappel. Si un rendez-vous est déplacé ou supprimé, les anciens rappels en attente sont retirés lors du contrôle suivant.

Le calcul distingue les durées des heures locales. Au changement d’heure, « 24 heures avant » et « la veille à la même heure » peuvent donner deux horaires différents. Un rappel la veille à une heure inexistante est reporté à la première minute locale valide. Pour une tâche sans créneau, l’échéance est calculée à l’heure de fin de journée choisie. Les créneaux réservés ont leurs propres rappels.

## Régler les interruptions

- Dans **Réglages du planning**, les rappels par défaut s’appliquent aux nouvelles fiches. Le résumé du matin et le bilan du soir ont chacun une heure indépendante. Efface l’heure pour désactiver le bilan correspondant.
- Pendant les heures silencieuses, le centre conserve les reçus sans émettre d’alerte. Le curseur de volume agit sur le son produit par Issou.AI. Le son d’une notification envoyée après fermeture dépend aussi des paramètres Windows. Une conversation vocale en cours a priorité sur le son d’un rappel.
- Le mode privé masque le titre et les détails dans Windows. Les informations restent accessibles à la personne qui ouvre le centre dans l’application. Le masquage des détails ne chiffre pas le profil.
- **Autoriser les notifications Windows** contrôle aussi les réveils après fermeture. Le relais des alarmes et des bulles se règle séparément. Si Windows refuse les notifications, consulte le message du centre et les paramètres de notifications du système.

## Ce qui s’exécute en local

Le premier passage dans le Planning crée le marqueur `planning-active` du profil. Les reçus et reports sont conservés dans `planning-rappels.sqlite3`, dans le même profil. Le centre affiche jusqu’aux 200 derniers reçus. Le nettoyage quotidien retire les reçus de plus de 90 jours, hors reports en attente.

La fenêtre vérifie les échéances environ toutes les dix secondes et après les changements du planning. Si les notifications Windows sont activées, l’application installée programme une tâche `Issou.AI-Planning-<identifiant de l'installation>` dans le Planificateur de tâches Windows. Elle utilise la session interactive de l’utilisateur, sans élévation ni mot de passe enregistré. La seule commande est l’exécutable installé avec `--planning-rappels`. Le processus relit les échéances, actualise le prochain réveil et se ferme sans charger le modèle de langage.

Le prochain réveil est recalculé au plus tard au début du jour suivant pour inclure les séries et les échéances lointaines. Une répétition de secours toutes les douze heures couvre une interruption du calcul. Le service ne force pas la sortie de veille. Un PC éteint ou une session fermée peut retarder la notification. À la reprise, les rappels en retard d’au moins deux minutes sont regroupés en une synthèse silencieuse dans la limite des dernières 24 heures.

Le clic sur une notification transmet seulement l’identifiant du reçu via `issou-planning://reminder/<identifiant>`. L’application vérifie que le reçu figure dans le centre, puis ouvre la fiche correspondante dans ce centre. Le lien ne modifie aucun rendez-vous. La désactivation de Windows et la désinstallation retirent la tâche et l’association reconnues comme appartenant à cette installation. La désinstallation conserve le profil local.

## Vérifier sans toucher à l’agenda personnel

Les contrôles automatisés utilisent des bases et un raccourci temporaires. Ils ne déclenchent ni son ni inscription de tâche réelle.

```powershell
cargo test --lib planning::reminders
cargo test --lib owned::tests
```

Le contrôle de bout en bout des composants Windows se fait dans une machine Windows de test, avec un compte jetable et des rendez-vous fictifs. Il nécessite une application installée, un menu Démarrer fonctionnel et les notifications autorisées.

1. Ouvrir le Planning. Créer un rendez-vous à quelques minutes avec un rappel Windows, une bulle puis une alarme. Vérifier les heures affichées, le masquage des titres et le délai personnalisé.
2. Fermer le mode Planning en gardant la fenêtre active. Cliquer sur la première notification. Vérifier que le centre s’ouvre sur le bon reçu sans nouvelle conversation ni répétition du son.
3. Reporter une bulle, fermer entièrement Issou.AI et attendre l’échéance. Cliquer sur la notification reçue. Vérifier le retour au bon reçu, le maintien de l’horaire du rendez-vous et l’absence de deuxième alerte.
4. Répéter avec le relais désactivé, puis avec une période silencieuse. Contrôler les reçus dans la cloche et l’absence de notification non souhaitée.
5. Déplacer puis supprimer un rendez-vous possédant un report. Vérifier qu’aucun réveil ne reproduit l’ancien rappel. Tester une mise en veille au passage de deux échéances et vérifier le rattrapage.
6. Dans une copie de la machine, tester une mise à jour réussie puis une restauration après échec du premier démarrage. Contrôler le chemin du programme, les arguments du réveil et du protocole, puis la réception d’un rappel.
7. Désactiver les notifications Windows, les réactiver, puis désinstaller le programme. Contrôler le retrait des seuls éléments de cette installation, la préservation des raccourcis étrangers et celle des données locales.
