//! `maestro` y `mst` son el mismo programa.

mod tui;

use maestro_core::{Thing, detect, run};
use std::{
    io::{IsTerminal, Read, Write, stdin, stdout},
    path::Path,
    process::ExitCode,
};

const HELP: &str = "\
Dale a Maestro lo que sea y sabrá qué hacer. `maestro` y `mst` son lo mismo.

  mst                      abre la interfaz de terminal
  mst apuntes.md           muestra un documento; se actualiza al guardar
  mst \"(18.5+17)/2\"        calcula
  mst 7d9f88               convierte un color
  algo | mst               lee lo que le llega, por ejemplo JSON
  mst nota comprar pan     guarda una nota (mst notas las muestra)

  mst tareas               lo que tienes pendiente en Moodle
  mst asistencia           tus sesiones registradas
  mst conectar             inicia sesión en Moodle
  mst limites              cuánto te queda de Codex y Claude Code

  mst abrir spotify        abre una aplicación (mst apps las muestra todas)
  mst equipo               procesador, memoria, discos y qué programas pesan más
  mst espacio C:\\Users     qué ocupa una carpeta (sin ruta, el disco del sistema)

  mst app                  abre la ventana
  mst tema océano          bosque, atardecer, océano, lavanda, café, noche o un color: \"#7d9f88\"
  mst estilo cuaderno      cómo se ven los documentos: maestro, académico, cuaderno o pizarra
  mst atajo m              Ctrl + Alt + M abrirá Maestro (mst atajo no lo quita)
  mst ajustes              cambia todo esto en la ventana
  mst actualizar           busca la última versión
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
    if args == ["estado-claude"] {
        let mut json = String::new();
        let _ = stdin().take(1 << 20).read_to_string(&mut json);
        return maestro_core::limits::claude_status_line(&json).map_or(ExitCode::SUCCESS, |l| say(&l));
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

/// Sin `println!`: entraría en pánico si la tubería se cierra antes (`mst ... | head`).
fn say(s: &str) -> ExitCode {
    let _ = writeln!(stdout(), "{}", s.trim_end());
    ExitCode::SUCCESS
}

fn fail(s: &str) -> ExitCode {
    let _ = writeln!(std::io::stderr(), "{s}");
    ExitCode::FAILURE
}
