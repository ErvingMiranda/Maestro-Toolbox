<p align="right"><sub><a href="README.md">Español</a> · English</sub></p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/hero-en-dark.svg">
  <img src="docs/assets/hero-en-light.svg" width="100%" alt="Maestro. You don't pick the tool. You hand it the thing. A small ball bounces across the letters and settles as the dot of the logo, a lowercase m.">
</picture>

<p>
  <a href="https://github.com/ErvingMiranda/Maestro-Toolbox/actions/workflows/release.yml"><img src="https://img.shields.io/github/actions/workflow/status/ErvingMiranda/Maestro-Toolbox/release.yml?branch=main&style=flat-square&label=tests&labelColor=21392d" alt="Test status on main"></a>
  <a href="https://github.com/ErvingMiranda/Maestro-Toolbox/releases/latest"><img src="https://img.shields.io/github/v/release/ErvingMiranda/Maestro-Toolbox?style=flat-square&label=release&labelColor=21392d&color=5d8570" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-MIT-5d8570?style=flat-square&labelColor=21392d" alt="MIT licence"></a>
</p>

Maestro is **a single tray** for the small things in a day: reading a document, a quick sum, converting a colour, keeping a note, finding out which assignment is due, opening an app, or seeing what filled up the disk. I drop in whatever I have and it works out what it is. I study Systems Engineering and this is my personal toolbox. You're welcome to it.

The program itself speaks Spanish. The commands are short and few, so you won't need much of it.

<img src="docs/assets/demo.webp" width="100%" alt="The Maestro window in use: something is typed into the tray and the answer appears right away.">

## Try it

1. Download `Maestro_1.4.1_x64-setup.exe` from the [latest release](https://github.com/ErvingMiranda/Maestro-Toolbox/releases/latest). It's for Windows 10 and 11 and needs no admin rights.
2. Run it. It isn't code-signed yet, so SmartScreen may warn you.
3. Open a **new** terminal and hand it something:

```powershell
mst "(18.5+17)/2"
```

It's in the Start menu too. For macOS, Linux or building it yourself, see the [installation guide](https://github.com/ErvingMiranda/Maestro-Toolbox/wiki/Instalacion) (in Spanish).

## You hand it something, it does something

<img src="docs/assets/terminal.svg" width="100%" alt="A terminal with six uses of mst: it works out 17.75, turns the colour 7d9f88 into rgb(125, 159, 136), formats some JSON, saves a note, suggests view when you type viw, and opens apuntes.md in the window.">

`mst` and `maestro` are the same program.

| You hand it | It does |
| --- | --- |
| `mst notes.md` | Opens it in the viewer and refreshes on every save |
| `mst "(18.5+17)/2"` | `17.75` |
| `mst "x^2/3 + sqrt(x)"` | The formula in LaTeX. The window draws it |
| `mst 7d9f88` | `rgb(125, 159, 136)` |
| `something \| mst` | If it's JSON, hands it back formatted |
| `mst https://…` | Opens it in your browser |
| `mst nota buy bread` | Saves a note |
| `mst tareas` | What you still have due in Moodle |
| `mst abrir spotify` | Opens that app |
| `mst spotify "las mañanitas"` | Searches Spotify. Also `mst ytmusic` and `mst youtube` |
| `mst youtube gatos --r` | Opens a random video, using a free Google API key |
| `mst equipo` | Processor, memory and disk usage |
| `mst espacio Downloads` | What takes up space in that folder, largest first |
| `mst limites` | How much quota you have left in Codex, Claude Code, Antigravity, Copilot or Grok Build, whichever you use |
| `mst` | Opens the terminal interface |
| `mst app` | Opens the window |

**The viewer** renders Markdown with KaTeX formulas and Mermaid diagrams offline, plus PDF, images, highlighted code, CSV as a table, Jupyter notebooks, JSON, text and HTML with scripts turned off. There are four reading styles, and printing also saves to PDF. LaTeX is compiled with the engine you already have, and only when you press the button. Office documents open in your usual app.

<img src="docs/assets/estilos.png" width="100%" alt="The same calculus note in the four reading styles: Maestro, academic, notebook and blackboard.">

**Your computer.** `mst equipo` shows processor, memory, disks and the heaviest programs. `mst espacio` draws a disk or folder as a map where bigger means heavier. You can send what you don't need to the Recycle Bin, always after confirming.

<table>
  <tr>
    <td width="50%"><img src="docs/assets/equipo.png" alt="The Equipo view with processor, memory, disks and programs, using sample data."></td>
    <td width="50%"><img src="docs/assets/espacio.png" alt="A map of a sample folder where each rectangle is as big as the space it takes."></td>
  </tr>
</table>

**Routines** run several steps with one button: install, load sample data, start the server and open the browser, or back up a folder before you touch it. Point Maestro at a project or a script and it suggests the steps. With Git, you pick a branch, a pull request or a commit, and it's prepared in a separate copy, so your folder never changes. Code from other people doesn't run until you allow it. You can share a routine as a `.maestro.json` template that leaves out your folders, your user name and your passwords; whoever imports it reviews it and picks their own folders before anything runs. The [format](https://github.com/ErvingMiranda/Maestro-Toolbox/wiki/Formato-de-rutinas) is documented field by field (in Spanish), with an [example](docs/ejemplos/copia-de-seguridad.maestro.json) and a [JSON Schema](docs/esquemas/rutina-1.json).

<img src="docs/assets/rutinas.png" width="100%" alt="The Rutinas view with one routine running and four cards below, using sample data.">

**Your apps** (Windows only for now). Everything in your Start menu, with your favourites on the home screen. `mst atajo m` makes **Ctrl + Alt + M** open Maestro from anywhere; Windows watches for the shortcut, so nothing stays running.

**Academia** connects to your Moodle: due dates, attendance, task details and attachments. You can upload a file or submit a draft; Maestro shows you what it's about to do, waits for your confirmation and then checks in Moodle that it went through. Your password is never stored, and the token goes to your system's credential store. `mst tareas demo` lets you look around without an account.

<img src="docs/assets/academia.png" width="100%" alt="The Academia view with sample tasks, their courses and due dates.">

## Actually fast

It's written in Rust and leaves nothing running in the background.

| On my Windows 11 PC | Time |
| --- | --- |
| Answering a command | 15 ms median |
| Getting the terminal back after `mst notes.md` | about 25 ms |
| Seeing the document on screen | about 0.8 s |

These come from a single machine. Yours will differ.

## Make it yours

There are six themes, and you can make your own from any colour with `mst tema "#7d9f88"`. Very intense colours are softened so the window stays comfortable.

<img src="docs/assets/temas.webp" width="100%" alt="The Maestro window in the Bosque, Atardecer, Océano, Lavanda, Café and Noche themes.">

## How it's built

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/architecture-en-dark.svg">
  <img src="docs/assets/architecture-en-light.svg" width="100%" alt="A document, a sum, a colour, JSON, a link and a note drop into the tray in turn. crates/core says what each one is, and the same answer reaches the terminal, the TUI and the window.">
</picture>

There is one brain, `crates/core`, written in Rust. The command and the TUI (`crates/cli`, drawn with ratatui) and the Tauri window (`app`, plain HTML, CSS and JavaScript) all ask it, so they never disagree. You need Rust 1.101 or later and, for the window, the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/):

```sh
cargo build --release               # the commands
cargo build --release --workspace   # the window too
```

The [Spanish README](README.md#cómo-está-hecho) has a diagram of the code.

## Worth knowing first

- **Windows is where I use and test it.** On macOS and Linux it compiles and passes the automated tests, but nobody has tried the window by hand. Treat it as experimental.
- **The installer isn't signed**, hence the SmartScreen warning.
- **Moodle needs its mobile app service enabled.** Sites that sign in through SSO aren't supported, and group submissions open in Moodle.
- **Your data stays with you.** Notes, settings, favourites and recent files are plain text in `%APPDATA%\Maestro` or `~/.config/maestro`. There is no telemetry. The network is used only for your Moodle, the links you open, the Git projects in your routines, and your coding agents' own programs when you ask for your limits.

## Where to go next

The [wiki](https://github.com/ErvingMiranda/Maestro-Toolbox/wiki), [CONTRIBUTING.md](CONTRIBUTING.md) and [SECURITY.md](SECURITY.md) are in Spanish; issues in English are fine.

[Roberto](https://github.com/robertofabiot) and the [moodle-mcp](https://github.com/robertofabiot/moodle-mcp) project were my reference for talking to Moodle. Thank you.

[MIT](LICENSE) · Erving Miranda
