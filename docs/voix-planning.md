# Converser avec le Planning en français

L’agenda reste accessible au clavier. Pour parler, vérifie d’abord les deux composants français de Windows dans **Voix locale** pendant l’installation ou dans **Réglages du planning → Conversation vocale → Vérifier la voix locale**. Le contrôle affiche le moteur de dictée et la voix de lecture détectés. Il n’ouvre ni le microphone ni les haut-parleurs.

## Utilisation

1. Ouvre le Planning, active le micro et attends l’indication d’écoute. Essaie une demande courte, par exemple « Qu’est-ce que j’ai demain matin ? ».
2. Fais une pause à la fin de la phrase. Relis les noms, jours et heures avant de confirmer un changement. Si la reconnaissance est incertaine, corrige le texte au clavier.
3. Dans les réglages, choisis si Issou doit lire les réponses vocales et règle le débit. Le volume est commun à la voix et aux sonneries dans l’application. Tu peux couper uniquement les sonneries.

Chaque écoute dure au maximum 40 secondes. Après environ 8 secondes de silence initial, le micro se ferme. Une interruption ou un dépassement de durée annule la dictée en cours. L’arrêt vocal interrompt également une réponse en cours de lecture.

## Composant absent ou micro inaccessible

- Dans les paramètres de Windows, ouvre **Heure et langue → Langue et région**. Ajoute **Français (France)** si nécessaire. Dans les options de cette langue, cherche la reconnaissance vocale de base et la synthèse vocale. Windows peut demander une connexion pour installer ces composants. [Aide Microsoft sur les fonctionnalités vocales](https://support.microsoft.com/fr-fr/windows/hardware/input-devices/manage-the-language-and-keyboard-input-layout-settings-in-windows)
- Relance Issou et vérifie à nouveau la présence des moteurs. Issou utilise les composants Microsoft de bureau compatibles SAPI. Une voix proposée par un autre programme peut être incompatible. Aucun service de dictée en ligne ne prend le relais.
- Si la dictée est détectée mais échoue, vérifie le périphérique d’entrée par défaut et l’accès des applications de bureau au microphone dans les paramètres de confidentialité de Windows. Pour une lecture inaudible, vérifie la sortie audio et le mélangeur de volume.

## Données et vérification technique

Le moteur vocal tourne sur le PC. Issou ne crée pas de fichier audio et transmet uniquement le texte reconnu à la vue du Planning. Une demande envoyée suit les règles de conservation des messages écrits. Les rappels sonores ne se superposent pas à la dictée ou à la lecture.

Le test facultatif suivant transmet quatre phrases synthétiques au moteur de reconnaissance par un flux PCM en mémoire. Il vérifie une confirmation, deux horaires et un nombre. Il ne valide ni le micro physique, ni les haut-parleurs, ni la qualité de reconnaissance en environnement bruyant.

```powershell
cargo test --locked --offline --lib boucle_francaise_sapi_sans_peripherique -- --ignored --nocapture --test-threads=1
```
