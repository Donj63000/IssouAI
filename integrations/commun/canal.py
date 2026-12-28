"""Canal local temporaire entre l’éditeur choisi et Issou.AI.

Le contenu de la requête est toujours de la donnée. Aucune commande ne peut fournir du Python.
"""
import atexit
import hashlib
import json
import math
import os
from pathlib import Path
import re
import secrets
import time

VERSION = 1
FORMES = {"box", "sphere", "cylinder", "cone"}
LUMIERES = {"point", "spot", "sun", "area"}
TRANSFORMATIONS = {"move", "rotate", "scale", "material", "energy", "tint"}
ECHANGES = {"import_glb", "export_glb"}
ACTIONS = FORMES | LUMIERES | TRANSFORMATIONS | ECHANGES


class ErreurApplication(RuntimeError):
    """L'éditeur a commencé l'opération. Son annulation n'est pas garantie."""


def identifiant():
    return secrets.token_hex(12)


def serialiser(objet):
    return json.dumps(objet, sort_keys=True, ensure_ascii=False, separators=(",", ":"), allow_nan=False)


def empreinte(objet):
    return hashlib.sha256(serialiser(objet).encode("utf-8")).hexdigest()


def ecrire(path, data):
    tmp = path.with_suffix("." + identifiant() + ".tmp")
    with tmp.open("x", encoding="utf-8") as flux:
        flux.write(serialiser(data))
    os.replace(tmp, path)


def lire(path):
    if path.is_symlink() or path.stat().st_size > 512_000:
        raise ValueError("Message trop long ou redirigé.")
    return json.loads(path.read_text(encoding="utf-8"))


def verifier(actions, selection):
    if not isinstance(actions, list) or not 1 <= len(actions) <= 48:
        raise ValueError("Le lot doit contenir de 1 à 48 actions.")
    cumul = 0
    for a in actions:
        if set(a) != {"kind", "target", "label", "values"}:
            raise ValueError("Champs inattendus.")
        kind, target, label, v = a["kind"], a["target"], a["label"], a["values"]
        if kind not in ACTIONS or type(target) is not int or target < 0:
            raise ValueError("Action non autorisée.")
        if not isinstance(label, str) or len(label) > 60 or any(c in label for c in "/\\:\r\n\x00"):
            raise ValueError("Nom d’objet refusé.")
        if not isinstance(v, list) or not all(type(n) in (float, int) and math.isfinite(n) and abs(n) <= 100000 for n in v):
            raise ValueError("Valeurs invalides.")
        if kind in FORMES:
            valid = target == 0 and len(v) in (9, 12) and all(0.001 <= n <= 200 for n in v[3:6])
        elif kind in LUMIERES:
            valid = target == 0 and len(v) in (7, 10) and v[3] >= 0
        elif kind in TRANSFORMATIONS:
            valid = 1 <= target <= len(selection) and len(v) == (1 if kind == "energy" else 3)
            if kind == "scale":
                valid = valid and all(0.001 <= n <= 100 for n in v)
            if kind == "energy":
                valid = valid and v[0] >= 0
        else:
            valid = not v and target == 0 and len(actions) == 1
            if kind == "export_glb":
                valid = valid and bool(selection)
        rgb = v[6:9] if kind in FORMES else v[4:7] if kind in LUMIERES else v if kind in ("material", "tint") else []
        if not valid or not all(0 <= n <= 1 for n in rgb):
            raise ValueError("Dimensions, couleur ou sélection incorrectes.")
        cumul += 1
    return cumul


class Session:
    def __init__(self, adapter, root=None):
        self.editor = adapter
        self.id = identifiant()
        self.token = secrets.token_hex(32)
        self.closed = False
        self.created = time.monotonic()
        parent = Path(root) if root else Path(os.environ["LOCALAPPDATA"]) / "IssouAI" / "Passerelles"
        self.path = parent / self.id
        self.path.mkdir(exist_ok=False, parents=True)
        self.pending = {}
        self.last = 0
        self.refresh()
        atexit.register(self.close)

    def close(self, keep_reply=False):
        if not self.closed:
            self.closed = True
            try:
                (self.path / "session.json").unlink(missing_ok=True)
                if not keep_reply:
                    self.path.rmdir()
            except OSError:
                pass

    def refresh(self):
        now = time.monotonic()
        if now - self.last < 2:
            return
        self.last = now
        ecrire(self.path / "session.json", {
            "id": self.id, "token": self.token, "protocol": VERSION, "pid": os.getpid(),
            "name": self.editor.name, "version": self.editor.version, "project": self.editor.project(),
            "capabilities": sorted(self.editor.capabilities), "time": int(time.time()),
        })
        self.pending = {k: v for k, v in self.pending.items() if v[0] > now}

    def handle(self, request):
        if (self.closed or request.get("session") != self.id or request.get("protocol") != VERSION
                or not secrets.compare_digest(request.get("token", ""), self.token)):
            raise PermissionError("Session non autorisée.")
        if not re.fullmatch(r"[a-f0-9]{24}", request["id"]) or not time.time() <= request["expires"] <= time.time() + 180:
            raise ValueError("Autorisation expirée.")
        op = request["op"]
        if op == "close":
            self.close(keep_reply=True)
            return {"closed": True}
        if op == "cancel":
            self.pending.pop(request.get("ticket", ""), None)
            return {"cancelled": True}
        if op not in ("inspect", "preview", "apply"):
            raise ValueError("Commande inconnue.")
        if op == "apply":
            # Même si la sélection revient à son état initial, le premier
            # essai a consommé le ticket. Un nouvel aperçu est nécessaire.
            slot = self.pending.pop(request["ticket"], None)
            if not slot or slot[0] <= time.monotonic():
                raise PermissionError("Aperçu périmé ou déjà appliqué.")
        state = self.editor.snapshot()
        before = empreinte(state)
        if op == "inspect":
            return {"revision": before, "selection": state["selection"], "project": self.editor.project(), "count": state["count"]}
        if before != request["revision"]:
            raise ValueError("Le projet ou la sélection a changé. Un nouvel aperçu est nécessaire.")
        if op == "preview":
            actions = request["actions"]
            verifier(actions, state["selection"])
            if any(a["kind"] not in self.editor.capabilities for a in actions):
                raise ValueError("Capacité absente dans cette version.")
            self.editor.validate(actions)
            ticket = identifiant()
            self.pending.clear()
            file_sha = request.get("file_sha", "")
            if actions[0]["kind"] == "import_glb" and not re.fullmatch(r"[a-f0-9]{64}", file_sha):
                raise ValueError("Empreinte de l’import manquante.")
            self.pending[ticket] = (time.monotonic() + 300, before, actions, file_sha)
            return {"ticket": ticket, "revision": before, "selection": state["selection"]}
        if before != slot[1]:
            raise PermissionError("Aperçu périmé ou déjà appliqué.")
        actions = slot[2]
        self.editor.validate(actions)
        out = self.path / request["id"]
        if not out.is_dir() or out.is_symlink() or (hasattr(out, "is_junction") and out.is_junction()):
            raise ValueError("Dossier d’échange invalide.")
        if actions[0]["kind"] == "import_glb":
            src = out / "source.glb"
            if (src.is_symlink() or src.stat().st_size > 80_000_000 or request.get("file_sha") != slot[3]
                    or hashlib.sha256(src.read_bytes()).hexdigest() != slot[3]):
                raise ValueError("Le modèle 3D a changé.")
        if slot[0] <= time.monotonic():
            raise PermissionError("Aperçu périmé.")
        try:
            return self.editor.apply(actions, out)
        except Exception as exc:
            raise ErreurApplication(str(exc)) from exc

    def tick(self):
        if self.closed or time.monotonic() - self.created > 8 * 3600:
            self.close()
            return None
        try:
            self.refresh()
            for path in list(self.path.glob("*.ask"))[:4]:
                key = path.stem
                if not re.fullmatch("[a-f0-9]{24}", key):
                    continue
                try:
                    request = lire(path)
                    path.unlink()
                    if request["id"] != key:
                        raise ValueError("Mauvais identifiant.")
                    data = {"ok": True, "data": self.handle(request)}
                except Exception as exc:
                    phase = "apply" if isinstance(exc, ErreurApplication) else "before"
                    data = {"ok": False, "phase": phase, "error": str(exc)[:700]}
                ecrire(self.path / (key + ".reply"), dict(data, id=key, session=self.id))
        except OSError:
            self.close()
        return None if self.closed else 0.22
