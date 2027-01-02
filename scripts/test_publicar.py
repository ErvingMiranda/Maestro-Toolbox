"""Ensayos de publicar.py: repositorio Git inventado en una carpeta temporal y un GitHub de mentira."""

import contextlib
import copy
import hashlib
import io
import itertools
import json
import os
import re
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import publicar as p

REPO = "ejemplo/maestro"
SUBIDAS = f"https://uploads.github.com/repos/{REPO}/releases/"
RAIZ = Path(__file__).resolve().parent.parent


def con(**campos):
    return lambda release: json.dumps({**release, **campos})


def sin(campo):
    return lambda release: json.dumps({k: v for k, v in release.items() if k != campo})


def huella(valor):
    return lambda release: release["assets"][0].update(digest=valor) or json.dumps(release)


def sin_huella(release):
    del release["assets"][0]["digest"]
    return json.dumps(release)


def cortada(release):
    raise subprocess.CalledProcessError(1, ["gh"], stderr="conexión perdida")


# Respuestas de las que no se puede dar nada por hecho, y lo que el aviso tiene que decir.
DUDOSAS = {
    "sin id": (sin("id"), "no identifica"),
    "id nulo": (con(id=None), "no identifica"),
    "id de texto": (lambda r: json.dumps({**r, "id": str(r["id"])}), "no identifica"),
    "id decimal": (lambda r: json.dumps({**r, "id": float(r["id"])}), "no identifica"),
    "id de otra": (lambda r: json.dumps({**r, "id": r["id"] + 1}), "no identifica"),
    "no es un objeto": (lambda r: "[]", "no identifica"),
    "no es JSON": (lambda r: "<html>", "no es JSON"),
    "petición cortada": (cortada, "conexión perdida"),
    "sin lista de archivos": (sin("assets"), "lista de archivos"),
    "archivo sin forma": (con(assets=[None]), "lista de archivos"),
    "sin digest": (sin_huella, "digest"),
    "digest nulo": (huella(None), "digest"),
    "digest numérico": (huella(7), "digest"),
    "digest vacío": (huella(""), "digest"),
    "digest corto": (huella("sha256:abc"), "digest"),
    "otro algoritmo": (huella("md5:" + "0" * 32), "digest"),
}


class GitHubFalso:
    """Lo justo de `gh` para publicar.py. Apunta cada escritura en `cambios`.

    Releases y archivos tienen ID, y `gh release … ETIQUETA` los resuelve como la herramienta real:
    primero la publicada y, si no, un borrador. Así se ve cuándo por etiqueta se llega a otro objeto.
    """

    def __init__(self):
        self.etiquetas, self.releases, self.cambios, self.objetos, self.contenido = {}, [], [], {}, {}
        self.ids = itertools.count(100)
        self.estado_main = "identical"
        self.servir_otra_cosa = False
        self.fallar_al_subir = None
        self.al_bajar = None  # lo que otro escritor hace mientras se comprueba lo subido
        self.al_publicar = None  # ...y entre la última lectura y la publicación
        self.tras_el_cambio = None
        self.mover_al_crear = None  # commit al que acaba apuntando la etiqueta recién creada
        self.carrera = None  # commit al que otra ejecución pone la etiqueta justo antes
        self.deforma = {}  # método → cómo llega estropeada la respuesta por ID

    def asset(self, nombre, datos):
        identificador = next(self.ids)
        self.contenido[identificador] = datos
        huella = f"sha256:{hashlib.sha256(datos).hexdigest()}"
        return {"id": identificador, "name": nombre, "state": "uploaded", "size": len(datos), "digest": huella}

    def release(self, version, borrador, nombres=()):
        identificador = next(self.ids)
        nueva = {
            "id": identificador,
            "tag_name": f"v{version}",
            "draft": borrador,
            "prerelease": False,
            "upload_url": f"{SUBIDAS}{identificador}/assets{{?name,label}}",
            "assets": [self.asset(n, n.encode()) for n in nombres],
        }
        self.releases.append(nueva)
        return nueva

    def publicada(self, version, sha, borrador=False, assets=None):
        self.etiquetas[f"v{version}"] = sha
        return self.release(version, borrador, [*p.instaladores(version), p.SUMAS] if assets is None else assets)

    def por_id(self, identificador):
        for release in self.releases:
            if release["id"] == int(identificador):
                return release
        raise subprocess.CalledProcessError(1, ["gh"], stderr="Not Found (HTTP 404)")

    def por_etiqueta(self, etiqueta):
        mismas = [r for r in self.releases if r["tag_name"] == etiqueta]
        return next((r for r in mismas if not r["draft"]), mismas[-1])

    def otro_escritor(self, cuando):
        accion = getattr(self, cuando)
        if accion:
            setattr(self, cuando, None)
            accion()
            self.tras_el_cambio = copy.deepcopy((self.etiquetas, self.releases))

    def publicar_release(self, release):
        release["draft"] = False
        self.cambios.append(("publicar", release["id"]))

    def __call__(self, *args, salida=None):
        if args[0] == "release":
            return self.orden_release(*args[1:])
        ruta, resto = args[1], args[2:]
        campos = dict(v.split("=", 1) for k, v in zip(resto, resto[1:]) if k in ("-f", "-F"))
        metodo = resto[resto.index("--method") + 1] if "--method" in resto else "GET"
        if ruta.startswith(SUBIDAS):
            identificador, nombre = ruta.removeprefix(SUBIDAS).split("/assets?name=")
            assert metodo == "POST" and "Content-Type: application/octet-stream" in resto
            if nombre == self.fallar_al_subir:
                raise subprocess.CalledProcessError(1, ["gh"], stderr="502")
            asset = self.asset(nombre, Path(resto[resto.index("--input") + 1]).read_bytes())
            self.por_id(identificador)["assets"].append(asset)
            self.cambios.append(("subir", nombre))
            return json.dumps(asset)
        ruta = ruta.removeprefix(f"repos/{REPO}/")
        if ruta.startswith("releases/assets/"):
            identificador = int(ruta.rsplit("/", 1)[1])
            assert "Accept: application/octet-stream" in resto
            salida.write(self.contenido[identificador] + (b"x" if self.servir_otra_cosa else b""))
            if any(a["id"] == identificador and a["name"] == p.SUMAS for r in self.releases for a in r["assets"]):
                self.otro_escritor("al_bajar")
            return None
        if ruta == "tags":
            return json.dumps([[{"name": n, "commit": {"sha": s}} for n, s in self.etiquetas.items()]])
        if ruta == "releases" and metodo == "GET":
            return json.dumps([self.releases])
        if ruta == "releases":
            assert campos["draft"] == "true" and campos["tag_name"] in self.etiquetas
            nueva = self.release(campos["tag_name"][1:], True)
            self.cambios.append(("borrador", campos["tag_name"]))
            return self.deforma.get("POST", json.dumps)(copy.deepcopy(nueva))
        if ruta.startswith("releases/"):
            if metodo == "PATCH":
                self.otro_escritor("al_publicar")
                assert campos == {"draft": "false", "make_latest": "true"}
                self.publicar_release(self.por_id(ruta.rsplit("/", 1)[1]))
            release = copy.deepcopy(self.por_id(ruta.rsplit("/", 1)[1]))
            return self.deforma.get(metodo, json.dumps)(release)
        if ruta.startswith("compare/"):
            return json.dumps({"status": self.estado_main})
        if ruta.startswith("commits/refs/tags/"):
            return json.dumps({"sha": self.etiquetas[ruta.rsplit("/", 1)[1]]})
        if ruta == "git/tags":
            self.objetos["objeto"] = campos["object"]
            return json.dumps({"sha": "objeto"})
        assert ruta == "git/refs", ruta
        nombre = campos["ref"].removeprefix("refs/tags/")
        if self.carrera:
            self.etiquetas[nombre] = self.carrera
            raise subprocess.CalledProcessError(1, ["gh"], stderr="Reference already exists")
        self.etiquetas[nombre] = self.mover_al_crear or self.objetos[campos["sha"]]
        self.cambios.append(("etiqueta", nombre))
        return "{}"

    def orden_release(self, orden, etiqueta, *resto):
        if orden == "create":
            nueva = self.release(etiqueta[1:], True)
            nueva["assets"] = [self.asset(Path(a).name, Path(a).read_bytes()) for a in resto[: resto.index("--repo")]]
            self.cambios.append(("borrador", etiqueta))
        elif orden == "download":
            for asset in self.por_etiqueta(etiqueta)["assets"]:
                datos = self.contenido[asset["id"]] + (b"x" if self.servir_otra_cosa else b"")
                Path(resto[-1], asset["name"]).write_bytes(datos)
            self.otro_escritor("al_bajar")
        else:
            self.publicar_release(self.por_etiqueta(etiqueta))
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

    def detiene(self, texto, cambio):
        """Otro escritor actúa tras la descarga: no se publica, ni se toca o limpia nada después."""
        self.github.al_bajar = cambio
        with self.assertRaisesRegex(p.Rechazo, texto):
            self.publicar()
        self.assertNotIn("publicar", [c for c, _ in self.github.cambios])
        self.assertEqual((self.github.etiquetas, self.github.releases), self.github.tras_el_cambio)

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
        ordenes = [c for c, _ in self.github.cambios]
        self.assertEqual(ordenes, ["etiqueta", "borrador", *["subir"] * 5, "publicar"])
        self.assertEqual(self.github.etiquetas["v1.5.0"], self.sha)
        nueva = self.github.releases[-1]
        self.assertFalse(nueva["draft"])
        # Los instaladores de prueba contienen su propio nombre: las sumas se calculan aquí aparte.
        sumas = "".join(
            f"{hashlib.sha256(n.encode()).hexdigest()}  {n}\n" for n in sorted(p.instaladores("1.5.0"))
        )
        subidas = {a["name"]: self.github.contenido[a["id"]] for a in nueva["assets"]}
        self.assertEqual(subidas[p.SUMAS], sumas.encode())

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
        self.assertEqual([c for c, _ in self.github.cambios], ["borrador", *["subir"] * 5, "publicar"])

    def test_repetir_una_version_antigua_ya_publicada_no_hace_nada(self):
        self.github.publicada("1.5.0", self.sha)
        self.github.publicada("1.6.0", self.sha)
        try:
            self.assertFalse(self.validar())
        except p.Rechazo as error:
            self.fail(f"el commit ya publicado no debe rechazarse: {error}")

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

    def test_etiqueta_en_otro_commit_no_llega_a_crear_borrador(self):
        self.github.mover_al_crear = "0" * 40
        with self.assertRaisesRegex(p.Rechazo, "no apunta"):
            self.publicar()
        self.assertEqual([c for c, _ in self.github.cambios], ["etiqueta"])

    def test_subida_cortada_deja_borrador_para_revisar(self):
        self.github.fallar_al_subir = p.instaladores("1.5.0")[2]
        with self.assertRaises(subprocess.CalledProcessError):
            self.publicar()
        self.assertTrue(self.github.releases[-1]["draft"])
        self.github.fallar_al_subir = None
        self.rechaza("borrador", self.publicar)

    def test_lo_descargado_no_es_lo_compilado(self):
        self.github.servir_otra_cosa = True
        with self.assertRaisesRegex(p.Rechazo, "no coincide"):
            self.publicar()
        self.assertTrue(self.github.releases[-1]["draft"])
        self.assertNotIn("publicar", [c for c, _ in self.github.cambios])

    def test_otro_borrador_sustituye_al_nuestro(self):
        def sustituir():
            self.github.releases.clear()
            self.github.release("1.5.0", True)

        self.detiene("otra release", sustituir)

    def test_aparece_un_segundo_borrador(self):
        self.detiene("otra release", lambda: self.github.release("1.5.0", True))

    def test_borran_nuestro_borrador(self):
        self.detiene("No se publica.*Not Found", self.github.releases.clear)

    def test_nuestro_borrador_cambia(self):
        def asset():
            return self.github.releases[-1]["assets"]

        cambios = {
            "falta un archivo": lambda: asset().pop(0),
            "sobra un archivo": lambda: asset().append(self.github.asset("extra.exe", b"x")),
            "mismo nombre, otro archivo": lambda: asset().__setitem__(
                0, self.github.asset(asset()[0]["name"], self.github.contenido[asset()[0]["id"]])
            ),
            "otra huella": lambda: asset()[0].update(digest="sha256:" + "0" * 64),
            "un nombre repetido": lambda: asset().insert(0, self.github.asset(asset()[0]["name"], b"x")),
            "a medio subir": lambda: asset()[0].update(state="starter"),
            "publicado desde fuera": lambda: self.github.releases[-1].update(draft=False),
            "marcado prerelease": lambda: self.github.releases[-1].update(prerelease=True),
            "otra etiqueta": lambda: self.github.releases[-1].update(tag_name="v1.5.1"),
        }
        for nombre, cambio in cambios.items():
            with self.subTest(nombre):
                self.github.__init__()
                self.detiene("cambió", cambio)

    def test_aparece_una_version_superior_durante_la_subida(self):
        self.detiene("anterior", lambda: self.github.publicada("1.6.0", self.sha))
        self.rechaza("anterior", self.publicar)

    def test_aparece_solo_la_etiqueta_superior(self):
        self.detiene("anterior", lambda: self.github.etiquetas.update({"v1.10.0": self.sha}))

    def test_etiqueta_que_cambia_antes_de_publicar(self):
        self.detiene("no apunta", lambda: self.github.etiquetas.update({"v1.5.0": "0" * 40}))

    def test_cambio_en_la_ventana_final_no_pasa_en_silencio(self):
        """Entre la última lectura y el PATCH no hay candado: solo queda avisar, sin limpiar nada."""
        self.github.al_publicar = lambda: self.github.releases[-1]["assets"].pop(0)
        with self.assertRaisesRegex(p.Rechazo, "se publicó"):
            self.publicar()
        self.assertEqual([c for c, _ in self.github.cambios].count("publicar"), 1)
        self.assertEqual(len(self.github.releases[-1]["assets"]), 4)

    def intenta(self, metodo, deforme):
        """Publica con la respuesta por ID estropeada. Devuelve el aviso y cuántas veces se publicó."""
        self.github.__init__()
        self.github.deforma[metodo] = deforme
        try:
            self.publicar()
        except p.Rechazo as error:
            return str(error), [c for c, _ in self.github.cambios].count("publicar")
        except Exception as error:
            self.fail(f"sin diagnóstico: {type(error).__name__} {error}")
        self.fail("se anunció la publicación")

    def test_borrador_que_no_se_puede_certificar_no_se_publica(self):
        for nombre, (deforme, detalle) in DUDOSAS.items():
            with self.subTest(nombre):
                aviso, publicadas = self.intenta("GET", deforme)
                self.assertRegex(aviso, f"No se publica.*{detalle}")
                self.assertEqual(publicadas, 0)
                self.assertTrue(self.github.releases[-1]["draft"])

    def test_publicacion_que_no_se_puede_certificar_queda_sin_confirmar(self):
        casos = {
            **DUDOSAS,
            "sigue en borrador": (con(draft=True), "draft=True"),
            "sin draft": (sin("draft"), "draft=None"),
            "draft de texto": (con(draft="false"), "draft='false'"),
            "otra etiqueta": (con(tag_name="v1.5.1"), r"release \d+\..*etiqueta v1.5.0.*'v1.5.1'"),
            "sin etiqueta": (sin("tag_name"), r"release \d+\..*etiqueta v1.5.0.*None"),
        }
        for nombre, (deforme, detalle) in casos.items():
            with self.subTest(nombre):
                aviso, publicadas = self.intenta("PATCH", deforme)
                self.assertRegex(aviso, f"(?s)estado sin confirmar.*{detalle}")
                self.assertNotIn("se publicó", aviso)
                self.assertEqual(publicadas, 1, "una sola orden, sin reintentos ni limpieza")
                self.assertEqual(self.github.cambios[-1][0], "publicar", "nada se escribe después")

    def test_release_creada_sin_un_id_valido(self):
        for nombre, deforme in (("sin id", sin("id")), ("de texto", con(id="7")), ("sin forma", lambda r: "[]")):
            with self.subTest(nombre):
                aviso, publicadas = self.intenta("POST", deforme)
                self.assertRegex(aviso, "no devolvió el ID")
                self.assertEqual(publicadas, 0)
                self.assertEqual([c for c, _ in self.github.cambios], ["etiqueta", "borrador"])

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
        anterior = self.sha
        self.commit("1.5.0")
        self.entorno(anterior)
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
    """Lo que el YAML tiene que seguir cumpliendo. Sin PyYAML: se lee por bloques."""

    def setUp(self):
        self.flujo = (RAIZ / ".github/workflows/release.yml").read_text(encoding="utf-8")
        self.ci = (RAIZ / ".github/workflows/ci.yml").read_text(encoding="utf-8")

    @staticmethod
    def trabajos(texto):
        cuerpo = texto.split("\njobs:\n", 1)[1]
        return dict(re.findall(r"^  (\w+):\n((?:    .*\n|\n)+)", cuerpo, re.MULTILINE))

    def test_solo_main_en_serie_y_escribe_un_unico_trabajo(self):
        self.assertIn("on:\n  push:\n    branches: [main]\npermissions:\n  contents: read\n", self.flujo)
        self.assertIn("  queue: max\n  cancel-in-progress: false\n", self.flujo)
        self.assertEqual(self.flujo.count("contents: write"), 1)
        for nombre, bloque in self.trabajos(self.flujo).items():
            self.assertEqual(": write" in bloque, nombre == "publicar", nombre)
        for prohibido in ("always()", "!cancelled()", "failure()", "continue-on-error"):
            self.assertNotIn(prohibido, self.flujo + self.ci)
        self.assertIn("on:\n  pull_request:\n  workflow_call:\npermissions:\n", self.ci)

    def test_la_ci_completa_es_la_puerta(self):
        trabajos = self.trabajos(self.flujo)
        self.assertEqual(trabajos["comprobar"].strip(), "uses: ./.github/workflows/ci.yml")
        self.assertIn("    needs: [validar, comprobar]\n", trabajos["instaladores"])
        self.assertIn("    needs: [validar, instaladores]\n", trabajos["publicar"])
        condicion = ["needs.validar.outputs.publicar == 'true'"]
        for nombre in ("instaladores", "publicar"):
            self.assertEqual(re.findall(r"^    if: (.*)$", trabajos[nombre], re.MULTILINE), condicion, nombre)
        for nombre in ("comprobar", "interfaz"):
            self.assertNotRegex(self.trabajos(self.ci)[nombre], r"(?m)^    if:")

    def test_publicar_prepara_atestigua_y_publica_sin_condiciones(self):
        bloque = self.trabajos(self.flujo)["publicar"]
        self.assertNotRegex(bloque, r"(?m)^      (- |  )if:")
        pasos = re.findall(r"^      (?:- |  )(?:uses|run): ([^@\n]+)", bloque, re.MULTILINE)
        guion = "python3 scripts/publicar.py "
        self.assertEqual(
            pasos,
            [
                "actions/checkout",
                "actions/download-artifact",
                guion + 'preparar "$RUNNER_TEMP/descargados" "$RUNNER_TEMP/archivos"',
                "actions/attest-build-provenance",
                guion + 'publicar "$RUNNER_TEMP/archivos"',
            ],
        )
        self.assertIn("          subject-path: ${{ runner.temp }}/archivos/*\n", bloque)


if __name__ == "__main__":
    unittest.main()
