# Cambios

El formato sigue [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y las versiones, [Versionado Semántico](https://semver.org/lang/es/).

## [Sin publicar]

## [1.4.1] - 2027-01-02

### Corregido

- En Windows, el instalador conserva el lugar de Maestro en el PATH al actualizar en la misma carpeta. También recuerda el atajo de teclado en modo silencioso. Cierra los tres programas antes de instalar.

### Cambiado

- Las versiones se publican solas cuando llegan a `main` con un número nuevo, después de pasar las pruebas. No cambia nada de Maestro.

## [1.4.0] - 2027-01-01

### Añadido

- `mst spotify "las mañanitas"`, `mst ytmusic "las mañanitas"` y `mst youtube "gatos"` abren la búsqueda en cada sitio, sin cuentas ni claves. También desde la interfaz de terminal y la ventana. En Windows, Spotify se abre en su aplicación si la tienes.
- `mst youtube gatos --r` abre un video al azar, del canal si buscas uno por su nombre. Con `ytmusic`, algo de música. Usa la API oficial de YouTube con una clave gratuita tuya, que pones en **Ajustes** o con `mst conectar youtube` y se guarda en el almacén de credenciales del sistema.

### Cambiado

- El ejemplo de **Importar**, **Guardar un ejemplo** es ahora una copia de seguridad con la fecha en el nombre. Funciona en cualquier equipo sin instalar nada; el de antes necesitaba un proyecto web.

## [1.3.1] - 2026-12-30

### Cambiado

- En Windows, Maestro usa una versión más reciente de la biblioteca con la que habla con el sistema: aplicaciones, música, atajo, espacio y equipo. No cambia nada de lo que ves ni de lo que tenías guardado.

## [1.3.0] - 2026-12-30

### Añadido

- **Rutinas**: varios pasos con un solo botón. Prepara y abre un proyecto, lanza tus scripts, copia una carpeta o abre todo lo que usas para estudiar.
  - Se crean, cambian y duplican desde la ventana, con interruptores, listas y campos para lo que elijas cada vez. Maestro propone los pasos al darle un proyecto o un script. Cambiar el nombre de una opción conserva su contraseña y lo que tenías elegido.
  - Cada paso muestra cómo va y lo que escribe. Puedes tener varias en marcha, detenerlas, repetirlas y consultar las anteriores.
  - Con un proyecto de Git, eliges una rama, un Pull Request o un commit. Se prepara en una copia aparte: tu carpeta y tus ramas no cambian. Sirve con Git LFS, con clones parciales y con las copias en un disco externo.
  - El código de otras personas no se ejecuta hasta que lo autorizas, y no recibe tus contraseñas ni comparte copia con tus versiones.
  - Detener una cierra solo lo suyo. Si algo se corta a mitad o no se pudo recoger, no dice que terminó bien, y después puedes recoger lo que quedó.
  - Un paso puede repetirse si falla, y tú decides cuánto se espera a un programa que arranca despacio.
- **Compartir una rutina**: como plantilla, sin tus carpetas, tu usuario, correos ni contraseñas, o como respaldo para ti. Antes de guardarla ves qué se quitó.
- **Importar una rutina** desde un archivo `.maestro.json`, un texto pegado o soltándola en la ventana. La revisas, eliges las carpetas y programas de tu equipo y decides. Importar nunca ejecuta nada ni trae permisos o contraseñas de otro equipo. Si ya la tenías, eliges cuál reemplazar o te quedas con las dos.
- El [formato de las rutinas](https://github.com/ErvingMiranda/Maestro-Toolbox/wiki/Formato-de-rutinas) está documentado campo por campo, con un ejemplo, un JSON Schema y una guía lista para pegársela a una IA.
- `mst rutinas`, `mst rutina respaldo` y `mst comprobar mia.maestro.json`. Si encajan varias, te dice cómo nombrar cada una en vez de elegir por ti. Las favoritas también están en Inicio.

### Corregido

- Pulsar Enter dos veces seguidas en la bandeja ya no ejecuta lo que había antes de terminar de escribir.
- Los comandos `mst` y `maestro` arrancan también en un Windows recién instalado. Antes hacía falta una biblioteca de Visual C++ que no todos los equipos tienen.
- Actualizar en Windows conserva el atajo de teclado que abre Maestro.

## [1.2.0] - 2026-12-25

### Añadido

- **Límites** muestra los agentes que tengas instalados. A Codex y Claude Code se suman Antigravity, GitHub Copilot y Grok Build. De Cursor y Gemini CLI, que no dejan consultarla desde fuera, dice dónde mirarla.

### Cambiado

- En la ventana, cada agente aparece en cuanto responde.
- Los textos ya no dan por hecho que usaste la versión de PowerShell ni que tienes Codex y Claude Code.

## [1.1.1] - 2026-12-25

### Corregido

- **Asistencia** explica sus colores al principio y avisa de que un 0% puede deberse a que el docente no puntúa la lista.
- Academia ya no te trae de vuelta si cambias de sección mientras se abre.

## [1.1.0] - 2026-12-25

### Añadido

- **Equipo**: procesador, memoria, discos y los programas que más pesan, en vivo.
- **Espacio**: un mapa de qué ocupa un disco o una carpeta, con envío a la Papelera bajo confirmación.
- **Apps**: las aplicaciones del menú Inicio, con favoritas en la pantalla de inicio y `mst abrir spotify`. Solo en Windows.
- `mst atajo m`, para abrir Maestro con Ctrl + Alt + M sin dejar nada en segundo plano. Solo en Windows.
- Cuatro temas nuevos, océano, lavanda, café y noche, y el tuyo a partir de cualquier color.
- Cuatro estilos de lectura: Maestro, Académico, Cuaderno y Pizarra.
- El visor resalta código, muestra los CSV como tabla y abre cuadernos de Jupyter.
- **Imprimir**, que también guarda en PDF.
- Vista **Ajustes** con el tema, el estilo y el atajo.
- `AGENTS.md` y `CLAUDE.md` para trabajar en el repositorio con agentes.
- **Fórmulas como en el cuaderno**: `x^2/3`, `√(x+1)` o `e^(x/2) + sen(2x) = 3` se ven dibujadas y se copian en LaTeX. Sin incógnitas, como `sqrt(16)` o `sen(30°)`, dan el resultado. El botón **√x** abre teclas para escribirlas.
- **Inicio** muestra la hora, la fecha y, solo en Windows y solo mientras suena algo, qué se está reproduciendo.
- **?** abre una guía con todo lo que Maestro puede recibir y ejemplos que se prueban con un clic.
- **Conectar Claude Code** desde Límites, o con `mst conectar claude`. Si otro programa ya usa la línea de estado, los dos conviven.
- Asistencia con tu porcentaje y una barra por curso, cuando Moodle los publica.
- **Espacio** tiene su propia pestaña, con una señal mientras mide y cuando termina.

### Cambiado

- Volver a abrir Maestro trae al frente la ventana que ya estaba abierta, en lugar de crear otra.
- El código se repartió en un archivo por tarea, y la CI comprueba el formato de la ventana y el título de cada Pull Request.
- Cambiar de sección ya no pierde nada: la medición de un disco sigue, y Academia, Límites, Equipo y Apps vuelven como estaban.
- La bandeja te invita a probar: «Escribe algo y mira qué pasa…».
- La bandeja aparece solo en Inicio. `Ctrl+K` te lleva a ella desde cualquier sección.

## [1.0.0] - 2026-12-24

Primera versión en Rust.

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

- Las órdenes locales responden en unos 15 ms en el equipo del autor.
- La línea de estado para Claude Code es ahora `mst estado-claude`, en lugar de un script.
- El token de Moodle se guarda en el almacén de credenciales de cada sistema, no solo en el de Windows.
- `mst actualizar` abre la página de descarga en lugar de actualizar un clon de Git.

### Eliminado

- El orquestador de agentes: `run`, `review`, `implement`, `diff`, `prepare` y `orchestrate`, con sus worktrees, adjuntos y configuración.
- `doctor` y `check`, que revisaban el entorno de los agentes.
- **Delegar** y la agenda clásica con token manual, en Academia.
- LuaLaTeX, `latexmk` y la opción `--engine`.

[Sin publicar]: https://github.com/ErvingMiranda/Maestro-Toolbox/compare/v1.4.1...HEAD
[1.4.1]: https://github.com/ErvingMiranda/Maestro-Toolbox/compare/v1.4.0...v1.4.1
[1.4.0]: https://github.com/ErvingMiranda/Maestro-Toolbox/compare/v1.3.1...v1.4.0
[1.3.1]: https://github.com/ErvingMiranda/Maestro-Toolbox/compare/v1.3.0...v1.3.1
[1.3.0]: https://github.com/ErvingMiranda/Maestro-Toolbox/compare/v1.2.0...v1.3.0
[1.2.0]: https://github.com/ErvingMiranda/Maestro-Toolbox/compare/v1.1.1...v1.2.0
[1.1.1]: https://github.com/ErvingMiranda/Maestro-Toolbox/compare/v1.1.0...v1.1.1
[1.1.0]: https://github.com/ErvingMiranda/Maestro-Toolbox/compare/v1.0.0...v1.1.0
[1.0.0]: https://github.com/ErvingMiranda/Maestro-Toolbox/releases/tag/v1.0.0
