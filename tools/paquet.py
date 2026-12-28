"""Je prépare l'archive embarquée à partir d'une liste fermée de composants vérifiés."""
from __future__ import annotations

import hashlib
import json
import re
import stat
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path
from edition import APPLICATION, EDITION, VERSION

PROJET = Path(__file__).resolve().parents[1]
CIBLE = PROJET / "target"
RESSOURCES = PROJET / "resources"
PYTHON = "python-3.14.11-amd64.zip"
PYTHON_SHA = "3cc72b5a42e613a1927f9fcf8c595760164fb488ec86db37bda4d6c6f0e75d6e"


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def verifier(chemin: Path, attendu: str) -> bytes:
    if chemin.is_symlink() or not chemin.is_file():
        raise ValueError(f"Fichier manquant ou redirigé · {chemin.name}")
    contenu = chemin.read_bytes()
    if sha(contenu) != attendu:
        raise ValueError(f"Empreinte invalide · {chemin.name}")
    return contenu


def composants_rust() -> tuple[bytes, dict[str, bytes]]:
    result = subprocess.check_output(
        ["cargo", "metadata", "--offline", "--locked", "--format-version", "1",
         "--filter-platform", "x86_64-pc-windows-msvc"], cwd=PROJET
    )
    cache = json.loads(result)["packages"]
    mentions = ["Issou.AI • Dépendances Cargo du projet Windows (outillage et tests inclus)",
                "Le code amont des dépendances Rust n’a pas été modifié. Sources exactes ci-dessous.",
                "Les fichiers sont regroupés par empreinte pour éviter les copies de licences identiques.", ""]
    licences = {}
    for pkg in sorted(cache, key=lambda p: (p["name"], p["version"])):
        if pkg["name"] == "IssouAI":
            continue
        base = Path(pkg["manifest_path"]).parent
        name, version = pkg["name"], pkg["version"]
        textes = [f for f in base.iterdir()
                  if f.is_file() and re.match("^(LICEN|COPYING|NOTICE|UNLICEN)", f.name, re.I)]
        if name.startswith("webview2-com"):
            textes.append(RESSOURCES / "webview2-rs-MIT.txt")
        if not textes:
            raise ValueError(f"Licence manquante pour {name} {version}")
        mentions += [f"{name} {version} · {pkg['license']}",
                     f"https://crates.io/api/v1/crates/{name}/{version}/download"]
        for fichier in sorted(textes):
            corps = fichier.read_bytes()
            ref = f"rust/{sha(corps)[:24]}.txt"
            licences[ref] = corps
            mentions.append(f"  {fichier.name} → {ref}")
        mentions.append("")
    return "\r\n".join(mentions).encode(), licences


def controle_binaire(data: bytes) -> None:
    if not data.startswith(b"MZ"):
        raise ValueError("Format Windows incorrect.")
    for value in (str(Path.home()), str(Path.home()).replace("\\", "/")):
        for encoding in ("utf-8", "utf-16-le"):
            if value.lower().encode(encoding) in data.lower():
                raise ValueError("Un chemin personnel est resté dans le programme compilé.")


def construire(demo: Path, crt: Path) -> None:
    # La fabrication ne publie rien. Je refuse aussi les jonctions vers dist
    # et je remplace les fichiers finis sans tronquer de lien physique existant.
    candidat = CIBLE / "candidat"
    for dossier in (CIBLE, candidat):
        dossier.mkdir(exist_ok=True)
        info = dossier.lstat()
        if not stat.S_ISDIR(info.st_mode) or getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT:
            raise ValueError(f"Dossier de fabrication redirigé · {dossier}")
    with tempfile.TemporaryDirectory(dir=CIBLE) as temporaire:
        archive = Path(temporaire) / "issou-package.zip"
        index = preparer(demo, crt, archive)
        inventaire = Path(temporaire) / "Inventaire.json"
        inventaire.write_text(json.dumps(index, ensure_ascii=False, indent=2), "utf8")
        taille = archive.stat().st_size
        archive.replace(CIBLE / archive.name)
        inventaire.replace(candidat / inventaire.name)
    print(f"{len(index['files'])} composants vérifiés, {taille/1e6:.2f} Mo compressés.")


def preparer(demo: Path, crt: Path, destination: Path) -> dict:
    inventaire = []
    noms = set()
    with zipfile.ZipFile(destination, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=8) as paquet:
        def ajouter(nom: str, data: bytes, compresse: bool = True) -> None:
            if (nom.lower() in noms or "\\" in nom or nom.startswith("/") or ".." in nom.split("/")
                    or nom.lower().endswith((".gguf", ".log", ".pdb", ".pyc", ".sqlite", ".key", ".sqlite3", ".pem"))):
                raise ValueError(f"Fichier interdit · {nom}")
            noms.add(nom.lower())
            info = zipfile.ZipInfo(nom, (2026, 1, 1, 0, 0, 0))
            info.compress_type = zipfile.ZIP_DEFLATED if compresse else zipfile.ZIP_STORED
            paquet.writestr(info, data, compresslevel=8 if compresse else None)
            if nom != "index.json":
                inventaire.append({"path": nom, "size": len(data), "sha256": sha(data)})

        app = (CIBLE / "release" / "IssouAI.exe").read_bytes()
        controle_binaire(app)
        ajouter(APPLICATION, app)
        for folder, manifest in ((demo / "moteur", "llama-b13605.sha256"), (crt, "vc143.sha256")):
            for entry in (RESSOURCES / manifest).read_text("utf8").splitlines():
                empreinte, nom = entry.split()
                if not re.fullmatch(r"[a-z0-9._-]+\.(?:exe|dll)", nom):
                    raise ValueError(nom)
                ajouter("moteur/" + nom, verifier(folder / nom, empreinte))

        archive = verifier(CIBLE / PYTHON, PYTHON_SHA)
        ajouter(PYTHON, archive, False)
        with zipfile.ZipFile(CIBLE / PYTHON) as runtime:
            ajouter("licences/Python-3.14.11.txt", runtime.read("LICENSE.txt"))
        for origine, nom in (("llama.cpp-MIT.txt", "llama.cpp-MIT.txt"),
                             ("LICENSE-LLVM-OpenMP", "LLVM-OpenMP.txt"),
                             ("Qwen3.5-9B-APACHE-2.0.txt", "Qwen-Apache-2.0.txt")):
            ajouter("licences/" + nom, (demo / "licences" / origine).read_bytes())
        inventaire_rust, textes = composants_rust()
        ajouter("licences/Dependances-Cargo.txt", inventaire_rust)
        for nom, texte in sorted(textes.items()):
            ajouter("licences/" + nom, texte)
        ajouter("licences/Composants.txt", (RESSOURCES / "Composants.txt").read_bytes())
        connecteurs = PROJET / "integrations"
        for fichier in sorted(connecteurs.rglob("*")):
            if fichier.is_file() and fichier.suffix in {".py", ".uplugin", ".md", ".toml"}:
                ajouter(fichier.relative_to(PROJET).as_posix(), fichier.read_bytes())
        index = {"version": VERSION, "edition": EDITION, "files": inventaire}
        ajouter("index.json", json.dumps(index, ensure_ascii=False, indent=2).encode())
    return index


def main(args: list[str]) -> None:
    if len(args) != 3 or args[2] != "--candidat":
        raise SystemExit("Usage · paquet.py DOSSIER_MOTEUR DOSSIER_VC143 --candidat")
    construire(Path(args[0]), Path(args[1]))


if __name__ == "__main__":
    main(sys.argv[1:])
