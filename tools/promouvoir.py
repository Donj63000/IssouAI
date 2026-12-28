"""Publication locale d’un candidat qualifié sur le 9B et sur la machine cible.

Après les contrôles réels du candidat final, consigner le résultat dans un
JSON UTF-8. « sha256 » est l’empreinte des octets de target/candidat/SHA256SUMS.txt,
qui lie les deux exécutables, l’inventaire et les mentions. « version » reprend
Inventaire.json. Exemple de structure à renseigner avec les mesures réelles.

    {"profil":"candidat","version":"…","sha256":"…","modele":"9B",
     "controles":{"hors_ligne":true,"installateur":true,
                  "python":true,"rust":true,"stocks":true,
                  "windows_propre":true,"reparation":true,"relance_hors_ligne":true},
     "cible":{...}}

« cible » reprend l'objet du rapport installation-*.json du PC Radeon.
Le moteur doit avoir confirmé le palier demandé (contexte_confirme à true,
contexte_demande et contexte identiques, 4096 ou 8192 jetons).
Ne pas y placer d’identifiant Windows, de chemin personnel ou de conversation.

    py -3 -B tools/promouvoir.py --rapport target/qualification.json
    py -3 -B tools/promouvoir.py --recuperer
    py -3 -B tools/promouvoir.py --restaurer

Fermer au préalable les exécutables de dist. Une relance récupère d’abord
une opération interrompue. Le rapport atteste les essais, le script ne les
rejoue pas. Il revérifie hors ligne le paquet du candidat et le résultat.
Conserver target/promotion pour pouvoir restaurer la livraison précédente.
"""
import argparse
from contextlib import contextmanager, suppress
from hashlib import file_digest
import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import sys
from uuid import uuid4
from edition import ANCIENS, FICHIERS, EDITION, VERSION

RACINE = Path(__file__).resolve().parents[1]
SOMMES = "SHA256SUMS.txt"
CONTROLES = ("hors_ligne", "installateur", "python", "rust", "stocks",
             "windows_propre", "reparation", "relance_hors_ligne")


def exiger(condition, message):
    if not condition:
        raise ValueError(message)


def ordinaire(chemin, dossier=False):
    info = chemin.lstat()
    nature = stat.S_ISDIR if dossier else stat.S_ISREG
    redirige = getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT
    exiger(nature(info.st_mode) and not redirige, f"Chemin redirigé ou invalide · {chemin}")
    return info


def empreinte(chemin):
    with chemin.open("rb") as flux:
        return file_digest(flux, "sha256").hexdigest()


def noms(dossier):
    return ANCIENS if (dossier / ANCIENS[0]).exists() else FICHIERS


def verifier_fichiers(dossier):
    ordinaire(dossier, True)
    fichiers = noms(dossier)
    attendus = {*fichiers, SOMMES}
    exiger({f.name for f in dossier.iterdir()} == attendus,
           f"Les cinq fichiers de livraison sont attendus, sans autre fichier · {dossier}")
    for nom in attendus:
        exiger(ordinaire(dossier / nom).st_size > 0, f"Fichier vide · {nom}")
    source = dossier / SOMMES
    signature = empreinte(source)
    trouves = set()
    for ligne in source.read_text("utf-8-sig").splitlines():
        valeur, nom = ligne.split("  ", 1)
        exiger(nom in fichiers and nom not in trouves, "Inventaire d’empreintes invalide")
        exiger(valeur == empreinte(dossier / nom), f"Empreinte différente · {nom}")
        trouves.add(nom)
    exiger(trouves == set(fichiers) and signature == empreinte(source), "Empreintes incomplètes ou modifiées")
    return signature


def verifier_rapport(candidat, rapport):
    resultat = json.loads(rapport.read_text("utf-8-sig"))
    exiger(isinstance(resultat, dict) and resultat.get("profil") == "candidat"
           and resultat.get("modele") == "9B", "Profil candidat ou modèle 9B absent")
    signature = verifier_fichiers(candidat)
    exiger(resultat.get("sha256") == signature, "Ce rapport concerne une autre livraison")
    identite = json.loads((candidat / "Inventaire.json").read_bytes())
    exiger(noms(candidat) == FICHIERS and identite.get("edition") == EDITION
           and resultat.get("version") == identite.get("version") == VERSION,
           "Version du rapport incompatible")
    preuves = resultat.get("controles")
    exiger(isinstance(preuves, dict), "Contrôles de qualification absents")
    for cle in CONTROLES:
        exiger(preuves.get(cle) is True, f"Contrôle absent ou en échec · {cle}")
    cible = resultat.get("cible")
    exiger(isinstance(cible, dict) and cible.get("version") == VERSION and cible.get("edition") == EDITION
           and cible.get("application_sha256") == empreinte(candidat / FICHIERS[0])
           and cible.get("installateur_sha256") == empreinte(candidat / FICHIERS[1]),
           "Rapport d’installation de la cible absent ou concernant d’autres exécutables")
    exiger(cible.get("modele") == "Qwen 3.8 27B" and cible.get("poids_empruntes") is False
           and cible.get("ouverture") is True and cible.get("backend") == "Vulkan"
           and re.search(r"\bRX\s+7900\s+XT\b", str(cible.get("carte")), re.I),
           "Premier démarrage du 27B sur Radeon RX 7900 XT non confirmé")
    exiger(cible.get("contexte_confirme") is True
           and type(cible.get("contexte")) is int and cible["contexte"] in (4096, 8192)
           and cible.get("contexte_demande") == cible["contexte"],
           "Fenêtre de contexte du 27B non confirmée par le moteur")
    essais = cible.get("essais")
    exiger(isinstance(essais, list) and len(essais) == 3 and all(
        isinstance(e, dict) and e.get("valide") is True and e.get("essai") == attendu
        for e, attendu in zip(essais, ("premier", "structure", "raisonnement"))
    ), "Les trois échanges avec le 27B doivent avoir réussi")
    return signature


def verifier_paquet(racine, candidat):
    # Le vérificateur de livraison examine le PE, les icônes, l’archive ZIP
    # embarquée et l’identité de l’application, sans lancer les exécutables.
    commande = [sys.executable, "-B", str(racine / "tools/verifier_livraison.py")]
    if candidat:
        commande.append("--candidat")
    subprocess.run(commande, cwd=racine, check=True)


@contextmanager
def verrou(base):
    chemin = base / "verrou"
    if chemin.exists():
        ordinaire(chemin)
    with chemin.open("a+b") as flux:
        # Windows libère le verrou même si le processus s’interrompt brutalement.
        if os.name == "nt":
            import msvcrt
            flux.seek(0)
            msvcrt.locking(flux.fileno(), msvcrt.LK_NBLCK, 1)
        else:
            import fcntl
            fcntl.flock(flux, fcntl.LOCK_EX | fcntl.LOCK_NB)
        yield


def lire_journal(chemin):
    ordinaire(chemin)
    journal = json.loads(chemin.read_bytes())
    exiger(re.fullmatch("[0-9a-f]{32}", journal["id"]), "Identifiant de transaction invalide")
    exiger(re.fullmatch("[0-9a-f]{64}", journal["apres"]), "Révision de destination invalide")
    exiger(journal["avant"] in (None, "") or re.fullmatch("[0-9a-f]{64}", journal["avant"]),
           "Révision de récupération invalide")
    dossier = chemin.parent / journal["id"]
    ordinaire(dossier, True)
    return dossier, journal


def etat(dossier):
    if not os.path.lexists(dossier):
        return None
    ordinaire(dossier, True)
    if not any(dossier.iterdir()):
        return ""
    return verifier_fichiers(dossier)


def deplacer(source, destination):
    exiger(not os.path.lexists(destination), f"Destination déjà présente · {destination}")
    source.rename(destination)


def recuperer(dist, journal):
    """Je rétablis la paire précédente avant toute autre tentative de publication."""
    if not os.path.lexists(journal):
        return
    dossier, transaction = lire_journal(journal)
    avant = dossier / "avant"
    original = transaction["avant"]
    if os.path.lexists(avant):
        exiger(original is not None and etat(avant) == original, "Sauvegarde altérée, récupération suspendue")
    elif original is not None:
        # Arrêt avant le premier renommage ou juste après la restauration.
        exiger(etat(dist) == original, "Livraison d’origine introuvable, récupération suspendue")
        journal.unlink()
        return
    if os.path.lexists(dist):
        # Un autre dossier a pu être créé entre-temps. Je ne déplace que le
        # dossier dont l’identité a été relevée juste avant sa mise en place.
        info = ordinaire(dist, True)
        exiger([info.st_dev, info.st_ino] == transaction["identite"],
               "Le dossier dist a changé, récupération suspendue")
        deplacer(dist, dossier / "refus")
    if original is not None:
        deplacer(avant, dist)
    exiger(etat(dist) == original, "Restauration à vérifier")
    journal.unlink()


def basculer(racine, source, attendu, precedent, controle):
    # Seul le candidat est recopié. L’ancienne paire reste sur la même unité
    # par renommage. Aucune fenêtre ne présente deux versions dans un même dist.
    dist = racine / "dist"
    base = racine / "target/promotion"
    journal = base / "en-cours.json"
    if precedent == attendu:
        return "Cette paire est déjà en place."
    if precedent:
        for nom in noms(dist)[:2]:
            # Détecter un exécutable verrouillé avant d’écarter la paire active.
            with (dist / nom).open("r+b"):
                pass
    dossier = base / uuid4().hex
    dossier.mkdir()
    copie = dossier / "copie"
    copie.mkdir()
    fichiers = noms(source)
    try:
        for nom in (*fichiers, SOMMES):
            with (source / nom).open("rb") as lecture, (copie / nom).open("xb") as ecriture:
                shutil.copyfileobj(lecture, ecriture, length=1024 * 1024)
                ecriture.flush()
                os.fsync(ecriture.fileno())
        exiger(verifier_fichiers(copie) == attendu, "La copie diffère du candidat vérifié")
        exiger(etat(dist) == precedent, "La livraison active a été modifiée pendant la copie")
        info = ordinaire(copie, True)
        transaction = {"id": dossier.name, "avant": precedent, "apres": attendu,
                       "identite": [info.st_dev, info.st_ino]}
        preparation = dossier / "operation.json"
        with preparation.open("x", encoding="utf-8") as flux:
            json.dump(transaction, flux)
            flux.flush()
            os.fsync(flux.fileno())
        deplacer(preparation, journal)
        if precedent is not None:
            deplacer(dist, dossier / "avant")
        deplacer(copie, dist)
        if controle:
            verifier_paquet(racine, False)
        exiger(verifier_fichiers(dist) == attendu, "La livraison finale diffère du candidat")
        os.replace(journal, base / "derniere.json")
    except Exception:
        recuperer(dist, journal)
        # Je retire seulement ma copie temporaire, jamais une ancienne paire
        # ou un dossier extérieur aux fichiers que je viens de créer.
        if copie.is_dir():
            for nom in (*fichiers, SOMMES):
                with suppress(OSError):
                    (copie / nom).unlink()
            with suppress(OSError):
                copie.rmdir()
        raise
    return f"Paire vérifiée · {attendu}" + (f"\nSauvegarde · {dossier / 'avant'}" if precedent else "")


def executer(racine, rapport=None, *, restaurer=False, recuperation=False):
    racine = racine.resolve(strict=True)
    dist = racine / "dist"
    ordinaire(racine / "target", True)
    base = racine / "target/promotion"
    base.mkdir(exist_ok=True)
    ordinaire(base, True)
    with verrou(base):
        recuperer(dist, base / "en-cours.json")
        if recuperation:
            return "Aucune transaction laissée en cours."
        precedent = etat(dist)
        if restaurer:
            dossier, derniere = lire_journal(base / "derniere.json")
            source = dossier / "avant"
            exiger(precedent == derniere["apres"], "La paire active ne correspond plus au journal")
            exiger(derniere["avant"] and verifier_fichiers(source) == derniere["avant"],
                   "Aucune paire précédente vérifiée")
            # Les intégrations du dépôt peuvent avoir évolué depuis cette version.
            return basculer(racine, source, derniere["avant"], precedent, False)
        candidat = racine / "target/candidat"
        exiger(rapport is not None, "Rapport de qualification requis")
        attendu = verifier_rapport(candidat, rapport)
        verifier_paquet(racine, True)
        exiger(verifier_fichiers(candidat) == attendu, "Candidat modifié pendant le contrôle")
        return basculer(racine, candidat, attendu, precedent, True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    action = parser.add_mutually_exclusive_group(required=True)
    action.add_argument("--rapport", type=Path, help="qualification du candidat final")
    action.add_argument("--restaurer", action="store_true", help="réinstaller la paire précédente")
    action.add_argument("--recuperer", action="store_true", help="rétablir une publication interrompue")
    args = parser.parse_args()
    try:
        print(executer(RACINE, args.rapport, restaurer=args.restaurer, recuperation=args.recuperer))
    except (OSError, ValueError, TypeError, KeyError, subprocess.CalledProcessError) as erreur:
        raise SystemExit(f"Livraison interrompue · {erreur}") from erreur
