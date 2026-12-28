"""Ce lanceur est chargé depuis Issou.AI avant d'importer les sources du projet."""
import ast
import hashlib
import inspect
import json
import math
import os
import sys
import textwrap
import traceback
import unittest

RACINE = os.getcwd() + os.sep


def comparaison_decimale(test, bilan):
    """Je n'autorise qu'une modification précise du test en cas de bruit d'arrondi."""
    try:
        message = bilan["error"].removeprefix("AssertionError: ")
        a, b = map(float, message.split(" != "))
        if not (math.isfinite(a) and math.isfinite(b)
                and 0 < abs(a - b) <= min(4 * max(math.ulp(a), math.ulp(b)), 4e-13)):
            return
        lignes, debut = inspect.getsourcelines(getattr(test, test._testMethodName))
        code = ast.parse(textwrap.dedent("".join(lignes)))
        for node in ast.walk(code):
            if (isinstance(node, ast.Call) and node.lineno == node.end_lineno
                    and node.lineno + debut - 1 == bilan["line"]
                    and isinstance(node.func, ast.Attribute) and node.func.attr == "assertEqual"
                    and len(node.args) == 2 and not node.keywords
                    and isinstance(node.args[1], ast.Constant)
                    and isinstance(node.args[1].value, float) and node.args[1].value == b):
                node.func.attr = "assertAlmostEqual"
                node.keywords.append(ast.keyword(arg="places", value=ast.Constant(value=12)))
                bilan["float_digest"] = hashlib.sha256(ast.dump(code).encode()).hexdigest()
                return
    except (AttributeError, OSError, TypeError, SyntaxError, ValueError, OverflowError):
        return


def controles(code, debut):
    """Je relie chaque assertion aux appels dont elle consomme le résultat."""
    variables = {}
    valeurs_connues = {}
    assertions = {}

    def origines(expression):
        appels = set()
        for n in ast.walk(expression):
            if isinstance(n, ast.Call):
                appels.add(debut + n.lineno - 1)
            elif isinstance(n, ast.Name) and isinstance(n.ctx, ast.Load):
                appels.update(variables.get(n.id, ()))
        return appels

    def valeur(expression):
        if isinstance(expression, ast.Name) and expression.id in valeurs_connues:
            return valeurs_connues[expression.id]
        return ast.dump(expression)

    def affecter(cible, expression):
        if (isinstance(cible, (ast.List, ast.Tuple)) and isinstance(expression, (ast.List, ast.Tuple))
                and len(cible.elts) == len(expression.elts)):
            for cle, contenu in zip(cible.elts, expression.elts):
                affecter(cle, contenu)
        elif isinstance(cible, ast.Name):
            variables[cible.id] = origines(expression)
            valeurs_connues[cible.id] = valeur(expression)
        else:
            for nom in ast.walk(cible):
                if isinstance(nom, ast.Name) and isinstance(nom.ctx, ast.Store):
                    variables[nom.id] = origines(expression)
                    valeurs_connues.pop(nom.id, None)

    def noter(noeud, valeurs):
        if len(valeurs) == 2 and valeur(valeurs[0]) == valeur(valeurs[1]):
            return
        lignes = set()
        for expression in valeurs:
            if (isinstance(expression, ast.Compare) and len(expression.comparators) == 1
                    and valeur(expression.left) == valeur(expression.comparators[0])):
                return
            lignes.update(origines(expression))
        if lignes:
            assertions.setdefault(debut + noeud.lineno - 1, set()).update(lignes)

    # Dans les tests générés les affectations sont souvent des alias courts.
    # Une réaffectation à une constante coupe cette chaîne de provenance.
    instructions = (n for n in ast.walk(code) if isinstance(n, ast.stmt))
    for n in sorted(instructions, key=lambda x: (x.lineno, x.col_offset)):
        if isinstance(n, (ast.Assign, ast.AnnAssign)) and n.value is not None:
            for cible in n.targets if isinstance(n, ast.Assign) else [n.target]:
                affecter(cible, n.value)
        elif isinstance(n, ast.Assert):
            noter(n, [n.test])
        elif isinstance(n, ast.With):
            for item in n.items:
                garde = item.context_expr
                if (isinstance(garde, ast.Call) and isinstance(garde.func, ast.Attribute)
                        and garde.func.attr in ("assertRaises", "assertRaisesRegex")):
                    noter(n, [ast.Module(body=n.body, type_ignores=[])])
        elif isinstance(n, ast.Expr) and isinstance(n.value, ast.Call):
            appel = n.value
            if not isinstance(appel.func, ast.Attribute) or not appel.func.attr.startswith("assert"):
                continue
            nom = appel.func.attr
            # Un appel placé dans le message d'erreur n'est pas une valeur contrôlée.
            if nom in ("assertRaises", "assertRaisesRegex"):
                noter(n, [appel])
            elif nom in ("assertTrue", "assertFalse", "assertIsNone", "assertIsNotNone"):
                noter(n, appel.args[:1])
            else:
                noter(n, appel.args[:2])
    return assertions


def inspecter(test):
    """Je compare la structure du cas entre deux essais, en ignorant les commentaires."""
    nom = getattr(test, "_testMethodName", "")
    bilan = dict(id=test.id()[:250], state="inconnu", digest="", checked=False, called=False,
                 error="", file="", line=0)
    try:
        fonction = getattr(test, nom)
        lignes, debut = inspect.getsourcelines(fonction)
        code = ast.parse(textwrap.dedent("".join(lignes)))
        bilan["digest"] = hashlib.sha256(ast.dump(code).encode()).hexdigest()
        return bilan, fonction.__code__, controles(code, debut)
    except (AttributeError, OSError, TypeError, SyntaxError):
        return bilan, None, {}


class Resultat(unittest.TextTestResult):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, **kwargs)
        self.cas = []

    def startTest(self, test):
        super().startTest(test)
        bilan, methode, assertions = inspecter(test)
        self.cas.append(bilan)
        appels = set()
        origines = set()

        def ligne(frame, event, arg):
            if event == "line" and frame.f_lineno in assertions and not bilan["checked"]:
                origines.update(assertions[frame.f_lineno])
                bilan["checked"] = not appels.isdisjoint(origines)
            return ligne

        def appel(frame, event, arg):
            if frame.f_code is methode:
                return ligne
            if not bilan["checked"] and event == "call":
                nom = frame.f_code.co_filename
                if (nom.startswith(RACINE) and not nom.startswith(RACINE + "packages" + os.sep)
                        and not os.path.basename(nom).startswith("test")
                        and frame.f_code.co_name != "<module>"):
                    bilan["called"] = True
                    parent = frame.f_back
                    while parent is not None and parent.f_code is not methode:
                        parent = parent.f_back
                    if parent is not None:
                        appels.add(parent.f_lineno)
                        bilan["checked"] = parent.f_lineno in origines
            return None

        sys.settrace(appel)

    def stopTest(self, test):
        sys.settrace(None)
        super().stopTest(test)

    def addSuccess(self, test):
        self.cas[-1]["state"] = "réussi"
        super().addSuccess(test)

    def detail(self, etat, exc):
        if not self.cas:
            return
        bilan = self.cas[-1]
        bilan["state"] = etat
        cause = "".join(traceback.format_exception_only(exc[0], exc[1])).strip()
        if exc[0] is ImportError and "\n" in cause:
            cause = cause.splitlines()[-1]
        bilan["error"] = cause[:410] + "…" if len(cause) > 420 else cause
        for ligne in traceback.extract_tb(exc[2]):
            if ligne.filename.startswith(RACINE):
                bilan["file"] = ligne.filename[len(RACINE):][:110]
                bilan["line"] = ligne.lineno

    def addFailure(self, test, err):
        self.detail("échec", err)
        if self.cas and err[0] is AssertionError:
            comparaison_decimale(test, self.cas[-1])
        super().addFailure(test, err)

    def addError(self, test, err):
        self.detail("erreur", err)
        super().addError(test, err)

    def addSubTest(self, test, subtest, err):
        if err is not None:
            self.detail("échec", err)
        super().addSubTest(test, subtest, err)


def lancer(sink):
    # La console reste libre pour le programme. Seul le bilan a son propre canal.
    suite = unittest.defaultTestLoader.discover(".", pattern="test*.py")
    nombre = suite.countTestCases()
    if nombre > 128:
        raise ValueError("Limite de 128 tests dépassée")
    resultat = unittest.TextTestRunner(verbosity=2, resultclass=Resultat).run(suite)
    bilan = dict(discovered=nombre, run=resultat.testsRun, skipped=len(resultat.skipped),
                 errors=len(resultat.errors), failed=len(resultat.failures),
                 unexpected=len(resultat.unexpectedSuccesses), expected=len(resultat.expectedFailures),
                 cases=resultat.cas)
    sink.write(json.dumps(bilan, ensure_ascii=False).encode("utf-8"))
    sink.close()
    return 0 if nombre and resultat.wasSuccessful() else 1
