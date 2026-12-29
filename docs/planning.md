# Planning local d’Issou.AI

Ouvre **Planning** depuis l’accueil, la barre latérale ou le menu des modes. Le jour courant s’ouvre immédiatement. Tu peux conserver l’agenda vide ou saisir tes préférences, puis ajouter tes engagements. Le bouton **Retour** conserve le brouillon de ton chat et son réglage Web.

## Une première journée

1. Dans **Préférences du planning**, choisis les jours et horaires où Issou peut placer une activité. Une plage de 22 h à 6 h se termine le lendemain. Pour bloquer tes heures de travail, ajoute aussi un événement de type **Travail**. Choisis sa répétition et ajoute une période **Repos** si nécessaire.
2. Saisis « Ajoute le dentiste demain de 14 h à 15 h ». Issou enregistre cette demande précise si le créneau est libre. En cas de conflit, il conserve l’engagement existant. Ouvre **Historique** pour revoir ou annuler un changement.
3. Demande « J’ai quoi demain ? ». Tu peux ensuite demander de déplacer un rendez-vous, ajouter des rappels ou préciser « le deuxième » si plusieurs éléments sont affichés. Un nouveau fil retrouve les engagements. Dans ce fil, rappelle le nom de la personne ou la date avant d’utiliser un pronom.
4. Dans **À placer**, saisis le titre, le projet, la durée de travail, la priorité et l’échéance. Le bloc minimum définit le découpage autorisé. Choisis **Organiser la semaine** pour vérifier les propositions. La durée réservée et la durée que tu déclares réalisée sont distinctes.
5. Avec **Semaine**, compare les journées. Clique sur la date pour en voir le détail. Fais glisser la séparation ou utilise ses flèches gauche et droite au clavier. Sur une petite fenêtre, utilise **Conversation** et **Agenda** pour basculer sans perdre ta saisie.

## Parler à Issou

| Demande | Contrôle effectué |
| --- | --- |
| « Demain à 11h j'ai tennis », puis « 30 minutes » | Issou demande la durée et propose un créneau de 11 h à 11 h 30. Confirme pour l’enregistrer. Si tu réponds « Annule » à la demande de durée, l’agenda reste inchangé. |
| « Quand suis-je libre cette semaine ? » | Issou calcule les plages libres dans les horaires autorisés en tenant compte des occupations. |
| « Ajoute Sport demain de 17 h à 18 h », puis « Décale-le de 30 minutes » | Une séance flexible unique peut être décalée directement si elle reste libre. |
| « Supprime mes rendez-vous du mois » | Issou présente les occurrences concernées. Les tâches, le repos et le travail sont conservés. Relis le détail avant de confirmer. |
| « Organise ma semaine prochaine » | Issou place les tâches disponibles. Il indique le temps qui ne tient pas dans la semaine. |
| « Mes rappels », puis « Reporte le rappel numéro 2 de 10 minutes » | Seul le rappel change. Tu peux aussi partir du bouton **Répondre** de la bulle. |
| « Mes préférences » | Issou rappelle les disponibilités, les horaires silencieux, les bilans et les réglages de lecture. |
| « Annule la dernière modification » | Vérifie l’aperçu puis confirme. Pour remonter plus loin, sélectionne la modification dans l’historique. |
| « Annule la dernière réorganisation » | Issou retrouve la dernière répartition enregistrée, même après un autre changement. Si une ancienne entrée ne peut pas être identifiée, ouvre l’historique pour la choisir. |
| « Quand suis-je libre demain après le travail ? » | Issou utilise la fin de ton dernier poste de type **Travail** ce jour-là. Si tu n’en as renseigné aucun, il te le signale et indique les disponibilités de toute la journée. |

Si Issou ne peut pas répondre, un message reste visible dans la conversation et ta saisie est conservée. Tu peux la modifier ou cliquer sur **Réessayer**. Si le message signale une interruption pendant l’enregistrement, vérifie d’abord ton agenda.

L’aperçu montre le détail avant et après. **Ajuster** permet de poursuivre par écrit ou à la voix. Un nouvel aperçu remplace l’ancien. Si tu modifies une fiche entre la proposition et la confirmation, demande une nouvelle proposition. Un accord est lié à un seul changement ou ensemble de changements. L’historique permet de revenir sur une opération après redémarrage en préservant les retouches plus récentes.

Les formulations courantes peuvent être résolues directement par le service local. Les autres passent par le modèle Qwen sélectionné. Issou lui fournit la date locale, les horaires, un extrait du jour pertinent, quelques tâches et le contexte du fil. Les recherches, les totaux et les contrôles de conflit interrogent l’agenda directement. Une longue liste peut être abrégée dans le dialogue. Précise la période ou utilise la loupe pour affiner la recherche. Une phrase ambiguë ou mal interprétée peut nécessiter une reformulation. Vérifie le résumé et les horaires affichés.

## Voix, rappels et confidentialité

- Active le micro à la demande. Les hésitations importantes restent dans le champ pour relecture. Le clavier et les formulaires restent utilisables si la voix est indisponible. Voir [Conversation vocale en français](voix-planning.md).
- Combine plusieurs rappels et délais. La cloche ouvre le centre de notifications. Pour recevoir les notifications après fermeture, active **Autoriser les notifications Windows** dans les préférences sur une installation compatible. Le relais après fermeture et les heures de tranquillité se règlent au même endroit. Voir [Rappels et assistance quotidienne](rappels-planning.md).
- Si plusieurs rappels arrivent ensemble, la bulle indique combien d’autres attendent. La croix replie les rappels dans la cloche. **Répondre à Issou** lie le prochain message au rappel choisi. Un accord écrit à cet endroit ne valide aucune autre proposition.
- Le planning utilise uniquement l’agenda saisi sur ce PC et l’heure locale de Windows. Il n’accède à aucun calendrier distant et ne prend aucun rendez-vous auprès d’un tiers. Les commandes du Planning ne passent ni par le Web ni par la mémoire générale.
- Dans le profil local `%LOCALAPPDATA%\IssouAI`, `planning.sqlite3` contient l’agenda et son historique, `planning-dialogues.sqlite3` les échanges et brouillons, et `planning-rappels.sqlite3` les reçus de rappels. La suppression d’un fil laisse les événements et les rappels en place. Le masquage des notifications ne chiffre pas ces bases.

## Vérifications reproductibles

Depuis la racine du dépôt, réutilise les options de compilation du [guide de compilation](fabrication.md#tests-automatiques). Le diagnostic crée un profil temporaire distinct sous `target\diagnostics`. Le parcours de la fenêtre vérifie les formulaires et les commandes de dialogue locales. Les deux tests facultatifs suivants utilisent respectivement le modèle local 9B et les composants vocaux français du PC.

```powershell
cargo test --locked --offline --release --lib planning -- --test-threads=1
node --test ui/chat/planning.test.js ui/chat/planning-forms.test.js
cargo test --locked --offline --release --lib qualification_planning_9b -- --ignored --nocapture --test-threads=1
cargo test --locked --offline --release --lib boucle_francaise_sapi_sans_peripherique -- --ignored --nocapture --test-threads=1
cargo build --locked --offline --release --bins
Start-Process -FilePath '.\target\release\IssouAI.exe' -ArgumentList '--diagnostic-ui','--essai-planning' -Wait
```

Le test vocal synthétise des phrases en mémoire. Pour vérifier le micro, les haut-parleurs, la réception après fermeture, le lancement par clic réel et la désinstallation, utilise un profil Windows de test et suis les deux guides ci-dessus. Le [compte rendu des contrôles](validation-planning.md) distingue les résultats obtenus avec le modèle réel des simulations.
