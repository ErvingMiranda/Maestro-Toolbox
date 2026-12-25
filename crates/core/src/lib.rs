//! El cerebro de Maestro: recibe cualquier cosa y decide qué es.
//! La CLI, la TUI y la ventana usan este mismo código.

pub mod academia;
pub mod calc;
pub mod limits;
pub mod markdown;
pub mod say;
pub mod store;
pub mod system;
pub mod tex;
pub mod when;

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub enum Thing {
    Empty,
    Help,
    Version,
    App,
    Doc(PathBuf),
    MissingDoc(String),
    /// Con `true`, tareas inventadas para probar sin cuenta.
    Tasks(bool),
    Attendance,
    Connect,
    Limits,
    Notes,
    Update,
    Theme(store::Theme),
    Number(String),
    Color(u8, u8, u8),
    Json(String),
    BadJson,
    Link(String),
    Formula(String),
    Note(String),
    /// Texto que no encaja en nada. Si se parece a un comando, lleva la sugerencia.
    Unknown(String, Option<&'static str>),
}

const DOC_EXT: &[&str] = &[
    "md", "markdown", "txt", "tex", "pdf", "html", "htm", "json", "csv", "log", "png", "jpg", "jpeg", "gif", "webp",
    "svg", "docx", "xlsx", "pptx",
];

const COMMANDS: &[&str] = &[
    "ver",
    "view",
    "nota",
    "notas",
    "tema",
    "tareas",
    "asistencia",
    "conectar",
    "limites",
    "app",
    "actualizar",
    "ayuda",
];

pub fn detect(raw: &str) -> Thing {
    let s = raw.trim();
    if s.is_empty() {
        return Thing::Empty;
    }
    let low = plain(s);
    let (verb, rest) = match s.split_once(char::is_whitespace) {
        Some((v, r)) => (plain(v), r.trim()),
        None => (low.clone(), ""),
    };

    match low.as_str() {
        "ayuda" | "help" | "--help" | "-h" | "/?" => return Thing::Help,
        "version" | "--version" | "-v" => return Thing::Version,
        "app" | "ventana" | "gui" => return Thing::App,
        "tareas" | "mis tareas" | "pendientes" | "entregas" | "academia" => return Thing::Tasks(false),
        "tareas demo" | "academia demo" => return Thing::Tasks(true),
        "asistencia" => return Thing::Attendance,
        "conectar" | "conectar moodle" => return Thing::Connect,
        "limites" | "limits" | "cuota" | "uso" => return Thing::Limits,
        "notas" | "mis notas" => return Thing::Notes,
        "actualizar" | "update" => return Thing::Update,
        "nota" | "note" => return Thing::Unknown(s.into(), Some("nota comprar pan")),
        "ver" | "view" | "abrir" | "open" => return Thing::Unknown(s.into(), Some("ver apuntes.md")),
        "tema" | "theme" => return Thing::Unknown(s.into(), Some("tema bosque")),
        _ => {}
    }
    // Tres palabras o más suelen ser una frase, no una orden: «ver si llueve mañana» es una nota.
    let sentence = s.split_whitespace().count() >= 3;
    if !rest.is_empty() {
        match verb.as_str() {
            "ver" | "view" | "abrir" | "open" if !sentence || has_doc_ext(rest) || is_local_file(rest) => {
                return doc(rest);
            }
            "nota" | "note" => return Thing::Note(rest.into()),
            "tema" | "theme" if !sentence => {
                if let Some(t) = store::Theme::parse(&plain(rest)) {
                    return Thing::Theme(t);
                }
                return Thing::Unknown(s.into(), Some("tema bosque"));
            }
            _ => {}
        }
    }

    if is_local_file(s) {
        return Thing::Doc(absolute(s));
    }
    if let Some((r, g, b)) = color(&low) {
        return Thing::Color(r, g, b);
    }
    if s.starts_with(['{', '[']) {
        return match serde_json::from_str::<serde_json::Value>(s) {
            Ok(v) => Thing::Json(serde_json::to_string_pretty(&v).unwrap_or_default()),
            Err(_) => Thing::BadJson,
        };
    }
    if (low.starts_with("https://") || low.starts_with("http://")) && !s.contains(char::is_whitespace) && s.len() > 8 {
        return Thing::Link(s.into());
    }
    if let Some(v) = calc::eval(s) {
        return Thing::Number(v);
    }
    if (!sentence || has_doc_ext(s))
        && let Some(c) = COMMANDS.iter().find(|c| close(&verb, c))
    {
        return Thing::Unknown(s.into(), Some(c));
    }
    if has_doc_ext(s) {
        return Thing::MissingDoc(s.into());
    }
    if is_formula(s) {
        return Thing::Formula(s.trim_matches('$').trim().into());
    }
    // Con una o dos palabras, mejor preguntar que guardar basura.
    if sentence {
        return Thing::Note(s.into());
    }
    Thing::Unknown(s.into(), None)
}

/// Lo que la interfaz muestra antes de actuar: título corto y contenido.
pub fn describe(t: &Thing) -> (&'static str, String) {
    match t {
        Thing::Empty => ("", String::new()),
        Thing::Help => ("Ayuda", "Dame un archivo, una cuenta, un color, JSON, un enlace o una nota.".into()),
        Thing::Version => ("Maestro", env!("CARGO_PKG_VERSION").into()),
        Thing::App => ("La ventana", "Abrir Maestro".into()),
        Thing::Doc(p) => ("Un documento", file_name(p)),
        Thing::MissingDoc(p) => ("No encuentro este archivo", p.clone()),
        Thing::Tasks(true) => ("Tareas de ejemplo", "Enter para verlas.".into()),
        Thing::Tasks(false) => ("Tus tareas", "Enter para consultar Moodle.".into()),
        Thing::Attendance => ("Tu asistencia", "Enter para consultar Moodle.".into()),
        Thing::Connect => ("Conectar Moodle", "Enter para iniciar sesión en la ventana.".into()),
        Thing::Limits => ("Límites de uso", "Enter para consultar Codex y Claude Code.".into()),
        Thing::Notes => ("Tus notas", "Enter para verlas.".into()),
        Thing::Update => ("Actualizar", "Enter para ver la última versión.".into()),
        Thing::Theme(t) => ("Un tema", t.name().into()),
        Thing::Number(v) => ("Una cuenta", v.clone()),
        Thing::Color(r, g, b) => ("Un color", format!("rgb({r}, {g}, {b})")),
        Thing::Json(j) => ("JSON válido", j.clone()),
        Thing::BadJson => ("Parece JSON, pero no se puede leer", "Revisa comas, comillas y llaves.".into()),
        Thing::Link(u) => ("Un enlace", u.clone()),
        Thing::Formula(f) => ("Una fórmula", f.clone()),
        Thing::Note(n) => ("Una nota", n.clone()),
        Thing::Unknown(s, None) => ("No sé qué es", format!("«{s}». Para guardarlo: nota {s}")),
        Thing::Unknown(s, Some(c)) => ("No sé qué es", format!("«{s}». ¿Querías decir «{c}»?")),
    }
}

pub const RELEASES: &str = "https://github.com/ErvingMiranda/Maestro-Toolbox/releases/latest";

/// Hace lo que corresponde y devuelve lo que hay que decir.
pub fn run(t: &Thing) -> Result<String, String> {
    match t {
        Thing::Doc(p) if !p.is_file() => run(&Thing::MissingDoc(p.to_string_lossy().into())),
        Thing::App => system::open_window(None).map(|_| "Abriendo Maestro".into()),
        Thing::Doc(p) => {
            if system::viewable(p) {
                system::open_window(Some(p.as_os_str()))?;
            } else {
                system::open_external_doc(p)?;
            }
            store::add_recent(p);
            Ok(format!("Abriendo {}", file_name(p)))
        }
        Thing::Link(u) => system::open_url(u).map(|_| format!("Abriendo {u}")),
        Thing::Theme(t) => store::set_theme(*t).map(|_| format!("Tema {}", t.name())),
        Thing::Note(n) => store::add_note(n).map(|_| format!("Nota guardada: {n}")),
        Thing::Empty
        | Thing::Help
        | Thing::Version
        | Thing::Number(_)
        | Thing::Color(..)
        | Thing::Json(_)
        | Thing::Formula(_) => Ok(describe(t).1),
        Thing::Tasks(true) => Ok(say::agenda(&academia::demo(), when::now())),
        Thing::Tasks(false) => academia::agenda().map(|a| say::agenda(&a, when::now())),
        Thing::Attendance => academia::attendance().map(|a| say::attendance(&a)),
        Thing::Connect => system::open_window(Some("--academia".as_ref())).map(|_| "Abriendo Academia".into()),
        Thing::Limits => Ok(say::limits(&limits::read(), when::now())),
        Thing::Notes => Ok(say::notes(&store::notes())),
        Thing::Update => {
            system::open_url(RELEASES).map(|_| format!("Tienes la {}. Abriendo {RELEASES}", env!("CARGO_PKG_VERSION")))
        }
        Thing::MissingDoc(_) | Thing::BadJson | Thing::Unknown(..) => {
            let (title, body) = describe(t);
            Err(format!("{title}: {body}"))
        }
    }
}

pub fn file_name(p: &Path) -> String {
    p.file_name().unwrap_or(p.as_os_str()).to_string_lossy().into_owned()
}

fn doc(s: &str) -> Thing {
    let s = s.trim_matches('"');
    if is_network(s) || is_local_file(s) { Thing::Doc(absolute(s)) } else { Thing::MissingDoc(s.into()) }
}

/// Se detecta mientras se escribe, y consultar un servidor ajeno en cada tecla filtraría
/// credenciales de Windows. `ver \\servidor\x` funciona: lo comprueba `run`, al pulsar Enter.
fn is_network(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() > 1 && matches!(b[0], b'/' | b'\\') && matches!(b[1], b'/' | b'\\')
}

fn is_local_file(s: &str) -> bool {
    !is_network(s) && Path::new(s).is_file()
}

fn absolute(s: &str) -> PathBuf {
    std::path::absolute(s).unwrap_or_else(|_| s.into())
}

fn has_doc_ext(s: &str) -> bool {
    Path::new(s).extension().and_then(|e| e.to_str()).is_some_and(|e| DOC_EXT.contains(&e.to_lowercase().as_str()))
}

/// Con `#` vale #abc o #aabbcc. Sin `#` (PowerShell lo toma por comentario) hacen falta
/// seis dígitos y al menos una letra, para no confundirlo con un número.
fn color(low: &str) -> Option<(u8, u8, u8)> {
    let h = low.strip_prefix('#');
    let hex = h.unwrap_or(low);
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let full = match (hex.len(), h.is_some()) {
        (3, true) => hex.chars().flat_map(|c| [c, c]).collect(),
        (6, true) => hex.to_string(),
        (6, false) if hex.bytes().any(|b| b.is_ascii_digit()) && hex.bytes().any(|b| b.is_ascii_alphabetic()) => {
            hex.to_string()
        }
        _ => return None,
    };
    let n = u32::from_str_radix(&full, 16).ok()?;
    Some(((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

fn is_formula(s: &str) -> bool {
    if s.len() > 2 && s.starts_with('$') && s.ends_with('$') {
        return true;
    }
    // Las rutas C:\notas y \\servidor\notas también llevan barras invertidas.
    let path = s.as_bytes().get(1) == Some(&b':') || s.starts_with("\\\\");
    !path && s.as_bytes().windows(2).any(|w| w[0] == b'\\' && w[1].is_ascii_alphabetic())
}

/// Minúsculas y sin tildes, para que «límites» y «limites» sean lo mismo.
fn plain(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' | 'ü' => 'u',
            c => c,
        })
        .collect()
}

fn close(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.len() < 3 || a.len() > b.len() + 2 {
        return false;
    }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut diag = row[0];
        row[0] = i;
        for j in 1..=b.len() {
            let next = (diag + usize::from(a[i - 1] != b[j - 1])).min(row[j] + 1).min(row[j - 1] + 1);
            diag = std::mem::replace(&mut row[j], next);
        }
    }
    row[b.len()] <= if b.len() > 4 { 2 } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconoce_cada_cosa() {
        assert_eq!(detect("  "), Thing::Empty);
        assert_eq!(detect("(18.5 + 17) / 2"), Thing::Number("17.75".into()));
        assert_eq!(detect("#fff"), Thing::Color(255, 255, 255));
        assert_eq!(detect("7d9f88"), Thing::Color(125, 159, 136));
        assert_eq!(detect("123456"), Thing::Number("123456".into()));
        assert_eq!(detect("24/12/2026"), Thing::Unknown("24/12/2026".into(), None));
        assert!(
            matches!(detect("[12345678901234567890123, 0.10]"), Thing::Json(j) if j.contains("12345678901234567890123") && j.contains("0.10"))
        );
        assert!(matches!(detect("nota"), Thing::Unknown(_, Some("nota comprar pan"))));
        // Con `ver` tampoco se consulta la red al escribir: el archivo se comprueba al actuar.
        assert!(matches!(detect(r"ver \\servidor.invalid\a\x.md"), Thing::Doc(_)));
        assert_eq!(detect("Límites"), Thing::Limits);
        assert_eq!(detect("mis tareas"), Thing::Tasks(false));
        assert_eq!(detect("tema atardecer"), Thing::Theme(store::Theme::Atardecer));
        assert_eq!(detect("https://a.com/x?y=1"), Thing::Link("https://a.com/x?y=1".into()));
        assert_eq!(detect("{\"b\":1,\"a\":2}"), Thing::Json("{\n  \"b\": 1,\n  \"a\": 2\n}".into()));
        assert_eq!(detect("{a"), Thing::BadJson);
        assert_eq!(detect("\\frac{1}{2}"), Thing::Formula("\\frac{1}{2}".into()));
        assert_eq!(detect("$x^2$"), Thing::Formula("x^2".into()));
        assert_eq!(detect("comprar pan mañana"), Thing::Note("comprar pan mañana".into()));
    }

    #[test]
    fn no_confunde_rutas_fechas_ni_erratas() {
        assert_eq!(detect("C:\\x\\tesis.pdf"), Thing::MissingDoc("C:\\x\\tesis.pdf".into()));
        assert_eq!(detect("2026-12-24"), Thing::Unknown("2026-12-24".into(), None));
        assert_eq!(detect("\\\\servidor\\c\\x.md"), Thing::MissingDoc("\\\\servidor\\c\\x.md".into()));
        assert_eq!(detect("tarea"), Thing::Unknown("tarea".into(), Some("tareas")));
        assert_eq!(detect("viw README.md"), Thing::Unknown("viw README.md".into(), Some("view")));
        assert_eq!(detect("limtes"), Thing::Unknown("limtes".into(), Some("limites")));
        for n in ["tarea de física para el lunes", "ver si llueve mañana", "tema de la exposición"] {
            assert_eq!(detect(n), Thing::Note(n.into()));
        }
        assert!(matches!(detect("javascript:alert(1)"), Thing::Unknown(..)));
    }

    #[test]
    fn un_archivo_que_existe_es_un_documento() {
        assert!(matches!(detect("Cargo.toml"), Thing::Doc(p) if p.is_absolute()));
        assert!(matches!(detect("ver Cargo.toml"), Thing::Doc(_)));
        assert!(matches!(detect("ver nada.md"), Thing::MissingDoc(_)));
    }
}
