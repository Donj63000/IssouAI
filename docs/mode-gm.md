# Utiliser le mode GM d’Issou.AI

Si ton 27B fonctionne bien, **garde ton profil actuel comme point de départ**. Tu peux examiner une réponse, voir la mémoire disponible et essayer un autre réglage sans remplacer celui que tu utilises. Le même parcours existe pour le 9B.

## Ouvrir le centre et retrouver une commande

1. Dans **Paramètres → Administration**, coche **Activer le mode Debug / GM**. Attends la confirmation « Mode GM actif ».
2. Clique sur **Ouvrir le centre d’administration** ou sur **Mode GM** dans la barre latérale du chat.
3. Vérifie le **Modèle à administrer** en haut de la navigation. Choisir le 27B ici laisse le modèle du chat inchangé. La vue d’ensemble montre le moteur réellement chargé, qui peut encore être le 9B.

Depuis une conversation, **Examiner cette réponse** ouvre directement le diagnostic du message choisi, même pendant la rédaction.

[Voir le centre d’administration](apercus/gm-accueil.png) · [Comparer des réglages avant de les conserver](apercus/gm-comparaison.png) · [Examiner une réponse du 9B](apercus/gm-reponse.png)

| Raccourci | Effet |
| --- | --- |
| **Ctrl + Maj + P** ou **Commandes** | Ouvre la recherche GM. Essaie « lenteur », « jetons », « memoire » ou « réparer ». Les accents sont facultatifs. |
| **↑** et **↓**, puis **Entrée** | Sélectionne une rubrique ou place le curseur sur la commande. Il reste à déclencher l’action. |
| **Échap** | Ferme d’abord la palette ou la confirmation. Depuis le centre au repos, revient au chat. |
| **Ctrl + K** et **Ctrl + N** dans le chat | Rechercher une conversation et ouvrir un nouveau chat. |

L’activation est mémorisée pour les trois modèles sur ton compte Windows. Elle ne modifie aucun droit de projet. Pour la désactiver, décoche la même case. Les brouillons GM, les courbes et le dernier essai affiché sont alors effacés de l’interface. Les réglages déjà enregistrés restent actifs.

## Essayer un réglage sur ton 27B

1. Ouvre **Profils et essais**. Si un brouillon existe déjà, clique sur **Revenir au profil personnel** pour repartir des valeurs enregistrées. Cela abandonne les changements du brouillon.
2. Dans **Capturer mon 27B**, donne un nom à ta configuration, par exemple « Mon 27B actuel », puis clique sur **Créer la copie**. La copie reste inactive. Tu peux aussi retrouver la référence initiale protégée dans **Historique**.
3. Dans **Modèle et contexte**, change une seule valeur. Pour essayer une autre fenêtre, clique sur **Préparer le palier suivant** et vérifie le nombre de jetons proposé.
4. Clique sur **Tester ces réglages**. Vérifie la réponse de contrôle, le périphérique utilisé et la fenêtre obtenue. Ce test court vérifie que le moteur répond. Pour juger la lecture d’un gros document, il faut aussi essayer un texte de cette taille.
5. Pour mesurer l’écart, ouvre **Profils et essais → Comparer au profil personnel**. Pour garder le résultat, clique sur **Voir les changements**, relis le modèle, la révision et chaque différence, puis confirme avec **Conserver**. Si tu préfères garder l’existant, clique sur **Revenir au profil personnel**.

**Pendant un essai**, le moteur est réservé. Termine d’abord les autres travaux en cours. Si tu cliques sur **Arrêter**, attends la fin du retour au moteur de départ. Le modèle chargé avant l’essai est rechargé si nécessaire. Si aucun modèle n’était chargé, le moteur est libéré. Un manque de mémoire peut empêcher le rechargement. Les réglages enregistrés restent intacts.

### Vérifier le modèle et partager un diagnostic

Depuis **Profils et essais**, clique sur **Vérifier mon 4B**, **Vérifier mon 9B** ou **Vérifier mon 27B**. Le modèle doit être présent sur ce PC. La vérification utilise des questions fictives et le profil enregistré. Il peut y avoir plusieurs rechargements. Le bouton **Arrêter** interrompt les mesures puis laisse le temps au moteur de revenir à son état initial.

- Vérifie d’abord **Profil intact** et **Moteur après essai**. Si un repli ou une erreur est signalé, contrôle le moteur actif avant de poursuivre.
- Déplie les paliers de 4 096 à 262 144 jetons. La capacité confirmée est la fenêtre annoncée par le moteur. Le volume lu est le nombre de jetons d’entrée réellement traités pendant la sonde. Une fenêtre confirmée à 65 536 avec un essai de 2 000 jetons ne valide que cette lecture. La montée s’arrête si les ressources, la mesure ou la réponse sont insuffisantes.
- Déplie les contrôles de réflexion. Les réserves de texte et de réflexion sont partagées par passe. Une réflexion brève peut laisser plus de place au texte. Le texte visible est recompté séparément. Si le moteur ne communique aucun compteur de réflexion, le bilan indique « Indisponible ».
- Clique sur **Afficher le diagnostic avant export** puis sur **Enregistrer le diagnostic…** et choisis un nouveau fichier JSON. L’aperçu est remplacé par le prochain rapport. Le fichier contient les mesures techniques, le modèle et l’édition de l’application. Les questions, réponses, noms de profils, chemins et journaux en sont exclus. L’envoi à un tiers reste manuel.

Ce bilan sert à vérifier le modèle déjà installé. Les tests de livraison d’une installation neuve et de sa réparation ont leur propre rapport.

### Choisir le bon essai

| Commande dans Profils et essais | Ce que tu vérifies |
| --- | --- |
| **Tester ces réglages** | Une courte réponse en français avec le brouillon. |
| **Vérifier mon 4B**, **Vérifier mon 9B** ou **Vérifier mon 27B** | Avec le profil enregistré, le test contrôle une réponse de référence, un changement de rédaction sans redémarrage, un changement de lot ou de sous-lot avec rechargement, une annulation volontaire et le retour au profil. |
| **Comparer au profil personnel** | Compare le brouillon au profil enregistré du même modèle. Ouvre chaque résultat pour lire les réponses et vérifier les erreurs ou les coupures. |
| **Optimiser mon IA** | Essaie une variante du sous-lot ou du lot à partir du profil enregistré. Si une variante est proposée, **Préparer cette variante** ouvre l’aperçu des changements. Il faut encore confirmer pour l’appliquer. |

La comparaison alterne l’ordre des deux profils sur cinq demandes fixes en français. Elles portent sur l’accord grammatical, un calcul avec unité, le format JSON, un document long et deux documents contradictoires. Le chargement est chronométré à part et la chauffe est exclue. Les changements de calcul peuvent entraîner plusieurs rechargements.

La **médiane** est la valeur du milieu après classement des cinq résultats. Le gain affiché est la médiane des gains calculés paire par paire. La recommandation exige au moins **5 % de gain médian et quatre paires favorables sur cinq**, avec des réponses correctes et complètes. Un repli matériel, des mesures manquantes, des volumes de jetons différents ou des écarts trop dispersés peuvent donner **Gain non établi**. Dans ce cas, garde le réglage de départ. Le contenu exact du cache reste inconnu et le style est à juger en lisant les réponses.

Ces essais restent locaux, sur des données fictives, sans recherche Web ni exécution Dev. Pour les cinq paires, Issou.AI fixe le même plafond de sortie et désactive la réflexion. Si les plafonds de réflexion diffèrent, un calcul séparé compare les deux efforts sans recommander de variante. Les limites Web, mémoire et agents se vérifient dans leurs rubriques.

## Lire les mesures et comprendre une réponse

[Voir le tableau avec le moteur 9B chargé et les mesures de la carte NVIDIA](apercus/gm-charge.png)

**Vue d’ensemble** ne lance aucune génération. Tant qu’elle est visible, elle relève les ressources environ une fois par seconde et conserve jusqu’à 120 points. Un changement de processus remet les courbes à zéro. **Suspendre les mesures** interrompt les relevés. **Effacer les courbes** laisse les conversations et les journaux intacts.

- La **RAM disponible** concerne le PC. La RAM d’Issou.AI et celle du moteur concernent deux processus distincts. Le pic du moteur remonte à son démarrage.
- La **VRAM libre au chargement** est un relevé de départ. La VRAM et la charge GPU du moteur dépendent des compteurs que Windows peut rattacher à sa carte et à son processus. **Indisponible** signifie que la mesure manque. Le CPU nécessite deux relevés.
- Le **premier texte généré** peut précéder son affichage dans le chat, notamment quand Issou.AI vérifie les sources. Le débit en jetons par seconde concerne un appel. Une mission peut en nécessiter plusieurs.

Dans **Réponses**, choisis le message du fil courant. Tu peux suivre les étapes, l’arrêt, les appels cumulés et les références Web `[1]` ou mémoire `[M1]`. **Où passent mes jetons ?** détaille le premier appel de rédaction. Les entrées sont estimées, les sorties indiquent des plafonds. Le cumul de la mission peut dépasser la fenêtre d’un appel. Une ancienne réponse ou une demande faite hors GM peut manquer de détails. La consultation ne relance ni le modèle ni Internet.

## Régler le modèle et la mémoire du PC

Dans **Modèle et contexte**, **Vérifier** contrôle les fichiers locaux. **Précharger** prépare le modèle avec ses réglages enregistrés et vérifie une réponse. **Redémarrer** relance le moteur. **Libérer** arrête le moteur actif d’Issou.AI, même si tu consultes le profil de l’autre modèle. Pour installer un modèle manquant, utilise **Paramètres → Général**.

Un **jeton** représente un morceau de texte. La fenêtre doit accueillir la question, les consignes, les échanges précédents, les pièces, les sources et la sortie. Compare le choix du profil, le besoin calculé, la fenêtre demandée et la capacité confirmée. Si la mémoire manque, le moteur peut réduire la fenêtre sans modifier ton choix enregistré.

| Réglage | Valeurs et effet |
| --- | --- |
| Contexte | Auto ou 4 096, 8 192, 16 384, 32 768, 65 536, 131 072 ou 262 144 jetons. Une fenêtre plus grande demande davantage de mémoire. |
| Température | 0,05 à 1,20. Une valeur élevée varie davantage le vocabulaire. |
| Top P et Top K | Top P va de 0,10 à 1. Réduis-le pour privilégier les choix les plus probables. Top K limite le nombre de candidats à chaque étape entre 1 et 100. |
| Pénalité de répétition | 1 à 1,30. Une valeur élevée décourage les répétitions. |
| Réponse en Chat, Working ou Dev | 0 pour Auto, ou 64 à 32 768 jetons par passe. La place restante peut réduire la sortie. |
| Réflexion | 0 pour Auto, ou 64 à 12 288 jetons, dans la limite du serveur. Active le raisonnement dans le chat pour l’utiliser. En Working et Dev, le raisonnement active le travail en équipe. |
| Carte de calcul | Automatique, processeur seul ou carte trouvée avec **Détecter les cartes Vulkan**. Si une carte manque, vérifie l’éventuel repli sur le processeur. |
| Fils CPU | 1 à 64 selon le PC. Le réglage initial est de 6 fils. |
| Lot et sous-lot | 32, 64, 128, 256, 512 ou 1 024 jetons. Le sous-lot doit tenir dans le lot. Les valeurs initiales sont 256 et 128. |
| Réserve vidéo | 0 pour Auto, soit 1 792 Mio sur le 27B et 1 024 Mio sur le 4B et le 9B, ou 512 à 8 192 Mio. |
| Libération automatique | 1 à 120 minutes de repos, environ 6 minutes par défaut. Avec 0, le modèle reste en mémoire jusqu’à sa libération ou son remplacement. |

Les réglages de rédaction s’appliquent aux prochaines réponses ordinaires. Les outils gardent leurs formats structurés. Les changements de carte, de fils ou de lots prennent effet au chargement. **Voir les consignes communes** ouvre **Paramètres → Instructions**. Les sections Communes, Chat, Working et Dev acceptent chacune 1 800 caractères et sont partagées entre les deux modèles.

## Examiner Internet, les fiches et les outils

### Internet

Le diagnostic distingue les pages lues, les simples extraits et les versions encore non vérifiées. **Automatique** adapte la profondeur à la question. Les nombres ci-dessous sont des maximums.

| Profondeur | Requêtes | Sources | Durée |
| --- | --- | --- | --- |
| Courte demande | 2 | 8 | 35 s |
| Comparaison ou version | 4 | 12 | 60 s |
| Recherche détaillée | 8 | 24 | 90 s |
| Personnalisée | 1 à 8 | 1 à 24 | 10 à 90 s |

Une seule source empêche le recoupement. Un délai court peut interrompre les lectures. **Tester Internet** envoie une des demandes publiques proposées à Exa et consomme du quota. Le test utilise les limites enregistrées. Active le Web dans le chat et quitte la connexion 3D pour le lancer.

### Mémoire

**Tester la question** indique les fiches autorisées, les exclusions et les passages classés avec la sélection et les limites enregistrées. La question reste locale, sans génération ni Web. Elle doit tenir dans 4 096 octets. Le plafond accepte 0 pour Auto ou 1 à 8 passages. La sélection habituelle va jusqu’à cinq passages et jusqu’à huit pour Working ou une analyse.

Si une fiche manque, vérifie d’abord le fil, le projet et les dossiers autorisés. Utilise ensuite **Vérifier l’index**. **Reconstruire l’index** demande confirmation et conserve les fiches, leurs versions, la corbeille et les droits.

### Working, Dev et 3D

Un cycle correspond à une étape de travail avant une éventuelle reprise. Le total inclut les appels déjà effectués. Règle les plafonds de Chat et Working dans **Working**, ceux de Dev dans **Dev et 3D**. Le total doit au moins couvrir un cycle. Sans équipe, le plafond reste de 14 appels.

| Mode | Appels par cycle | Appels au total |
| --- | --- | --- |
| Chat | 1 à 14 | 1 à 14 |
| Working | 1 à 14 | 1 à 28 |
| Dev | 1 à 20 | 1 à 72 |

Dans Working, vérifie les objectifs et les fichiers produits. Dans Dev, compare la révision testée à la révision actuelle avant d’essayer un projet. **Examiner les sélections 3D** relit la sélection de Blender et d’Unreal sans modifier la scène. Si une action demeure non confirmée, contrôle son effet dans l’éditeur avant toute reprise.

## Conserver, partager ou revenir en arrière

- Pour **garder une variante**, crée ou duplique une copie dans **Profils et essais** avec un nom unique de 1 à 64 caractères. Tu peux conserver 64 profils par modèle. **Charger dans le brouillon** permet d’examiner une copie avant **Voir les changements → Conserver**. Si la révision a changé, relis les nouvelles valeurs avant de reprendre le brouillon.
- Pour **partager des réglages**, clique sur **Exporter le brouillon** et relis les réglages et limites avant l’enregistrement dans un nouveau fichier JSON. Les consignes, conversations, fiches, chemins, droits et poids du modèle en sont exclus. Pour l’import, sélectionne le même modèle, donne un nom à la copie puis clique sur **Importer**. Le fichier est limité à 32 Kio. Vérifie la carte et le contexte sur le PC destinataire avant d’appliquer la copie inactive.
- Pour **annuler un changement déjà conservé**, choisis une version ou le profil personnel initial dans **Historique**, vérifie les différences et clique sur **Restaurer**. L’historique conserve jusqu’à 50 entrées par modèle en plus de la référence initiale. La restauration crée une nouvelle révision du modèle sélectionné. Les consignes communes et l’autre modèle restent inchangés.

## Maintenance et récupération

Dans **Maintenance et journaux**, commence par **Vérifier l’installation**, **Vérifier le 27B** ou **Vérifier Python** selon le problème. Ces contrôles sont locaux. **Réparer Python** utilise l’archive vérifiée d’Issou.AI. La réparation des poids nécessite une installation reconnue et un moteur libéré. Un téléchargement de remplacement demande ton accord si le fichier est endommagé.

**Revenir au dernier profil valide** restaure ensemble les réglages du 4B, du 9B et du 27B et les consignes communes. Utilise cette option si les préférences sont illisibles. Pour corriger un seul modèle, privilégie son historique.

Si l’application ne s’ouvre plus, ferme les autres instances d’Issou.AI. Dans l’Explorateur Windows, ouvre le dossier de l’application, puis ouvre PowerShell dans ce dossier. Adapte le nom entre apostrophes au fichier de ton application.

```powershell
$application = (Get-Item -LiteralPath '.\IssouAI.exe').FullName
& $application --secours-gm
```

La fenêtre de secours compare la révision actuelle et la copie vérifiée avant de demander confirmation. Elle conserve les conversations, les projets et les fiches. Attends la confirmation de restauration puis relance normalement Issou.AI. La copie de secours se trouve dans la base locale. Si la base ou la copie est inaccessible, ce secours ne peut pas restaurer les préférences.

### Préparer une demande d’assistance

**Voir les événements** affiche jusqu’à 500 événements GM sur sept jours. Filtre par rubrique ou coche **Incidents seulement**. **Effacer le journal GM** supprime ce journal après confirmation et conserve les profils et les conversations.

Clique sur **Prévisualiser le rapport**, relis le JSON puis choisis **Exporter ce rapport** pour en garder une copie locale. Il contient la version, le modèle sélectionné, sa disponibilité et les événements techniques. Le rapport exclut les conversations, les commandes du terminal, les noms de profils et les chemins personnels. L’export n’effectue aucun envoi automatique.
