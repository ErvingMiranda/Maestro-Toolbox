<p align="right"><sub>Español · <a href="README.en.md">English</a></sub></p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/hero-es-dark.svg">
  <img src="docs/assets/hero-es-light.svg" width="100%" alt="Maestro. No eliges la herramienta, le das la cosa. Una bolita llega rebotando sobre las letras y se coloca como el punto del logo, una m minúscula.">
</picture>

<p>
  <a href="https://github.com/ErvingMiranda/Maestro-Toolbox/actions/workflows/release.yml"><img src="https://img.shields.io/github/actions/workflow/status/ErvingMiranda/Maestro-Toolbox/release.yml?branch=main&style=flat-square&label=pruebas&labelColor=21392d" alt="Estado de las pruebas en main"></a>
  <a href="https://github.com/ErvingMiranda/Maestro-Toolbox/releases/latest"><img src="https://img.shields.io/github/v/release/ErvingMiranda/Maestro-Toolbox?style=flat-square&label=versi%C3%B3n&labelColor=21392d&color=5d8570" alt="Última versión publicada"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licencia-MIT-5d8570?style=flat-square&labelColor=21392d" alt="Licencia MIT"></a>
</p>

Maestro es **una sola bandeja** para las cosas pequeñas del día: ver un documento, hacer una cuenta, convertir un color, guardar una nota, saber qué tarea toca entregar, abrir una aplicación, preparar un proyecto con un botón o descubrir qué llenó el disco. Le sueltas lo que tengas a mano y averigua qué es. Nació como mi caja de herramientas de estudiante de Ingeniería en Sistemas y está pensada para que también sea la tuya.

<img src="docs/assets/demo.webp" width="100%" alt="La ventana de Maestro en uso: se escribe algo en la bandeja y la respuesta aparece al momento.">

## Pruébalo

1. Descarga `Maestro_1.4.0_x64-setup.exe` de la [última versión](https://github.com/ErvingMiranda/Maestro-Toolbox/releases/latest). Es para Windows 10 y 11, y se instala sin permisos de administrador.
2. Ejecútalo. Todavía no está firmado, así que SmartScreen puede avisarte. [Aquí explico cómo comprobar el archivo](https://github.com/ErvingMiranda/Maestro-Toolbox/wiki/Instalacion#el-aviso-de-smartscreen).
3. Abre una terminal **nueva** y dale algo:

```powershell
mst "(18.5+17)/2"
```

También queda en el menú Inicio, por si hoy no tienes ganas de terminal. Para macOS, Linux o compilarlo tú, mira la [guía de instalación](https://github.com/ErvingMiranda/Maestro-Toolbox/wiki/Instalacion).

## Le das algo, hace algo

<img src="docs/assets/terminal.svg" width="100%" alt="Una terminal con seis usos de mst: calcula 17.75, convierte el color 7d9f88 a rgb(125, 159, 136), da formato a un JSON, guarda la nota comprar pan, sugiere view cuando escribes viw y abre apuntes.md en la ventana.">

`mst` y `maestro` son el mismo programa. Usa el que te salga más natural.

| Le das | Hace |
| --- | --- |
| `mst apuntes.md` | Lo abre en el visor y lo actualiza cada vez que guardas |
| `mst "(18.5+17)/2"` | `17.75` |
| `mst "x^2/3 + sqrt(x)"` | La fórmula en LaTeX. En la ventana la ves dibujada |
| `mst 7d9f88` | `rgb(125, 159, 136)` |
| `algo \| mst` | Si es JSON, te lo devuelve ordenado |
| `mst https://…` | Lo abre en tu navegador |
| `mst nota comprar pan` | La guarda. Si escribes tres palabras o más, ni siquiera hace falta `nota` |
| `mst tareas` | Lo que tienes pendiente en Moodle |
| `mst abrir spotify` | Abre la aplicación |
| `mst spotify "las mañanitas"` | Lo busca en Spotify. También `mst ytmusic` y `mst youtube` |
| `mst youtube gatos --r` | Abre un video al azar, con una clave gratuita de Google |
| `mst rutina respaldo` | Ejecuta una de tus rutinas |
| `mst comprobar mia.maestro.json` | Dice si una rutina está bien escrita, sin ejecutarla |
| `mst equipo` | Cómo van el procesador, la memoria y los discos |
| `mst espacio Descargas` | Qué ocupa esa carpeta, de mayor a menor |
| `mst limites` | Cuánto te queda de Codex, Claude Code, Antigravity, Copilot o Grok Build, según los que uses |
| `mst` | Abre la interfaz de terminal |
| `mst app` | Abre la ventana |

Si te equivocas al escribir, te sugiere la orden más parecida. El resto está en `mst ayuda` y en la [página de comandos](https://github.com/ErvingMiranda/Maestro-Toolbox/wiki/Comandos).

## El visor

Dejas `mst apuntes.md` abierto al lado del editor y la vista cambia al guardar. Las fórmulas de KaTeX y los diagramas de Mermaid funcionan sin internet, y las imágenes se cargan si están junto al documento.

Cada documento se puede leer en cuatro estilos: **Maestro**, **Académico** para que parezca un artículo, **Cuaderno** con letra a mano y renglones, y **Pizarra** para la noche. El botón **Imprimir** sirve también para guardarlo en PDF.

<img src="docs/assets/estilos.png" width="100%" alt="El mismo apunte de integrales en los cuatro estilos de lectura: Maestro, Académico, Cuaderno y Pizarra.">

También muestra PDF, imágenes, código con colores, CSV como tabla, cuadernos de Jupyter, JSON, texto y HTML, este último con los scripts apagados. Un `.tex` se compila con el motor que ya tengas instalado (Tectonic, pdfLaTeX o XeLaTeX), y solo cuando pulsas el botón. Los documentos de Office se abren en tu aplicación de siempre.

## Rutinas: varios pasos, un botón

Hay cosas que siempre haces en el mismo orden: instalar, cargar datos, arrancar el servidor y abrir el navegador. O copiar una carpeta antes de tocarla. Una **rutina** guarda esos pasos y los ejecuta con un clic, con interruptores para lo que cambia cada vez.

<img src="docs/assets/rutinas.png" width="100%" alt="La vista Rutinas con una en marcha arriba y cuatro tarjetas debajo, cada una con su botón Ejecutar. Los datos son de ejemplo.">

Dale una carpeta o un script y Maestro propone los pasos. Si el proyecto usa Git, eliges qué ejecutar: una rama, un Pull Request o un commit. Lo prepara en una copia aparte, así que tu carpeta no cambia y puedes tener dos versiones abiertas a la vez para compararlas. El código de otras personas no se ejecuta hasta que lo autorizas.

<img src="docs/assets/rutina.png" width="100%" alt="Una rutina de ejemplo ya lista: a la izquierda la versión y las opciones, y a la derecha los pasos hechos, con una bolita que marca por dónde va.">

¿Le serviría a alguien más? **Compartir** la guarda en un archivo `.maestro.json` sin tus carpetas, tu usuario ni tus contraseñas. Quien la reciba la suelta en su Maestro, la revisa, elige sus propias carpetas y la guarda. Nada se ejecuta por importarla.

<img src="docs/assets/compartir.png" width="100%" alt="Compartir una rutina de ejemplo: a la izquierda la plantilla, a la derecha el respaldo, y debajo la lista de carpetas y contraseñas que se quitan del archivo.">

La [guía de Rutinas](https://github.com/ErvingMiranda/Maestro-Toolbox/wiki/Rutinas) explica cómo crear la tuya. Si prefieres escribirla a mano o pedírsela a una IA, el [formato](https://github.com/ErvingMiranda/Maestro-Toolbox/wiki/Formato-de-rutinas) está documentado campo por campo, con un [ejemplo](docs/ejemplos/copia-de-seguridad.maestro.json) y un [JSON Schema](docs/esquemas/rutina-1.json).

## Tu equipo, de un vistazo

`mst equipo` enseña cómo van el procesador y la memoria, cuánto queda en cada disco y qué programas pesan más. `mst espacio` dibuja un disco o una carpeta como un mapa: cuanto más grande el rectángulo, más ocupa. Entras en una carpeta con un clic y lo que sobra puede ir a la Papelera, siempre después de confirmarlo.

<table>
  <tr>
    <td width="50%"><img src="docs/assets/equipo.png" alt="La vista Equipo con el uso del procesador y la memoria, los discos y los programas que más memoria usan. Los datos son de ejemplo."></td>
    <td width="50%"><img src="docs/assets/espacio.png" alt="El mapa de una carpeta de ejemplo: Videos es el rectángulo más grande, seguido de Universidad y AppData."></td>
  </tr>
</table>

## Tus aplicaciones, a mano

La vista **Apps** reúne todo lo que hay en tu menú Inicio. Marca una estrella y esa aplicación aparecerá también en la pantalla de inicio. Desde la terminal basta `mst abrir` y parte del nombre.

<img src="docs/assets/apps.png" width="100%" alt="La vista Apps con cuatro favoritas arriba y el resto debajo. Las aplicaciones son de ejemplo.">

Y para tener Maestro siempre cerca, `mst atajo m` hace que **Ctrl + Alt + M** lo abra desde cualquier programa. El atajo lo vigila Windows, así que Maestro no se queda abierto en segundo plano.

> [!NOTE]
> Las aplicaciones y el atajo de teclado son, por ahora, solo para Windows.

## Academia

<img src="docs/assets/academia.png" width="100%" alt="La vista Academia con tareas de ejemplo, sus materias y fechas de entrega.">

Conecta tu Moodle con `mst conectar` y tendrás tus entregas ordenadas por fecha, un resumen de asistencia, el detalle de cada tarea y sus adjuntos. Puedes subir un archivo o enviar un borrador: Maestro te enseña qué va a hacer, espera tu confirmación y después comprueba en Moodle que quedó hecho.

La contraseña no se guarda. El token va al almacén de credenciales de tu sistema, y todo viaja por HTTPS directo a tu Moodle.

¿Solo quieres curiosear? `mst tareas demo` usa tareas inventadas y no pide cuenta.

> [!NOTE]
> Tu Moodle debe tener activado el servicio para la aplicación móvil. Los sitios que entran con SSO, el inicio de sesión único de la institución, no son compatibles. Las entregas en grupo se abren en Moodle.

## Rápido de verdad

Está escrito en Rust y no deja nada en segundo plano.

| En mi PC con Windows 11 | Tiempo |
| --- | --- |
| Responder a un comando | 15 ms de mediana |
| Tener la terminal libre después de `mst apuntes.md` | unos 25 ms |
| Ver el documento en pantalla | unos 0,8 s |

Son medidas de un solo equipo. En el tuyo cambiarán.

## A tu gusto

Hay seis temas y puedes crear el tuyo con cualquier color: `mst tema "#7d9f88"`. Maestro suaviza los colores muy intensos para que la ventana siga siendo cómoda. También puedes elegirlo en **Ajustes**, y la interfaz de terminal se pinta igual.

<img src="docs/assets/temas.webp" width="100%" alt="La ventana de Maestro en los temas Bosque, Atardecer, Océano, Lavanda, Café y Noche.">

El cristal refracta el fondo de verdad en Windows. En los demás sistemas se queda en desenfoque.

## Cómo está hecho

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/architecture-es-dark.svg">
  <img src="docs/assets/architecture-es-light.svg" width="100%" alt="Un documento, una cuenta, un color, JSON, un enlace y una nota caen por turnos en la bandeja. crates/core dice qué es cada uno y la respuesta llega igual a la terminal, la TUI y la ventana.">
</picture>

Hay un solo cerebro, `crates/core`. La terminal, la TUI (la interfaz que se dibuja dentro de la terminal, hecha con ratatui) y la ventana le preguntan a él, así que nunca se contradicen. La ventana usa Tauri con HTML, CSS y JavaScript a secas, sin framework ni empaquetador.

```mermaid
flowchart LR
    subgraph cli["crates/cli"]
        bins["mst y maestro<br/>lib.rs"]
        tui["TUI<br/>tui.rs"]
    end
    subgraph app["app"]
        ui["Vista<br/>ui/js y ui/css"]
        tauri["Tauri<br/>src"]
    end
    subgraph core["crates/core"]
        lib["detect.rs<br/>action.rs"]
        cosas["calc, markdown, formats, tex<br/>academia, limits<br/>machine, space, apps<br/>routines"]
        base["store, system<br/>say, when"]
    end
    bins -->|sin argumentos| tui
    bins --> lib
    tui --> lib
    ui -->|invoke| tauri
    tauri --> lib
    lib --> cosas
    lib --> base
    classDef cara fill:#e6cf9c,stroke:#b98a4e,color:#14251d
    classDef cerebro fill:#3b5f4e,stroke:#7d9f88,color:#f4f2e8
    class bins,tui,ui,tauri cara
    class lib,cosas,base cerebro
    style cli fill:none,stroke:#7d9f88
    style app fill:none,stroke:#7d9f88
    style core fill:none,stroke:#7d9f88
```

Para lo que no pasa por la bandeja, como mostrar un documento o entregar una tarea, la ventana llama directo al módulo que toca.

Para compilarlo necesitas Rust 1.101 o posterior y, para la ventana, las [dependencias de Tauri](https://v2.tauri.app/start/prerequisites/):

```sh
cargo build --release               # los comandos
cargo build --release --workspace   # también la ventana
```

El porqué de cada pieza está en [docs/arquitectura.md](docs/arquitectura.md).

## Lo que conviene saber antes

- **Windows es donde lo uso y lo pruebo.** En macOS y Linux compila y pasa las pruebas automáticas, pero nadie ha usado la ventana a mano. Trátalo como experimental y [cuéntame](https://github.com/ErvingMiranda/Maestro-Toolbox/issues/new/choose) cómo te fue.
- **El instalador no está firmado.** De ahí el aviso de SmartScreen.
- **Tus datos se quedan contigo.** Notas, ajustes, favoritas y recientes son archivos de texto en `%APPDATA%\Maestro` o `~/.config/maestro`. No hay telemetría. Solo usa la red para tu Moodle, los enlaces que abres, los proyectos de Git de tus rutinas y tus agentes de código cuando preguntas por tus límites.

## Sigue por aquí

La [wiki](https://github.com/ErvingMiranda/Maestro-Toolbox/wiki) tiene las guías completas. Si quieres echar una mano, empieza por [CONTRIBUTING.md](CONTRIBUTING.md). Si encuentras un fallo de seguridad, sigue [SECURITY.md](SECURITY.md) y no abras un issue público. Los cambios de cada versión están en el [CHANGELOG](CHANGELOG.md).

[Roberto](https://github.com/robertofabiot) y su [moodle-mcp](https://github.com/robertofabiot/moodle-mcp) fueron la referencia para entenderme con Moodle. Gracias.

[MIT](LICENSE) · Erving Miranda
