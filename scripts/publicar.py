"""Publica la versión que Cargo declara en main. Lo usa .github/workflows/release.yml.

validar                   decide si hay que publicar (solo lee)
preparar ORIGEN DESTINO   reúne los instaladores y escribe SHA256SUMS.txt
publicar DESTINO          crea la etiqueta y la release; vuelve a mirar GitHub antes

GitHub no deja comprobar y publicar en una sola operación. Mientras corre el flujo, solo él
escribe etiquetas v* y releases; lo que otro cambie se detecta hasta la última lectura.
"""

import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

ESTABLE = re.compile(r"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)")
SUMAS = "SHA256SUMS.txt"
HUELLA = re.compile(r"sha256:[0-9a-f]{64}")


class Rechazo(Exception):
    pass


def instaladores(version):
    finales = ("aarch64.dmg", "amd64.AppImage", "amd64.deb", "x64-setup.exe")
    return [f"Maestro_{version}_{final}" for final in finales]


def numeros(version):
    return tuple(map(int, version.split(".")))


def git(*args):
    return subprocess.check_output(["git", *args], encoding="utf-8").strip()


def gh(*args, salida=None):
    """Con `salida`, la respuesta va tal cual a ese archivo."""
    return subprocess.run(
        ["gh", *args], check=True, stdout=salida or subprocess.PIPE, stderr=subprocess.PIPE, encoding="utf-8"
    ).stdout


def api(ruta, *args):
    return json.loads(gh("api", ruta, *args))


def listado(ruta):
    return [cosa for pagina in api(ruta, "--paginate", "--slurp") for cosa in pagina]


def candidato():
    """El commit del push a main que se está ejecutando, o nada."""
    evento, ref, sha = (os.environ.get(f"GITHUB_{n}", "") for n in ("EVENT_NAME", "REF", "SHA"))
    if evento != "push" or ref != "refs/heads/main":
        raise Rechazo(f"Solo se publica con un push a main, no con «{evento}» en «{ref}».")
    if not re.fullmatch(r"[0-9a-f]{40}", sha) or git("rev-parse", "HEAD") != sha:
        raise Rechazo("La copia de trabajo no es el commit del push. Vuelve a ejecutar desde main.")
    return sha


def version_de(sha):
    """La versión de Cargo, comprobando que todos los manifiestos dicen lo mismo."""

    def leer(ruta):
        return git("show", f"{sha}:{ruta}")

    espacio = tomllib.loads(leer("Cargo.toml"))["workspace"]
    version = espacio["package"]["version"]
    if not ESTABLE.fullmatch(version):
        raise Rechazo(f"«{version}» no es una versión estable X.Y.Z. Corrígela en Cargo.toml.")
    nombres = set()
    for miembro in espacio["members"]:
        paquete = tomllib.loads(leer(f"{miembro}/Cargo.toml"))["package"]
        if paquete.get("version") != {"workspace": True}:
            raise Rechazo(f"{miembro}/Cargo.toml debe llevar «version.workspace = true».")
        nombres.add(paquete["name"])
    propios = {p["name"]: p["version"] for p in tomllib.loads(leer("Cargo.lock"))["package"] if "source" not in p}
    if propios != dict.fromkeys(nombres, version):
        raise Rechazo(f"Cargo.lock no dice {version} en los paquetes propios. Ejecuta `cargo check` y confírmalo.")
    for ruta in git("ls-tree", "--name-only", sha, "app/").splitlines():
        if re.fullmatch(r"app/tauri[^/]*\.json", ruta) and json.loads(leer(ruta)).get("version", version) != version:
            raise Rechazo(f"{ruta} declara otra versión. Quítala: Tauri toma la de Cargo.")
    return version


def etiquetas_de(repo):
    return {t["name"]: t["commit"]["sha"] for t in listado(f"repos/{repo}/tags")}


def exigir_la_mayor(version, etiquetas):
    otras = [numeros(n[1:]) for n in etiquetas if n.startswith("v") and ESTABLE.fullmatch(n[1:])]
    if otras and max(otras) > numeros(version):
        mayor = ".".join(map(str, max(otras)))
        raise Rechazo(f"{version} es anterior a la {mayor}, que ya tiene etiqueta. Sube la versión.")


def es_anterior(commit, sha):
    return subprocess.run(["git", "merge-base", "--is-ancestor", commit, sha], capture_output=True).returncode == 0


def decidir(repo, version, sha):
    """True: hay que publicar. False: ya está publicada. Rechazo: que lo mire una persona.

    Los borradores solo se ven con permiso de escritura, así que `publicar` vuelve a preguntar.
    """
    etiqueta = f"v{version}"
    etiquetas = etiquetas_de(repo)
    releases = [r for r in listado(f"repos/{repo}/releases") if r["tag_name"] == etiqueta]
    donde = etiquetas.get(etiqueta)
    publicada = next((r for r in releases if not r["draft"]), None)

    if publicada:
        completos = {a["name"] for a in publicada["assets"] if a["state"] == "uploaded" and a["size"]}
        faltan = sorted({*instaladores(version), SUMAS} - completos)
        if donde is None or faltan or publicada["prerelease"]:
            raise Rechazo(f"La release {etiqueta} está incompleta (faltan: {faltan}). Revísala a mano.")
        if donde == sha:
            return False

    exigir_la_mayor(version, etiquetas)

    if publicada:
        if es_anterior(donde, sha):
            return False
        raise Rechazo(f"{etiqueta} se publicó desde {donde}, que no está antes de este commit.")
    if releases:
        raise Rechazo(
            f"Hay un borrador de {etiqueta}. Revísalo, bórralo (no la etiqueta) y repite los trabajos fallidos."
        )
    if donde not in (None, sha):
        raise Rechazo(
            f"{etiqueta} apunta a {donde} y no tiene release. Repite la ejecución de ese commit o sube la versión."
        )
    return True


def sumar(ruta):
    with open(ruta, "rb") as archivo:
        return hashlib.file_digest(archivo, "sha256").hexdigest()


def preparar(version, origen, destino):
    """Aplana lo descargado: tienen que ser exactamente los cuatro instaladores, y no vacíos."""
    hallados = [r for r in Path(origen).rglob("*") if not r.is_dir()]
    nombres = sorted(r.name for r in hallados)
    if nombres != sorted(instaladores(version)):
        raise Rechazo(f"Los instaladores no son los esperados: {nombres}.")
    if any(r.is_symlink() or not r.stat().st_size for r in hallados):
        raise Rechazo("Hay un instalador vacío o que es un enlace.")
    destino = Path(destino)
    destino.mkdir()
    for ruta in hallados:
        shutil.copyfile(ruta, destino / ruta.name)
    sumas = "".join(f"{sumar(destino / n)}  {n}\n" for n in nombres)
    (destino / SUMAS).write_text(sumas, encoding="utf-8", newline="\n")


def publicar(repo, version, sha, carpeta):
    etiqueta = f"v{version}"
    archivos = {n: Path(carpeta) / n for n in (*instaladores(version), SUMAS)}
    compilado = {n: (ruta.stat().st_size, f"sha256:{sumar(ruta)}") for n, ruta in archivos.items()}
    if api(f"repos/{repo}/compare/{sha}...main")["status"] not in ("identical", "ahead"):
        raise Rechazo(f"{sha} ya no está en main.")
    if not decidir(repo, version, sha):
        print(f"{etiqueta} ya está publicada; no se toca.")
        return

    def apunta_aqui():
        if api(f"repos/{repo}/commits/refs/tags/{etiqueta}")["sha"] != sha:
            raise Rechazo(f"{etiqueta} no apunta a {sha}. No se publica.")

    if etiqueta not in etiquetas_de(repo):
        bot = "github-actions[bot]"
        campos = {
            "tag": etiqueta,
            "message": f"Maestro {version}",
            "object": sha,
            "type": "commit",
            "tagger[name]": bot,
            "tagger[email]": f"41898282+{bot}@users.noreply.github.com",
        }
        objeto = api(
            f"repos/{repo}/git/tags", "--method", "POST", *(x for k, v in campos.items() for x in ("-f", f"{k}={v}"))
        )
        # Solo crea: si la etiqueta apareció entretanto, GitHub responde con un error y no la mueve.
        api(
            f"repos/{repo}/git/refs",
            "--method", "POST", "-f", f"ref=refs/tags/{etiqueta}", "-f", f"sha={objeto['sha']}",
        )
    apunta_aqui()

    # Primero borrador. A partir de aquí todo va contra su ID: por etiqueta, otro borrador podría suplantarlo.
    release = api(
        f"repos/{repo}/releases", "--method", "POST",
        "-f", f"tag_name={etiqueta}", "-f", f"name=Maestro {version}",
        "-F", "draft=true", "-F", "generate_release_notes=true",
    )
    creada = release.get("id") if isinstance(release, dict) else None
    if type(creada) is not int:
        raise Rechazo(f"GitHub no devolvió el ID de la release creada. Revisa a mano el borrador de {etiqueta}.")
    propia = f"repos/{repo}/releases/{creada}"
    subida = release["upload_url"].split("{")[0]
    subidos = {
        nombre: api(
            f"{subida}?name={nombre}", "--method", "POST",
            "-H", "Content-Type: application/octet-stream", "--input", str(ruta),
        )["id"]
        for nombre, ruta in archivos.items()
    }
    debido = {n: (subidos[n], "uploaded", *compilado[n]) for n in archivos}

    sin_certificar = f"No se publica {etiqueta}: revisa su borrador a mano."
    sin_confirmar = (
        f"{etiqueta}: estado sin confirmar, no la des por publicada ni repitas a ciegas. "
        f"Mira antes en GitHub la release {creada}."
    )

    def pedir(aviso, *args):
        try:
            return api(propia, *args)
        except subprocess.CalledProcessError as error:
            raise Rechazo(f"{aviso} Falló la petición: {error.stderr}")
        except ValueError:
            raise Rechazo(f"{aviso} La respuesta no es JSON.")

    def exigir(hay, borrador, dudoso, distinto):
        """De un GET o PATCH no se cree nada hasta ver que habla de la release creada y que está entero."""
        if not isinstance(hay, dict) or type(hay.get("id")) is not int or hay["id"] != creada:
            raise Rechazo(f"{dudoso} La respuesta no identifica la release {creada}.")
        if hay.get("draft") is not borrador:
            # Antes de publicar es un cambio ajeno; después, GitHub no confirma la publicación.
            raise Rechazo(distinto if borrador else f"{dudoso} GitHub responde draft={hay.get('draft')!r}.")
        if not borrador and hay.get("tag_name") != etiqueta:
            raise Rechazo(f"{dudoso} Esperaba la etiqueta {etiqueta} y la respuesta trae {hay.get('tag_name')!r}.")
        adjuntos = hay.get("assets")
        if not isinstance(adjuntos, list) or not all(
            isinstance(a, dict) and isinstance(a.get("name"), str) for a in adjuntos
        ):
            raise Rechazo(f"{dudoso} La respuesta no trae la lista de archivos.")
        for a in adjuntos:
            if not isinstance(a.get("digest"), str) or not HUELLA.fullmatch(a["digest"]):
                raise Rechazo(f"{dudoso} GitHub no da un digest sha256 válido de {a['name']!r}: {a.get('digest')!r}.")
        por_nombre = {a["name"]: (a.get("id"), a.get("state"), a.get("size"), a["digest"]) for a in adjuntos}
        estado = (hay.get("tag_name"), hay.get("prerelease"), len(adjuntos), por_nombre)
        if estado != (etiqueta, False, len(debido), debido):
            raise Rechazo(distinto)

    with tempfile.TemporaryDirectory() as bajada:
        for nombre, identificador in subidos.items():
            copia = Path(bajada, nombre)
            with copia.open("wb") as salida:
                gh(
                    "api", f"repos/{repo}/releases/assets/{identificador}",
                    "-H", "Accept: application/octet-stream", salida=salida,
                )
            if f"sha256:{sumar(copia)}" != compilado[nombre][1]:
                raise Rechazo(f"{nombre} no coincide con lo compilado. {etiqueta} queda en borrador.")

    # Justo antes de publicar se vuelve a leer todo, y la release propia en último lugar.
    apunta_aqui()
    exigir_la_mayor(version, etiquetas_de(repo))
    if any(r["tag_name"] == etiqueta and r["id"] != creada for r in listado(f"repos/{repo}/releases")):
        raise Rechazo(f"Apareció otra release de {etiqueta}. No se publica ni se toca ninguna; revísalas a mano.")
    cambiado = f"El borrador de {etiqueta} cambió mientras se comprobaba. Revísalo a mano."
    exigir(pedir(sin_certificar), True, sin_certificar, cambiado)
    publicada = pedir(sin_confirmar, "--method", "PATCH", "-F", "draft=false", "-f", "make_latest=true")
    exigir(publicada, False, sin_confirmar, f"{etiqueta} se publicó, pero ya no con lo comprobado. Revísala a mano.")
    print(f"Publicada {etiqueta} en {sha}.")


def main(args):
    sha = candidato()
    version = version_de(sha)
    if args[0] == "preparar":
        preparar(version, *args[1:])
        return
    repo = os.environ["GITHUB_REPOSITORY"]
    if args[0] == "publicar":
        publicar(repo, version, sha, args[1])
        return
    if args != ["validar"]:
        raise Rechazo(__doc__)
    hace_falta = decidir(repo, version, sha)
    print(f"v{version} en {sha}: {'se publicará' if hace_falta else 'ya está publicada; solo se comprueba'}.")
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as salida:
        salida.write(f"publicar={'true' if hace_falta else 'false'}\n")


if __name__ == "__main__":
    # Los mensajes llevan tildes y la consola de Windows no siempre es UTF-8.
    sys.stdout.reconfigure(encoding="utf-8")
    sys.stderr.reconfigure(encoding="utf-8")
    try:
        main(sys.argv[1:])
    except Rechazo as error:
        sys.exit(f"::error::{error}")
    except subprocess.CalledProcessError as error:
        sys.exit(f"::error::Falló {' '.join(error.cmd[:3])}: {error.stderr}")
