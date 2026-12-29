//! Respuestas largas como texto, iguales en la terminal y en la TUI.

use crate::{
    academia::{Agenda, Attendance, State, Task},
    apps::App,
    limits::Report,
    machine::Machine,
    routines::{RunView, Saved, State as RunState},
    space::Folder,
    when,
};

pub fn agenda(a: &Agenda, now: i64) -> String {
    let open = |t: &&Task| matches!(t.state, State::Pending | State::Draft);
    let late = |t: &Task| t.due.is_some_and(|d| d < now);
    let (old, next): (Vec<&Task>, Vec<&Task>) = a.tasks.iter().filter(open).partition(|t| late(t));
    let mut out = Vec::new();
    if a.demo {
        out.push("Tareas de ejemplo. Con tu cuenta: mst conectar".to_string());
    }
    if next.is_empty() {
        out.push(if a.warning.is_none() { "No tienes tareas pendientes." } else { "No veo tareas pendientes." }.into());
    }
    out.extend(rows(&next, now));
    if !old.is_empty() {
        out.push(String::new());
        out.push("Vencidas sin entregar".into());
        out.extend(rows(&old, now));
    }
    if let Some(w) = &a.warning {
        out.push(String::new());
        out.push(w.clone());
    }
    out.join("\n")
}

fn rows(tasks: &[&Task], now: i64) -> Vec<String> {
    let due: Vec<String> = tasks.iter().map(|t| t.due.map_or("sin fecha".into(), |d| when::due(d, now))).collect();
    let width = due.iter().map(|d| d.chars().count()).max().unwrap_or(0);
    let draft = |t: &Task| {
        if t.state == State::Draft { " (borrador sin enviar)" } else { "" }
    };
    tasks.iter().zip(&due).map(|(t, d)| format!("{d:<width$}  {}, {}{}", t.name, t.course, draft(t))).collect()
}

pub fn attendance(list: &[Attendance]) -> String {
    if list.is_empty() {
        return "Moodle no ofrece la asistencia de tus cursos en esta conexión.".into();
    }
    let line = |a: &Attendance| match a.sessions {
        Some((done, total)) if a.percent.is_some() => {
            let percent = a.percent.unwrap_or(0);
            format!(
                "{} {percent}% de asistencia, {done} de {total} sesiones registradas. {}, {}",
                bar(percent.into(), 100),
                a.course,
                a.name
            )
        }
        Some((done, total)) => format!("{}, {}: {done} de {total} sesiones registradas", a.course, a.name),
        None => format!("{}, {}: consúltala en Moodle", a.course, a.name),
    };
    let mut out: Vec<String> = list.iter().map(line).collect();
    if list.iter().any(|a| a.percent == Some(0)) {
        out.push("Donde pone 0%, Moodle no te suma asistencia. Revisa el detalle: quizá no se puntúa.".into());
    }
    out.push("Las faltas por fecha solo se ven en Moodle.".into());
    out.join("\n")
}

pub fn limits(reports: &[Report], now: i64) -> String {
    if reports.is_empty() {
        return "No encuentro ningún agente en este equipo. Conozco Codex, Claude Code, Antigravity, Copilot, Grok Build, Cursor y Gemini CLI.".into();
    }
    let mut out = Vec::new();
    for r in reports {
        out.push(r.name.to_string());
        match &r.windows {
            Err(e) => out.extend(e.lines().map(|l| format!("  {l}"))),
            Ok(windows) => {
                let wide = windows.iter().map(|w| w.label.chars().count()).max().unwrap_or(0).max(8);
                for w in windows {
                    let reset = w.resets.map_or(String::new(), |t| match when::span(t - now).as_str() {
                        "ahora" => ", se renueva ahora".into(),
                        s => format!(", se renueva en {s}"),
                    });
                    out.push(format!(
                        "  {:<wide$} {} {}% libre{reset}",
                        w.label,
                        bar(w.left.div_ceil(10).into(), 10),
                        w.left
                    ));
                }
                if let Some(m) = r.measured {
                    out.push(format!("  Medido {}", when::due(m, now)));
                }
            }
        }
    }
    out.join("\n")
}

/// Como lo dice Windows: 1 GB son 1024 MB.
pub fn size(bytes: u64) -> String {
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut n = bytes as f64;
    let mut i = 0;
    while n >= 1023.5 && i + 1 < units.len() {
        n /= 1024.0;
        i += 1;
    }
    let digits = usize::from(i > 1 && n < 99.95);
    format!("{n:.digits$} {}", units[i]).replace('.', ",")
}

fn bar(part: u64, total: u64) -> String {
    let filled = (part * 10).checked_div(total).unwrap_or(0).min(10) as usize;
    "█".repeat(filled) + &"░".repeat(10 - filled)
}

pub fn apps(favorites: &[App], all: &[App]) -> String {
    let names = |list: &[App]| list.iter().map(|a| format!("  {}", a.name)).collect::<Vec<_>>().join("\n");
    let mut out = String::new();
    if !favorites.is_empty() {
        out = format!("Favoritas\n{}\n\n", names(favorites));
    }
    out + &format!("Todas\n{}\n\nPara abrir una: mst abrir nombre", names(all))
}

pub fn routines(list: &[Saved], past: &[RunView], now: i64) -> String {
    if list.is_empty() {
        return "Todavía no tienes rutinas. Crea la primera en la sección Rutinas de la ventana: mst app".into();
    }
    let plain = |s: &Saved| s.routine.as_ref().map(|r| crate::plain(&r.name));
    // Con dos que se llaman igual, el nombre no basta para ejecutar una.
    let name = |s: &Saved| match &s.routine {
        Some(r) if list.iter().filter(|o| plain(o) == plain(s)).count() > 1 => format!("{} (id:{})", r.name, s.id),
        Some(r) => r.name.clone(),
        None => s.id.clone(),
    };
    let wide = list.iter().map(|s| name(s).chars().count()).max().unwrap_or(0);
    let row = |s: &Saved| {
        let star = if s.memory.favorite { "★" } else { " " };
        let last = past.iter().find(|v| v.routine == s.id).map(|v| {
            let how = match v.state {
                RunState::Done => "terminó bien",
                RunState::Unfinished => "terminó, pero quedó algo por recoger",
                RunState::Failed => "falló",
                RunState::Interrupted => "se interrumpió",
                _ => "se detuvo",
            };
            // Si terminó a medias ya se dice: de las demás, también importa.
            let left = if v.can_clean && v.state != RunState::Unfinished { " · queda algo por recoger" } else { "" };
            format!("{how} {}{left}", when::due(v.started, now))
        });
        let what = if s.error.is_some() { "no se puede leer".into() } else { last.unwrap_or("sin estrenar".into()) };
        format!("{star} {:<wide$}  {what}", name(s))
    };
    let rows: Vec<String> = list.iter().map(row).collect();
    format!("{}\n\nPara ejecutar una: mst rutina nombre", rows.join("\n"))
}

/// Cómo nombrar justo una cuando lo escrito encaja con varias.
pub fn which(list: &[(String, String)]) -> String {
    let rows: Vec<String> = list.iter().map(|(id, name)| format!("  rutina id:{id}  ({name})")).collect();
    format!("Escribe cuál quieres:\n{}", rows.join("\n"))
}

pub fn machine(m: &Machine) -> String {
    let row = |name: &str, used, total| format!("{name:<11} {} {} de {}", bar(used, total), size(used), size(total));
    let mut out = vec![
        format!("{:<11} {} {:.0}% de {} núcleos", "Procesador", bar(m.cpu.round() as u64, 100), m.cpu, m.cores),
        row("Memoria", m.memory.used, m.memory.total),
    ];
    out.extend(m.disks.iter().map(|d| row(&format!("Disco {}", d.path.display()), d.usage.used, d.usage.total)));
    out.push(format!("Encendido desde hace {}", when::span(m.uptime as i64)));
    out.push(String::new());
    out.push("Lo que más memoria usa".into());
    out.extend(m.apps.iter().map(|a| format!("  {:>8}  {}", size(a.memory), a.name)));
    out.join("\n")
}

pub fn folder(f: &Folder) -> String {
    let mut out = vec![
        format!("{}: {} en {} archivo{}", f.path.display(), size(f.size), f.files, if f.files == 1 { "" } else { "s" }),
        String::new(),
    ];
    let row = |name: &str, bytes| format!("  {:>8}  {}  {name}", size(bytes), bar(bytes, f.size));
    out.extend(
        f.items.iter().take(15).map(|i| row(&if i.dir { format!("{}/", i.name) } else { i.name.clone() }, i.size)),
    );
    let rest: u64 = f.items.iter().skip(15).map(|i| i.size).sum();
    if rest > 0 {
        out.push(row("todo lo demás", rest));
    }
    if f.denied > 0 {
        out.push(String::new());
        out.push(format!("Hay {} carpetas del sistema que no se dejan leer.", f.denied));
    }
    out.join("\n")
}

#[test]
fn dice_los_tamanos_como_windows() {
    let said: Vec<String> = [0, 999, 2048, 1 << 20, 5_600_000_000, 1 << 40].into_iter().map(size).collect();
    assert_eq!(said, ["0 B", "999 B", "2 KB", "1,0 MB", "5,2 GB", "1,0 TB"]);
    assert_eq!((bar(5, 10), bar(0, 0)), ("█████░░░░░".into(), "░░░░░░░░░░".into()));
}

pub fn notes(list: &[String]) -> String {
    if list.is_empty() { "Todavía no tienes notas. Prueba: mst nota comprar pan".into() } else { list.join("\n") }
}

#[test]
fn un_cero_de_asistencia_se_explica() {
    let of = |percent| {
        attendance(&[Attendance {
            course: "Redes".into(),
            name: "Asistencia".into(),
            sessions: Some((8, 10)),
            percent,
            url: None,
        }])
    };
    assert!(of(Some(0)).contains("quizá no se puntúa"));
    assert!(!of(Some(90)).contains("puntúa") && !of(None).contains("puntúa"));
}

#[test]
fn la_agenda_separa_lo_vencido() {
    let task =
        |name: &str, due, state| Task { id: 1, course_id: 1, course: "Redes".into(), name: name.into(), due, state };
    let now = when::now();
    let a = Agenda {
        tasks: vec![
            task("vieja", Some(now - 9 * 86400), State::Pending),
            task("hecha", Some(now + 60), State::Submitted),
            task("próxima", Some(now + 86400), State::Draft),
            task("libre", None, State::Pending),
        ],
        warning: Some("A medias".into()),
        demo: false,
    };
    let s = agenda(&a, now);
    let at = |x: &str| s.find(x).unwrap_or(usize::MAX);
    assert!(at("próxima") < at("libre") && at("libre") < at("Vencidas") && at("Vencidas") < at("vieja"), "{s}");
    assert!(!s.contains("hecha") && s.contains("borrador") && s.ends_with("A medias"), "{s}");
    let w = crate::limits::Window { label: "5 horas".into(), left: 41, resets: Some(now + 3600) };
    let r = limits(&[Report { name: "Codex", windows: Ok(vec![w]), measured: None }], now);
    assert_eq!(r, "Codex\n  5 horas  █████░░░░░ 41% libre, se renueva en 1 h");
}
