"""Identité commune du binaire, du paquet et des deux fichiers à publier."""
from pathlib import Path
import tomllib

RACINE = Path(__file__).resolve().parents[1]
VERSION = tomllib.loads((RACINE / "Cargo.toml").read_text("utf8"))["package"]["version"]
_noms = dict(line.split("=", 1) for line in Path(__file__).with_suffix(".txt").read_text("utf8").splitlines())
APPLICATION, INSTALLATEUR, EDITION = (_noms[k] for k in ("APPLICATION", "INSTALLATEUR", "EDITION"))
if APPLICATION != f"IssouAIV{VERSION}[BETA].exe" or INSTALLATEUR != f"IssouInstallV{VERSION}.exe":
    raise ValueError("La version Cargo et les noms de l’édition bêta diffèrent.")
FICHIERS = (APPLICATION, INSTALLATEUR, "Inventaire.json", "Composants.txt")
ANCIENS = ("IssouAI.exe", "IssouInstaller.exe", *FICHIERS[2:])
