# Cambios

El formato sigue [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y las versiones, [Versionado Semántico](https://semver.org/lang/es/).

## [Sin publicar]

## [1.0.0] - 2026-12-24

Primera versión en Rust. Sustituye al Maestro de PowerShell, archivado en [Maestro-CLI](https://github.com/ErvingMiranda/Maestro-CLI). Si vienes de ahí, lee [cómo pasar desde la 0.9](https://github.com/ErvingMiranda/Maestro-Toolbox/wiki/Venir-de-la-0.9).

### Añadido

- Una sola bandeja que reconoce lo que recibe: documentos, cuentas, colores, JSON, enlaces, fórmulas y notas. Si te equivocas, sugiere la orden más parecida.
- Dos nombres para el mismo programa, `mst` y `maestro`, con el mismo núcleo que la interfaz de terminal y la ventana.
- Ventana propia, que se abre desde el menú Inicio sin pasar por la terminal.
- Visor con recarga al guardar para Markdown, HTML estático, PDF, texto, JSON, CSV e imágenes. Las fórmulas y los diagramas funcionan sin conexión.
- LaTeX a PDF con el motor que tengas instalado, solo cuando lo pides.
- `mst tareas`, `mst asistencia` y `mst conectar` para Moodle, y `mst tareas demo` para probar sin cuenta.
- Notas rápidas, con `mst nota` y `mst notas`.
- `mst limites` y la vista **Límites**, con la cuota de Codex y de Claude Code.
- Dos temas, Bosque y Atardecer.
- Instalador de Windows por usuario, sin permisos de administrador. macOS y Linux son experimentales.

### Cambiado

- Las órdenes locales responden en unos 15 ms en el equipo del autor. La 0.9 tardaba unos 660 ms.
- La línea de estado para Claude Code es ahora `mst estado-claude`, en lugar de un script.
- El token de Moodle se guarda en el almacén de credenciales de cada sistema, no solo en el de Windows.
- `mst actualizar` abre la página de descarga en lugar de actualizar un clon de Git.

### Eliminado

- El orquestador de agentes: `run`, `review`, `implement`, `diff`, `prepare` y `orchestrate`, con sus worktrees, adjuntos y configuración.
- `doctor` y `check`, que revisaban el entorno de los agentes.
- **Delegar** y la agenda clásica con token manual, en Academia.
- LuaLaTeX, `latexmk` y la opción `--engine`.

[Sin publicar]: https://github.com/ErvingMiranda/Maestro-Toolbox/compare/v1.0.0...HEAD
[1.0.0]: https://github.com/ErvingMiranda/Maestro-Toolbox/releases/tag/v1.0.0
