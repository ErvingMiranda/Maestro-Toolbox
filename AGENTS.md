# Guía para agentes y para quien llega nuevo

Maestro es una bandeja: recibe texto o un archivo, decide qué es y actúa. Esta página dice cómo trabajar en el repositorio. El porqué del diseño está en [docs/arquitectura.md](docs/arquitectura.md) y las normas para personas, en [CONTRIBUTING.md](CONTRIBUTING.md).

## Mapa

| Quiero… | Está en |
| --- | --- |
| que reconozca algo nuevo | `crates/core/src/detect.rs` |
| cambiar qué se muestra o qué se hace | `crates/core/src/action.rs` |
| cambiar la ayuda o los argumentos | `crates/cli/src/lib.rs` |
| cambiar la interfaz de terminal | `crates/cli/src/tui.rs` |
| añadir un comando que la ventana pueda pedir | `app/src/`, y registrarlo en `main.rs` |
| que Límites conozca otro agente | `crates/core/src/limits/agents.rs` y `AGENTS`, en `limits.rs` |
| que una rutina haga otra cosa | `crates/core/src/routines/run.rs`; qué puede llevar, en `routines.rs` |
| que se comparta, se importe o se explique mejor | `crates/core/src/routines/share.rs`. Un campo nuevo va también en `wiki/Formato-de-rutinas.md` y `docs/esquemas/`: una prueba lo exige |
| que Maestro proponga pasos para otro tipo de proyecto | `crates/core/src/routines/suggest.rs` |
| cambiar una pantalla | `app/ui/js/<vista>.js` y `app/ui/css/` |

## Órdenes

```sh
cargo run -- "2+2"                                        # probar un comando
cargo test                                                # núcleo y comandos
cargo test -p maestro-app                                 # ventana
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
npx prettier@3.6.2 --write app/ui app/pruebas             # interfaz
node --test app/pruebas/ventana.test.js                   # lo que decide la ventana
cargo run -- comprobar docs/ejemplos/copia-de-seguridad.maestro.json  # validar una rutina
cargo build -p maestro-app && target/debug/maestro-app    # abrir la ventana
```

Usa `MAESTRO_HOME` con una carpeta temporal para no tocar datos reales. Con `MAESTRO_UI_LOG=archivo`, Maestro escribe qué habría abierto en lugar de abrirlo.

## Reglas

1. **La lógica vive en `crates/core`.** Si algo solo funciona en la ventana, probablemente está en el sitio equivocado.
2. **`detect` no tiene efectos.** Se ejecuta con cada tecla: sin red, sin escribir y sin recorrer carpetas.
3. **Nada irreversible sin preguntar.** Escribir en Moodle o mandar algo a la Papelera pide confirmación y dice antes qué va a pasar.
4. **Lo ajeno es texto.** En la interfaz se usa `textContent`; `innerHTML` queda para lo que el núcleo ya limpió.
5. **Nunca pases por una shell.** Los nombres de archivo son argumentos, no órdenes.
6. **El repositorio de la persona solo se lee.** Las rutinas trabajan en copias de Maestro y no ejecutan código de fuera sin permiso para ese commit.
7. **Sin dependencias para lo que se resuelve en pocas líneas.** Si añades una, anótala en `THIRD_PARTY_NOTICES.md`.
8. **Comentarios breves, y solo para explicar un porqué** que el código no puede decir.
9. **La lógica nueva lleva una prueba** que falle sin ella, al final del mismo archivo. La de la ventana va en `app/pruebas`.
10. **Datos inventados** en pruebas, ejemplos y capturas.

Antes de escribir, cambiar o revisar una prueba, lee [TESTS.md](TESTS.md): cómo elegirla y cuándo ampliar.

## Textos

La interfaz, los commits y la documentación van en español, de tú y sin jerga. Un error dice qué pasó y qué hacer ahora.

## Entregar

Trabaja en una rama (`feat/…`, `fix/…`, `docs/…`) y abre un Pull Request hacia `develop` con título en Conventional Commits. De `develop` se pasa a `main`, que está protegida, y las etiquetas `v*` no se mueven. La versión se [publica sola](CONTRIBUTING.md#publicar-una-versión) al llegar a `main`: no crees etiquetas. Actualiza la ayuda, la wiki (`wiki/`) y `CHANGELOG.md` en el mismo cambio. La wiki que se lee en GitHub se publica aparte, con cada versión: [cómo](CONTRIBUTING.md#publicar-la-wiki).
