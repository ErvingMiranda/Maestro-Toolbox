<p align="right"><sub>Español · <a href="README.en.md">English</a></sub></p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/hero-es-dark.svg">
  <img src="docs/assets/hero-es-light.svg" width="100%" alt="Maestro. No eliges la herramienta, le das la cosa. Una bolita llega rebotando sobre las letras y se coloca como el punto del logo, una m minúscula.">
</picture>

<p>
  <a href="https://github.com/ErvingMiranda/Maestro-Toolbox/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/ErvingMiranda/Maestro-Toolbox/ci.yml?branch=main&style=flat-square&label=pruebas&labelColor=21392d" alt="Estado de las pruebas en main"></a>
  <a href="https://github.com/ErvingMiranda/Maestro-Toolbox/releases/latest"><img src="https://img.shields.io/github/v/release/ErvingMiranda/Maestro-Toolbox?style=flat-square&label=versi%C3%B3n&labelColor=21392d&color=5d8570" alt="Última versión publicada"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licencia-MIT-5d8570?style=flat-square&labelColor=21392d" alt="Licencia MIT"></a>
</p>

Maestro es **una sola bandeja** para las cosas pequeñas del día: ver un documento, hacer una cuenta, convertir un color, guardar una nota, saber qué tarea toca entregar. Le suelto lo que tenga a mano y averigua qué es. Estudio Ingeniería en Sistemas y es mi caja de herramientas personal. Si te sirve, es tuya.

<img src="docs/assets/demo.webp" width="100%" alt="La ventana de Maestro en uso: se escribe algo en la bandeja y la respuesta aparece al momento.">

## Pruébalo

1. Descarga `Maestro_1.0.0_x64-setup.exe` de la [última versión](https://github.com/ErvingMiranda/Maestro-Toolbox/releases/latest). Es para Windows 10 y 11, y se instala sin permisos de administrador.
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
| `mst 7d9f88` | `rgb(125, 159, 136)` |
| `algo \| mst` | Si es JSON, te lo devuelve ordenado |
| `mst https://…` | Lo abre en tu navegador |
| `mst nota comprar pan` | La guarda. Si escribes tres palabras o más, ni siquiera hace falta `nota` |
| `mst tareas` | Lo que tienes pendiente en Moodle |
| `mst limites` | Cuánto te queda de Codex y de Claude Code |
| `mst` | Abre la interfaz de terminal |
| `mst app` | Abre la ventana |

Si te equivocas al escribir, te sugiere la orden más parecida. El resto está en `mst ayuda` y en la [página de comandos](https://github.com/ErvingMiranda/Maestro-Toolbox/wiki/Comandos).

## El visor

Dejas `mst apuntes.md` abierto al lado del editor y la vista cambia al guardar. Las fórmulas de KaTeX y los diagramas de Mermaid funcionan sin internet, y las imágenes se cargan si están junto al documento.

También muestra PDF, imágenes, JSON, CSV, texto y HTML, este último con los scripts apagados. Un `.tex` se compila con el motor que ya tengas instalado (Tectonic, pdfLaTeX o XeLaTeX), y solo cuando pulsas el botón. Los documentos de Office se abren en tu aplicación de siempre.

## Academia

<img src="docs/assets/academia.png" width="100%" alt="La vista Academia con tareas de ejemplo, sus materias y fechas de entrega.">

Conecta tu Moodle con `mst conectar` y tendrás tus entregas ordenadas por fecha, un resumen de asistencia, el detalle de cada tarea y sus adjuntos. Puedes subir un archivo o enviar un borrador: Maestro te enseña qué va a hacer, espera tu confirmación y después comprueba en Moodle que quedó hecho.

La contraseña no se guarda. El token va al almacén de credenciales de tu sistema, y todo viaja por HTTPS directo a tu Moodle.

¿Solo quieres curiosear? `mst tareas demo` usa tareas inventadas y no pide cuenta.

> [!NOTE]
> Tu Moodle debe tener activado el servicio para la aplicación móvil. Los sitios que entran con SSO, el inicio de sesión único de la institución, no son compatibles. Las entregas en grupo se abren en Moodle.

## Rápido de verdad

La versión anterior era de PowerShell y tardaba más de medio segundo en sumar dos números. Esta es Rust.

| En mi PC con Windows 11 | Tiempo |
| --- | --- |
| Responder a un comando | 15 ms de mediana (la 0.9.0 tardaba 660 ms) |
| Tener la terminal libre después de `mst apuntes.md` | unos 25 ms |
| Ver el documento en pantalla | unos 0,8 s |

Son medidas de un solo equipo. En el tuyo cambiarán.

## Bosque y Atardecer

Me gustaban las dos paletas, así que son dos temas. Cambia con `mst tema atardecer`, con `mst tema bosque` o desde la ventana. La interfaz de terminal se pinta con el mismo tema.

<table>
  <tr>
    <td width="50%"><img src="docs/assets/ventana-bosque.png" alt="La ventana de Maestro con el tema Bosque, en verdes apagados."></td>
    <td width="50%"><img src="docs/assets/ventana-atardecer.png" alt="La misma ventana con el tema Atardecer, en vino, coral y celeste."></td>
  </tr>
</table>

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
        ui["Vista<br/>ui/app.js<br/>ui/academia.js"]
        tauri["Tauri<br/>src/main.rs"]
    end
    subgraph core["crates/core"]
        lib["lib.rs<br/>detect, describe, run"]
        cosas["calc, markdown, tex<br/>academia, limits"]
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

Para lo que no pasa por la bandeja, como mostrar un documento o entregar una tarea, `src/main.rs` llama directo al módulo que toca.

Para compilarlo necesitas Rust 1.101 o posterior y, para la ventana, las [dependencias de Tauri](https://v2.tauri.app/start/prerequisites/):

```sh
cargo build --release               # los comandos
cargo build --release --workspace   # también la ventana
```

El porqué de cada pieza está en [docs/arquitectura.md](docs/arquitectura.md).

## Lo que conviene saber antes

- **Windows es donde lo uso y lo pruebo.** En macOS y Linux compila y pasa las pruebas automáticas, pero nadie ha usado la ventana a mano. Trátalo como experimental y [cuéntame](https://github.com/ErvingMiranda/Maestro-Toolbox/issues/new/choose) cómo te fue.
- **El instalador no está firmado.** De ahí el aviso de SmartScreen.
- **Tus datos se quedan contigo.** Notas, tema y recientes son archivos de texto en `%APPDATA%\Maestro` o `~/.config/maestro`. No hay telemetría. Solo usa la red para tu Moodle, los enlaces que abres y la CLI de Codex cuando preguntas por tus límites.

## Sigue por aquí

La [wiki](https://github.com/ErvingMiranda/Maestro-Toolbox/wiki) tiene las guías completas. Si quieres echar una mano, empieza por [CONTRIBUTING.md](CONTRIBUTING.md). Si encuentras un fallo de seguridad, sigue [SECURITY.md](SECURITY.md) y no abras un issue público. Los cambios de cada versión están en el [CHANGELOG](CHANGELOG.md).

Maestro reemplaza a [Maestro-CLI](https://github.com/ErvingMiranda/Maestro-CLI), mi versión en PowerShell, ya archivada. [Roberto](https://github.com/robertofabiot) y su [moodle-mcp](https://github.com/robertofabiot/moodle-mcp) fueron la referencia para entenderme con Moodle. Gracias.

[MIT](LICENSE) · Erving Miranda
