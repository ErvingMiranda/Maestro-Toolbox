//! `maestro` y `mst` son el mismo programa.

mod tui;

use maestro_core::{Thing, claude, detect, run, youtube};
use ratatui::crossterm::{
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    terminal,
};
use std::{
    io::{IsTerminal, Read, Write, stdin, stdout},
    path::Path,
    process::ExitCode,
};

const HELP: &str = "\
Escribe algo y Maestro lo resuelve según lo que sea. `maestro` y `mst` son lo mismo.

  mst                      abre la interfaz de terminal
  mst apuntes.md           muestra un documento; se actualiza al guardar
  mst \"(18.5+17)/2\"        calcula
  mst \"sqrt(16) + 2^3\"     también raíces, potencias, sen, log o pi
  mst \"x^2 - 3x = 0\"       con incógnitas, te da la fórmula en LaTeX
  mst 7d9f88               convierte un color
  algo | mst               lee lo que le llega, por ejemplo JSON
  mst nota comprar pan     guarda una nota (mst notas las muestra)

  mst tareas               lo que tienes pendiente en Moodle
  mst asistencia           tu porcentaje y las sesiones registradas
  mst conectar             inicia sesión en Moodle
  mst limites              cuánto te queda de tus agentes: Codex, Claude, Copilot…
  mst conectar claude      deja que Maestro lea la cuota de Claude Code (mst desconectar claude lo deshace)

  mst abrir spotify        abre una aplicación (mst apps las muestra todas)
  mst spotify mañanitas    busca en Spotify; también mst ytmusic y mst youtube
  mst youtube gatos --r    abre un video al azar; también con ytmusic (antes: mst conectar youtube)
  mst rutina respaldo      ejecuta una de tus rutinas en la ventana (mst rutinas las muestra todas)
  mst comprobar mia.json   revisa una rutina escrita a mano, sin guardarla ni ejecutarla
  mst equipo               procesador, memoria, discos y qué programas pesan más
  mst espacio C:\\Users     qué ocupa una carpeta (sin ruta, el disco del sistema)

  mst app                  abre la ventana
  mst tema océano          bosque, atardecer, océano, lavanda, café, noche o un color: \"#7d9f88\"
  mst estilo cuaderno      cómo se ven los documentos: maestro, académico, cuaderno o pizarra
  mst atajo m              Ctrl + Alt + M abrirá Maestro (mst atajo no lo quita)
  mst ajustes              cambia todo esto en la ventana
  mst actualizar           consulta GitHub sin instalar nada
  mst actualizar descargar ARCHIVO   descarga y verifica el paquete indicado
";

const MAX_INPUT: u64 = 16 << 20;

pub fn main() -> ExitCode {
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    if args.is_empty() {
        if stdin().is_terminal() && stdout().is_terminal() {
            return match tui::start() {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => fail(&format!("La interfaz de terminal falló: {e}")),
            };
        }
        let mut bytes = Vec::new();
        // Tope de 16 MiB: es una bandeja, no un procesador de archivos enormes.
        if !stdin().is_terminal() && stdin().take(MAX_INPUT + 1).read_to_end(&mut bytes).is_err() {
            return fail("No pude leer lo que me enviaste.");
        }
        if bytes.len() as u64 > MAX_INPUT {
            return fail("Lo que recibí pasa de 16 MiB.");
        }
        let Ok(text) = String::from_utf8(bytes) else { return fail("Lo que recibí no es texto UTF-8.") };
        let text = text.trim_start_matches('\u{feff}');
        return if text.trim().is_empty() { say(HELP) } else { act(&detect(text)) };
    }
    // Línea de estado de Claude Code: recibe JSON y nunca debe romperle la interfaz.
    // Detrás puede venir la línea de estado que ya había: manda la suya si dice algo.
    if args[0] == "estado-claude" && args.len() <= 2 {
        let mut json = String::new();
        let _ = stdin().take(1 << 20).read_to_string(&mut json);
        let ours = maestro_core::limits::claude_status_line(&json);
        let theirs = args.get(1).and_then(|p| claude::forward(p, &json));
        return theirs.or(ours).map_or(ExitCode::SUCCESS, |l| say(&l));
    }
    if let [verb @ ("conectar" | "desconectar"), "claude"] = args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        let (done, said) = match verb {
            "conectar" => {
                (claude::connect(), "Listo. La cuota llegará con la próxima respuesta de Claude Code en una terminal.")
            }
            _ => (claude::disconnect(), "Listo. La línea de estado de Claude Code quedó como estaba."),
        };
        return done.map_or_else(|e| fail(&e), |()| say(said));
    }
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["actualizar" | "update", "descargar", name] => {
            return maestro_core::update::download(name, &std::sync::atomic::AtomicBool::new(false))
                .map_or_else(|e| fail(&e), |s| say(&s));
        }
        ["actualizar" | "update", "descargar", ..] => {
            return fail("Consulta con mst actualizar y copia el nombre exacto del paquete.");
        }
        ["conectar", "youtube"] => {
            return ask_key()
                .and_then(|k| youtube::connect(&k))
                .map_or_else(|e| fail(&e), |()| say("Listo. Prueba con: mst youtube gatos --r"));
        }
        ["desconectar", "youtube"] => {
            return youtube::disconnect().map_or_else(|e| fail(&e), |()| say("Listo. Maestro ya no tiene tu clave."));
        }
        // Como argumento quedaría en el historial de la terminal.
        ["conectar", "youtube", ..] => {
            return fail("Escribe solo «mst conectar youtube»: la clave te la pido después.");
        }
        _ => {}
    }
    if let [verb, path] = &args[..]
        && verb == "comprobar"
    {
        let text = maestro_core::routines::read_text(Path::new(path));
        return text.and_then(|t| maestro_core::routines::validate(&t)).map_or_else(|e| fail(&e), |s| say(&s));
    }
    // Varios archivos a la vez, por ejemplo los que expande la shell.
    if args.len() > 1 && args.iter().all(|a| Path::new(a).is_file()) {
        let bad = args.iter().filter(|a| act(&detect(&format!("ver {a}"))) != ExitCode::SUCCESS).count();
        return if bad == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE };
    }
    act(&detect(&args.join(" ")))
}

fn act(t: &Thing) -> ExitCode {
    match (t, run(t)) {
        (Thing::Help, _) => say(HELP),
        (Thing::Color(r, g, b), Ok(s)) if stdout().is_terminal() => {
            say(&format!("\x1b[48;2;{r};{g};{b}m    \x1b[0m {s}"))
        }
        (_, Ok(s)) => say(&s),
        (_, Err(e)) => fail(&e),
    }
}

/// Pide la clave sin mostrarla. Por una tubería, la lee tal cual.
fn ask_key() -> Result<String, String> {
    if !stdin().is_terminal() {
        let mut key = String::new();
        return match stdin().take(1 << 10).read_to_string(&mut key) {
            Ok(_) => Ok(key),
            Err(_) => Err("No pude leer la clave.".into()),
        };
    }
    let _ = say(&format!(
        "Maestro necesita una clave gratuita de Google para elegir videos al azar.\n\n  1. Activa YouTube Data API v3: {}\n  2. En «Credenciales», crea una clave de API y limítala a esa API.\n\nPégala aquí y pulsa Enter. No se verá al escribirla; Esc cancela.",
        youtube::CONSOLE
    ));
    terminal::enable_raw_mode().map_err(|_| "Esta terminal no deja escribir la clave a escondidas.")?;
    let key = read_hidden();
    let _ = terminal::disable_raw_mode();
    key
}

fn read_hidden() -> Result<String, String> {
    let mut key = String::new();
    loop {
        let Event::Key(k) = event::read().map_err(|_| "No pude leer la clave.")? else { continue };
        if k.kind == KeyEventKind::Release {
            continue;
        }
        match k.code {
            KeyCode::Enter => return Ok(key),
            KeyCode::Esc => return Err("Cancelado. No cambié nada.".into()),
            KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => {
                return Err("Cancelado. No cambié nada.".into());
            }
            KeyCode::Char(c) if !k.modifiers.contains(KeyModifiers::CONTROL) => key.push(c),
            KeyCode::Backspace => {
                key.pop();
            }
            _ => {}
        }
    }
}

/// Sin `println!`: entraría en pánico si la tubería se cierra antes (`mst ... | head`).
fn say(s: &str) -> ExitCode {
    let _ = writeln!(stdout(), "{}", s.trim_end());
    ExitCode::SUCCESS
}

fn fail(s: &str) -> ExitCode {
    let _ = writeln!(std::io::stderr(), "{s}");
    ExitCode::FAILURE
}
