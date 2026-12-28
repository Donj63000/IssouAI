"""Je contrôle les deux fichiers Windows et le contenu du paquet sans les exécuter."""
import ctypes as ct
from hashlib import sha256
import io
import json
from pathlib import Path
import struct
import sys
from zipfile import ZipFile
from edition import ANCIENS, FICHIERS, EDITION, VERSION

ROOT = Path(__file__).resolve().parents[1]
if __name__ == "__main__" and sys.argv[1:] not in ([], ["--candidat"]):
    raise SystemExit("Option acceptée : --candidat")
DIST = ROOT / "target" / "candidat" if "--candidat" in sys.argv else ROOT / "dist"


def exiger(ok, objet):
    if not ok:
        raise ValueError(f"Vérification en échec · {objet}")


def executables(data):
    exiger(data.startswith(b"MZ") and len(data) >= 128, "signature DOS")
    pe = struct.unpack_from("<I", data, 60)[0]
    exiger(data[pe:pe+6] == b"PE\0\0\x64\x86", "exécutable AMD64")
    exiger(struct.unpack_from("<H", data, pe+24+68)[0] == 2, "interface Windows graphique")
    markers = [str(Path.home()), Path.home().as_posix(), "modele-local.txt\nC:"]
    # Je détecte aussi les chemins relatifs du moteur sans publier le nom du dossier local.
    profil = ROOT / "resources/developpement.txt"
    if profil.is_file():
        relatif = Path(profil.read_text("utf-8-sig").strip())
        if relatif.parts and not relatif.anchor and ".." not in relatif.parts:
            markers.extend([relatif.parts[0] + "\\", relatif.parts[0] + "/"])
    for marker in markers:
        for encoding in ("utf-8", "utf-16-le"):
            exiger(marker.encode(encoding) not in data, "référence locale")


def icone(chemin, beta):
    k = ct.WinDLL("kernel32", use_last_error=True)
    ptr = ct.c_void_p
    k.LoadLibraryExW.argtypes = [ct.c_wchar_p, ptr, ct.c_uint32]
    k.LoadLibraryExW.restype = ptr
    k.FindResourceW.argtypes = [ptr, ptr, ptr]
    k.FindResourceW.restype = ptr
    k.LoadResource.argtypes = [ptr, ptr]
    k.LoadResource.restype = ptr
    k.LockResource.argtypes = [ptr]
    k.LockResource.restype = ptr
    k.SizeofResource.argtypes = [ptr, ptr]
    k.SizeofResource.restype = ct.c_uint32
    k.FreeLibrary.argtypes = [ptr]
    handle = k.LoadLibraryExW(str(chemin), None, 2 | 32)
    exiger(handle, "lecture des ressources Windows")
    try:
        # Windows charge les ressources comme données et n’appelle aucun point d’entrée.
        def ressource(key, kind):
            resource = k.FindResourceW(handle, key, kind)
            if not resource:
                return None
            size = k.SizeofResource(handle, resource)
            buf = k.LockResource(k.LoadResource(handle, resource))
            exiger(buf and size > 0, "ressource d’icône")
            return ct.string_at(buf, size)

        if beta:
            info = ressource(1, 16)
            for texte in (VERSION, f"{VERSION} bêta"):
                exiger(info and (texte + "\0").encode("utf-16-le") in info, "version Windows " + texte)
        groupe = next((data for key in [1, 101, 32512] if (data := ressource(key, 14))), None)
        exiger(groupe, "groupe d’icônes du panda")
        source = (ROOT / "resources/IssouAI.ico").read_bytes()
        count = struct.unpack_from("<H", groupe, 4)[0]
        exiger(count >= 6 and groupe[:6] == source[:6], "nombre d’icônes")
        for i in range(count):
            taille, debut = struct.unpack_from("<II", source, 6+16*i+8)
            identifiant = struct.unpack_from("<H", groupe, 6+14*i+12)[0]
            exiger(ressource(identifiant, 3) == source[debut:debut+taille], f"image {i+1} de l’icône")
        return count
    finally:
        k.FreeLibrary(handle)


def livraison():
    legacy = DIST.name == "dist" and (DIST / ANCIENS[0]).exists()
    fichiers = ANCIENS if legacy else FICHIERS
    app, setup = fichiers[:2]
    names = set(fichiers)
    exiger({x.name for x in DIST.iterdir()} == names | {"SHA256SUMS.txt"}, "composition exacte de la livraison")
    seen = set()
    for line in (DIST / "SHA256SUMS.txt").read_text("utf-8-sig").splitlines():
        expected, name = line.split("  ", 1)
        exiger(name in names and name not in seen, "liste de livraison")
        seen.add(name)
        data = (DIST / name).read_bytes()
        exiger(sha256(data).hexdigest() == expected, name)
        if name.endswith(".exe"):
            executables(data)
            print(f"{name} · {len(data)} octets · {icone(DIST / name, not legacy)} images d’icône")
    exiger(seen == names, "liste incomplète")
    # Je cherche l’archive ZIP dont l’empreinte est incluse dans le fichier de distribution.
    installer = (DIST / setup).read_bytes()
    marker = b"PK\x05\x06"
    index = installer.rfind(marker)
    package = None
    while index >= 0:
        if index+22 <= len(installer):
            length, directory, comment = struct.unpack_from("<IIH", installer, index+12)
            start, end = index-directory-length, index+22+comment
            if (start >= 0 and end <= len(installer) and installer[start:start+4] == b"PK\x03\x04"
                    and installer[index-length:index-length+4] == b"PK\x01\x02"):
                blob = installer[start:end]
                if sha256(blob).hexdigest().encode() in installer:
                    package = blob
                    break
        index = installer.rfind(marker, 0, index)
    exiger(package, "empreinte du paquet embarqué")
    manifest = json.loads((DIST / "Inventaire.json").read_bytes())
    if not legacy:
        exiger(manifest.get("version") == VERSION and manifest.get("edition") == EDITION, "identité de la bêta")
    with ZipFile(io.BytesIO(package)) as z:
        exiger(json.loads(z.read("index.json")) == manifest, "inventaire embarqué")
        declared = {entry["path"] for entry in manifest["files"]}
        exiger(len(declared) == len(manifest["files"]) == len(z.namelist())-1, "noms en double")
        exiger(set(z.namelist()) == declared | {"index.json"}, "fichiers non déclarés")
        exiger(z.read(app) == (DIST / app).read_bytes(), "identité du chat")
        for entry in manifest["files"]:
            name = entry["path"]
            data = z.read(name)
            exiger(name in (app, "python-3.14.11-amd64.zip")
                   or name.startswith(("moteur/", "integrations/", "licences/")), "type de composant")
            exiger(".." not in name.split("/") and "\\" not in name and not name.lower().endswith(
                (".gguf", ".log", ".pdb", ".pyc", ".sqlite", ".key", ".sqlite3", ".pem")), name)
            exiger(len(data) == entry["size"] and sha256(data).hexdigest() == entry["sha256"], name)
        for script in ("commun/canal.py", "blender/issou_blender.py", "unreal/issou_unreal.py"):
            name = "integrations/" + script
            exiger(z.read(name) == (ROOT / name).read_bytes(), name)
        print(f"{len(declared)} fichiers vérifiés, {len(package)} octets compressés")
        print("Dépendances Cargo", z.read("licences/Dependances-Cargo.txt").count(b"https://crates.io/"))


if __name__ == "__main__":
    livraison()
