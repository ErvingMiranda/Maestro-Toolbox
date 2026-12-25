//! Respuestas largas como texto, iguales en la terminal y en la TUI.

use crate::{
    academia::{Agenda, Attendance, State, Task},
    limits::Report,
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
        Some((done, total)) => format!("{}, {}: {done} de {total} sesiones registradas", a.course, a.name),
        None => format!("{}, {}: consúltala en Moodle", a.course, a.name),
    };
    let mut out: Vec<String> = list.iter().map(line).collect();
    out.push("Las faltas por fecha solo se ven en Moodle.".into());
    out.join("\n")
}

pub fn limits(reports: &[Report], now: i64) -> String {
    let mut out = Vec::new();
    for r in reports {
        out.push(r.name.to_string());
        match &r.windows {
            Err(e) => out.extend(e.lines().map(|l| format!("  {l}"))),
            Ok(windows) => {
                for w in windows {
                    let filled = usize::from(w.left.min(100)).div_ceil(10);
                    let bar = "█".repeat(filled) + &"░".repeat(10 - filled);
                    let reset = w.resets.map_or(String::new(), |t| match when::span(t - now).as_str() {
                        "ahora" => ", se renueva ahora".into(),
                        s => format!(", se renueva en {s}"),
                    });
                    out.push(format!("  {:<8} {bar} {}% libre{reset}", w.label, w.left));
                }
                if let Some(m) = r.measured {
                    out.push(format!("  Medido {}", when::due(m, now)));
                }
            }
        }
    }
    out.join("\n")
}

pub fn notes(list: &[String]) -> String {
    if list.is_empty() { "Todavía no tienes notas. Prueba: mst nota comprar pan".into() } else { list.join("\n") }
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
