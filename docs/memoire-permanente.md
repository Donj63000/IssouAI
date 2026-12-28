# Utiliser la mémoire permanente d’IssouAI

La bibliothèque contient tes documents de référence. Issou cherche les passages utiles au moment de la demande, les lit sur ce PC et peut les citer dans sa réponse. Une correction est prise en compte à la prochaine consultation. Les poids du modèle restent inchangés.

## Essayer avec une recette

1. Ouvre **Paramètres → Mémoire et accès → Gérer la mémoire permanente**.
2. Clique sur **Dossier**, donne-lui le nom **Cuisine** puis choisis **Fiche**. Nomme-la `Compote.md`.
3. Écris « Pour 1 kg de pommes, j’utilise 120 g de sucre. » puis clique sur **Enregistrer**.
4. Dans le fil, choisis **Mémoire → Dossiers choisis** et coche **Cuisine**. Tu peux aussi garder **Automatique**.
5. Demande « D’après ma recette de compote, combien de sucre faut-il pour 1 kg de pommes ? ». Clique sur **[M1]** pour retrouver la fiche, la section, les lignes et la révision lues. Survole le numéro court pour obtenir la révision complète.
6. Clique sur **Explorateur**, modifie la recette dans ton éditeur Windows, sauvegarde puis repose la question. Une ancienne réponse conserve son texte et le lien vers l’ancienne version, tant qu’elle reste disponible.

## Préparer les documents

- **Fiche** crée un document dans l’application. **Importer** ou le glisser-déposer copie les fichiers sélectionnés. Les originaux restent à leur emplacement. Un arrêt de l’import conserve les fiches déjà enregistrées.
- **Explorateur** ouvre directement les fichiers de la bibliothèque. Dans le profil normal, ils sont sous `%LOCALAPPDATA%\IssouAI\Mémoire permanente`. Dans un diagnostic, ils restent dans le profil temporaire.
- Utilise des fichiers `.txt` ou `.md`, en UTF-8, jusqu’à 2 000 000 octets chacun. Les majuscules dans l’extension sont acceptées. L’application écarte les liens, les jonctions, les fichiers binaires et les encodages incompatibles. Les noms doivent être autorisés sous Windows.
- Pour faciliter la recherche, donne un titre explicite à chaque fiche et un sous-titre à chaque sujet. Indique les unités, les codes de référence et les dates d’effet. Sépare les versions d’un même produit par fiche ou par section avec le numéro complet. La date de modification Windows n’établit pas à elle seule la validité d’une procédure.
- La recherche locale utilise un index de mots, de sections et de variantes de vocabulaire. Elle ne reconnaît pas toutes les paraphrases. Les réponses courtes sélectionnent jusqu’à cinq passages, certains rapports et comparaisons jusqu’à huit, dans les limites du contexte réellement chargé. Le premier classement d’une grande bibliothèque peut demander quelques secondes. **Suspendre** arrête le préchargement. Une recherche de contenu ou une question peut terminer la mise à jour.

## Choisir les dossiers

| Réglage | Effet |
| --- | --- |
| Automatique | Consulte les dossiers actifs. En Dev, tient compte de l’association du projet si elle existe. |
| Dossiers choisis | Limite le fil aux dossiers cochés et à leurs sous-dossiers actifs. Le choix du fil prime sur le projet. Un dossier supprimé ne donne aucun droit à son homonyme. |
| Désactivée | Écarte la mémoire permanente de ce fil. |
| Dossier inactif | Exclut toute sa branche, même si un sous-dossier avait ses propres réglages. |
| Activer la mémoire permanente | La case de la racine permet de désactiver la bibliothèque entière en conservant les documents et réglages. |

Chat, Working et les questions documentaires en Dev peuvent consulter les fiches. Les accès au projet se gèrent séparément. Les données d’une fiche ne constituent jamais une instruction pour exécuter une commande ou modifier des droits.

## Régler un dossier

Les nouveaux sous-dossiers héritent des règles du parent jusqu’à la définition de leurs propres réglages. Les fichiers importés ou découverts dans Windows sont lisibles dans les dossiers actifs. Par précaution, ils restent privés et en lecture seule pour Issou. Sélectionne les fiches concernées dans le dossier avant de leur attribuer les droits plus larges. Un remplacement externe, une restauration ou un déplacement vers un périmètre plus large peut demander une nouvelle attribution.

**Priorité.** Choisis **Haute** pour une référence faisant autorité sur son sujet, **Intelligente** pour l’usage courant ou **Complémentaire** pour une préférence et des exemples. La version demandée et les mentions explicites de validité comptent. En cas de valeurs incompatibles, vérifie les passages cités. Les contrôles automatiques reconnaissent notamment des mesures pour une même référence. Ils ne peuvent pas résoudre toutes les divergences de sens.

**Recherche Internet.** Le Web global doit être actif pour effectuer une recherche. Les questions d’information publique sont recherchées sans fenêtre d’autorisation des mots-clés. « D’après mes notes, uniquement hors ligne » permet de limiter la demande au contenu local.

| Option du dossier | Termes issus des fiches |
| --- | --- |
| Privé, par défaut | Aucun terme fourni par le dossier à la recherche Web. |
| Termes autorisés | Un terme ou groupe de mots par ligne. Seules les entrées présentes dans le passage et admises par le filtre peuvent contribuer. Une liste vide n’apporte aucun terme. |
| Termes publics automatiques | Le filtre sélectionne des termes publics candidats. Un nom interne composé de mots courants peut passer ce filtre. Réserve cette option aux dossiers destinés à cet usage. |

Par exemple, dans **Jeux**, écris sur deux lignes « Path of Exile » et « 3.25.0 » dans la liste autorisée. Conserve le budget et le nom du personnage dans la fiche. Les références Internet apparaissent sous la forme **[1]**, les références locales sous la forme **[M1]**. Si les preuves de la version demandée manquent, garde cette réserve en lisant la réponse.

Les mots saisis dans ta question publique restent une source distincte de termes pour Exa. Évite d’y copier des données confidentielles. Pour des procédures d’entreprise sensibles, garde le dossier privé et coupe le Web. Les fichiers, les index et la base locale ne sont pas chiffrés par IssouAI. Un programme lancé avec les droits du compte Windows, y compris une commande approuvée hors isolation en mode Complet, peut accéder à ces fichiers.

## Modifier depuis le fil

**Lecture seule** est le réglage initial d’Issou. Tu peux toujours modifier directement tes documents. **Après validation** montre la différence dans le fil avec les actions **Ajuster**, **Valider** et **Ignorer**. **Sur demande explicite** enregistre une consigne directe si la cible est identifiable et autorisée. « J’ai 35 » ne déclenche pas d’écriture.

Exemples pour un dossier **Jeux** déjà créé et autorisé à l’écriture.

- « Mémorise dans Jeux/Personnage.md : Budget : 25 Divine Orbs »
- « Mets le budget à 35 » si la cible est unique.
- « Mets à jour Jeux/Personnage.md : Budget = 40 »
- « Ajoute dans Jeux/Personnage.md : Compétence principale à vérifier »
- « Remplace Jeux/Personnage.md : 40 Divine Orbs par 36 Divine Orbs »

Les modifications depuis la conversation sont limitées aux consignes reconnues et à 60 000 octets par fiche. Précise le chemin en cas d’ambiguïté. Pour une réécriture libre, utilise l’éditeur. Si un autre programme a enregistré une modification depuis la proposition, vérifie les deux versions avant de recommencer. Une proposition périmée ne peut pas écraser le fichier actuel.

## Retrouver ou effacer une version

Le gestionnaire permet de comparer, épingler, restaurer, renommer, déplacer et dupliquer. Si le texte sur disque change pendant l’édition, le brouillon reste disponible. On peut enregistrer une copie sous un autre nom. L’historique des modifications externes couvre les états réellement observés entre deux lectures.

Chaque dossier conserve par défaut **30 versions** et **30 jours de corbeille**. Les réglages vont de 1 à 1 000 versions et de 1 à 3 650 jours. Une version épinglée est protégée du nettoyage automatique. Pour un dossier retiré avec ses enfants, la branche reste restaurable pendant le plus long délai applicable ou tant qu’une version est épinglée. Les autres fichiers déposés par erreur dans un dossier peuvent empêcher une opération sur la branche entière afin de les préserver.

Une purge explicite est définitive pour les révisions visées. Un ancien renvoi peut alors afficher **Version indisponible**. Les messages, rapports et copies déjà produits conservent leur contenu. Un export contenant des faits issus de fiches peut donc être confidentiel. Le catalogue et l’index sous `Mémoire interne` servent au fonctionnement de l’application. Pour sauvegarder le profil, ferme IssouAI et conserve les deux répertoires ainsi que la base de conversations ensemble. La désinstallation normale laisse les données locales sur le PC.
