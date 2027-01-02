"""Ensayos de publicar.py: repositorio Git inventado en una carpeta temporal y un GitHub de mentira."""

import contextlib
import io
import itertools
import json
import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import publicar as p

REPO = "ejemplo/maestro"
RAIZ = Path(__file__).resolve().parent.parent


class GitHubFalso:
    """Lo justo de `gh` para publicar.py. Apunta cada escritura en `cambios`."""

    def __init__(self):
        self.etiquetas, self.releases, self.cambios, self.objetos = {}, [], [], {}
        self.estado_main = "identical"
        self.estropear_subida = False
        self.subido = {}
        self.mover_al_bajar = None  # la etiqueta cambia mientras se comprueba la subida
        self.carrera = None  # commit al que otra ejecución pone la etiqueta justo antes

    def publicada(self, version, sha, borrador=False, assets=None):
        etiqueta = f"v{version}"
        self.etiquetas[etiqueta] = sha
        nombres = assets if assets is not None else [*p.instaladores(version), p.SUMAS]
        self.releases.append(
            {
                "tag_name": etiqueta,
                "draft": borrador,
                "prerelease": False,
                "assets": [{"name": n, "state": "uploaded", "size": 1} for n in nombres],
            }
        )

    def __call__(self, *args):
        if args[0] == "api":
            ruta, resto = args[1].removeprefix(f"repos/{REPO}/"), args[2:]
            campos = dict(v.split("=", 1) for k, v in zip(resto, resto[1:]) if k == "-f")
            if ruta == "tags":
                return json.dumps([[{"name": n, "commit": {"sha": s}} for n, s in self.etiquetas.items()]])
            if ruta == "releases":
                return json.dumps([self.releases])
            if ruta.startswith("compare/"):
                return json.dumps({"status": self.estado_main})
            if ruta.startswith("commits/refs/tags/"):
                return json.dumps({"sha": self.etiquetas[ruta.rsplit("/", 1)[1]]})
            if ruta == "git/tags":
                self.objetos["objeto"] = campos["object"]
                return json.dumps({"sha": "objeto"})
            if ruta == "git/refs":
                nombre = campos["ref"].removeprefix("refs/tags/")
                if self.carrera:
                    self.etiquetas[nombre] = self.carrera
                    raise subprocess.CalledProcessError(1, ["gh"], stderr="Reference already exists")
                self.etiquetas[nombre] = self.objetos[campos["sha"]]
                self.cambios.append(("etiqueta", nombre))
                return "{}"
        orden, etiqueta = args[1], args[2]
        self.cambios.append((orden, etiqueta))
        if orden == "create":
            assert "--draft" in args and "--verify-tag" in args
            rutas = [Path(a) for a in args[3 : args.index("--repo")]]
            self.publicada(etiqueta[1:], self.etiquetas[etiqueta], True, [r.name for r in rutas])
            self.subido = {r.name: r.read_bytes() for r in rutas}
        elif orden == "download":
            if self.mover_al_bajar:
                self.etiquetas[etiqueta] = self.mover_al_bajar
            for nombre, datos in self.subido.items():
                Path(args[-1], nombre).write_bytes(datos + (b"x" if self.estropear_subida else b""))
        else:
            self.releases[-1]["draft"] = False
        return ""


def git(*args):
    return subprocess.check_output(["git", *args], encoding="utf-8", stderr=subprocess.DEVNULL).strip()


class Ensayo(unittest.TestCase):
    cambios = itertools.count()

    def setUp(self):
        temporal = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        self.addCleanup(temporal.cleanup)
        self.raiz = Path(temporal.name)
        repo = self.raiz / "repo"
        repo.mkdir()
        self.addCleanup(os.chdir, os.getcwd())
        os.chdir(repo)
        git("init", "-q", "-b", "main")
        for clave, valor in (("user.name", "Prueba"), ("user.email", "prueba@example.test")):
            git("config", clave, valor)
        git("config", "commit.gpgsign", "false")
        self.github = GitHubFalso()
        parche = mock.patch.object(p, "gh", self.github)
        parche.start()
        self.addCleanup(parche.stop)
        self.sha = self.commit("1.5.0")

    def commit(self, version, lock=None, miembro="version.workspace = true", tauri="{}"):
        archivos = {
            "Cargo.toml": f'[workspace]\nmembers = ["app"]\n[workspace.package]\nversion = "{version}"\n',
            "Cargo.lock": f'[[package]]\nname = "maestro-app"\nversion = "{lock or version}"\n'
            '[[package]]\nname = "ajena"\nversion = "0.1.0"\nsource = "registry"\n',
            "app/Cargo.toml": f'[package]\nname = "maestro-app"\n{miembro}\n',
            "app/tauri.conf.json": tauri,
        }
        for ruta, texto in archivos.items():
            Path(ruta).parent.mkdir(exist_ok=True)
            Path(ruta).write_text(texto, encoding="utf-8")
        git("add", "-A")
        # Un mensaje distinto cada vez: dos commits iguales en el mismo segundo tendrían el mismo SHA.
        git("commit", "-q", "--allow-empty", "-m", f"cambio {next(self.cambios)}")
        sha = git("rev-parse", "HEAD")
        self.entorno(sha)
        return sha

    def entorno(self, sha, evento="push", ref="refs/heads/main"):
        salida = self.raiz / "salida"
        parche = mock.patch.dict(
            os.environ,
            GITHUB_EVENT_NAME=evento,
            GITHUB_REF=ref,
            GITHUB_SHA=sha,
            GITHUB_REPOSITORY=REPO,
            GITHUB_OUTPUT=str(salida),
        )
        parche.start()
        self.addCleanup(parche.stop)

    def main(self, *args):
        with contextlib.redirect_stdout(io.StringIO()):
            p.main(list(args))

    def validar(self):
        salida = self.raiz / "salida"
        salida.unlink(missing_ok=True)
        self.main("validar")
        return salida.read_text(encoding="utf-8") == "publicar=true\n"

    def descargados(self, version="1.5.0", faltan=0, vacio=False):
        """Como los deja download-artifact: cada sistema en sus carpetas."""
        origen = self.raiz / "descargados"
        shutil.rmtree(origen, ignore_errors=True)
        for i, nombre in enumerate(p.instaladores(version)[faltan:]):
            (origen / str(i)).mkdir(parents=True)
            (origen / str(i) / nombre).write_bytes(b"" if vacio else nombre.encode())
        return str(origen)

    def publicar(self):
        """La cadena del trabajo `publicar`: preparar y publicar."""
        listos = self.raiz / "listos"
        shutil.rmtree(listos, ignore_errors=True)
        self.main("preparar", self.descargados(), str(listos))
        self.main("publicar", str(listos))

    def rechaza(self, texto, accion=None):
        antes = list(self.github.cambios)
        with self.assertRaisesRegex(p.Rechazo, texto):
            (accion or self.validar)()
        self.assertEqual(self.github.cambios, antes, "un rechazo no debe escribir nada")

    # Lo que sí se publica, y lo que ya no hay que repetir.

    def test_version_nueva_etiqueta_borrador_y_publica(self):
        self.github.publicada("1.4.0", self.sha)
        self.assertTrue(self.validar())
        self.publicar()
        self.assertEqual([c for c, _ in self.github.cambios], ["etiqueta", "create", "download", "edit"])
        self.assertEqual(self.github.etiquetas["v1.5.0"], self.sha)
        self.assertFalse(self.github.releases[-1]["draft"])
        sumas = self.github.subido[p.SUMAS].decode()
        self.assertEqual(len(sumas.splitlines()), 4)

    def test_repetir_el_mismo_commit_o_seguir_sin_subir_version_no_publica(self):
        self.publicar()
        hechos = list(self.github.cambios)
        self.assertFalse(self.validar())
        self.publicar()
        self.commit("1.5.0")
        self.assertFalse(self.validar())
        self.publicar()
        self.assertEqual(self.github.cambios, hechos)

    def test_reintento_con_la_etiqueta_ya_en_este_commit(self):
        self.github.etiquetas["v1.5.0"] = self.sha
        self.assertTrue(self.validar())
        self.publicar()
        self.assertEqual([c for c, _ in self.github.cambios], ["create", "download", "edit"])

    def test_repetir_una_version_antigua_ya_publicada_no_hace_nada(self):
        self.github.publicada("1.5.0", self.sha)
        self.github.publicada("1.6.0", self.sha)
        self.assertFalse(self.validar())

    # Conflictos.

    def test_version_regresiva(self):
        self.github.publicada("1.10.0", self.sha)
        self.rechaza("anterior")

    def test_volver_a_una_version_publicada_tambien_es_regresion(self):
        self.github.publicada("1.5.0", self.sha)
        self.github.publicada("1.6.0", self.sha)
        self.commit("1.5.0")
        self.rechaza("anterior")

    def test_etiqueta_sin_release_en_otro_commit(self):
        self.github.etiquetas["v1.5.0"] = self.sha
        self.commit("1.5.0")
        self.rechaza("no tiene release")

    def test_publicada_desde_una_rama_ajena(self):
        git("switch", "-q", "-c", "otra")
        ajeno = self.commit("1.5.0")
        git("switch", "-q", "main")
        self.commit("1.5.0")
        self.github.publicada("1.5.0", ajeno)
        self.rechaza("no está antes")

    def test_borrador_pide_revision(self):
        self.github.publicada("1.5.0", self.sha, borrador=True)
        self.rechaza("borrador", self.publicar)

    def test_release_publicada_sin_un_instalador(self):
        self.github.publicada("1.5.0", self.sha, assets=p.instaladores("1.5.0"))
        self.rechaza("incompleta")

    # Carreras y subidas a medias.

    def test_otra_ejecucion_crea_la_etiqueta_antes(self):
        self.github.carrera = "0" * 40
        with self.assertRaises(subprocess.CalledProcessError):
            self.publicar()
        self.assertEqual(self.github.cambios, [])
        self.assertEqual(self.github.etiquetas["v1.5.0"], "0" * 40)

    def test_subida_estropeada_se_queda_en_borrador(self):
        self.github.estropear_subida = True
        with self.assertRaisesRegex(p.Rechazo, "borrador"):
            self.publicar()
        self.assertTrue(self.github.releases[-1]["draft"])
        self.assertNotIn(("edit", "v1.5.0"), self.github.cambios)

    def test_etiqueta_que_cambia_antes_de_publicar(self):
        self.github.mover_al_bajar = "0" * 40
        with self.assertRaisesRegex(p.Rechazo, "no apunta"):
            self.publicar()
        self.assertTrue(self.github.releases[-1]["draft"])

    def test_commit_que_ya_no_esta_en_main(self):
        self.github.estado_main = "diverged"
        self.rechaza("ya no está en main", self.publicar)

    # Lo que nunca debe publicar.

    def test_pr_develop_etiquetas_y_otro_commit(self):
        for evento, ref in (
            ("pull_request", "refs/pull/1/merge"),
            ("pull_request", "refs/heads/main"),
            ("push", "refs/heads/develop"),
            ("push", "refs/tags/v1.5.0"),
            ("workflow_dispatch", "refs/heads/main"),
        ):
            self.entorno(self.sha, evento, ref)
            self.rechaza("push a main")
        self.entorno("0" * 40)
        self.rechaza("no es el commit")

    def test_versiones_que_no_son_estables(self):
        for version in ("1.5.0-rc.1", "1.5.0+1", "01.5.0", "1.5", "v1.5.0"):
            self.commit(version)
            self.rechaza("estable")

    def test_manifiestos_que_no_coinciden(self):
        self.commit("1.5.0", lock="1.4.0")
        self.rechaza("Cargo.lock")
        self.commit("1.5.0", miembro='version = "1.5.0"')
        self.rechaza("version.workspace")
        self.commit("1.5.0", tauri='{"version": "1.4.0"}')
        self.rechaza("tauri.conf.json")

    def test_instaladores_ausentes_vacios_o_de_otra_version(self):
        for origen in (
            lambda: self.descargados(faltan=1),
            lambda: self.descargados(vacio=True),
            lambda: self.descargados("1.4.0"),
            lambda: str(self.raiz / "no-existe"),
        ):
            destino = str(self.raiz / "listos")
            self.rechaza("instalador", lambda: self.main("preparar", origen(), destino))


class Flujo(unittest.TestCase):
    """Lo que el YAML tiene que seguir cumpliendo."""

    def test_solo_main_en_serie_y_escribe_un_unico_trabajo(self):
        flujo = (RAIZ / ".github/workflows/release.yml").read_text(encoding="utf-8")
        self.assertIn("on:\n  push:\n    branches: [main]\npermissions:\n  contents: read\n", flujo)
        self.assertIn("  queue: max\n  cancel-in-progress: false\n", flujo)
        self.assertEqual(flujo.count("contents: write"), 1)
        antes, publicar = flujo.split("\n  publicar:\n")
        self.assertNotIn(": write", antes)
        self.assertIn("needs: [validar, instaladores]", publicar)
        self.assertIn("needs: [validar, comprobar]", antes)
        for prohibido in ("always()", "!cancelled()", "continue-on-error"):
            self.assertNotIn(prohibido, flujo)
        ci = (RAIZ / ".github/workflows/ci.yml").read_text(encoding="utf-8")
        self.assertIn("on:\n  pull_request:\n  workflow_call:\npermissions:\n", ci)


if __name__ == "__main__":
    unittest.main()
