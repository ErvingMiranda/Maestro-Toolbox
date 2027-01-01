//! Decide qué es lo que llega. Se ejecuta con cada tecla: rápido, sin red y sin efectos.

use crate::{Shortcut, Thing, apps, calc, formula, routines, search, shortcut, store};
use std::path::{Path, PathBuf};

const DOC_EXT: &[&str] = &[
    "md", "markdown", "txt", "tex", "pdf", "html", "htm", "json", "csv", "ipynb", "log", "png", "jpg", "jpeg", "gif",
    "webp", "svg", "docx", "xlsx", "pptx",
];

const COMMANDS: &[&str] = &[
    "ver",
    "view",
    "nota",
    "notas",
    "formula",
    "tema",
    "estilo",
    "tareas",
    "asistencia",
    "conectar",
    "limites",
    "apps",
    "abrir",
    "spotify",
    "ytmusic",
    "youtube",
    "rutinas",
    "rutina",
    "ejecutar",
    "equipo",
    "espacio",
    "ajustes",
    "atajo",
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

    // Una orden pegada en la bandeja o por una tubería puede incluir la clave.
    let mut words = low.split_whitespace().peekable();
    if matches!(words.peek().copied(), Some("mst" | "maestro")) {
        words.next();
    }
    if matches!(words.next(), Some("conectar" | "desconectar")) && words.next() == Some("youtube") {
        return Thing::YoutubeKey;
    }

    match low.as_str() {
        "ayuda" | "help" | "--help" | "-h" | "/?" => return Thing::Help,
        "version" | "--version" | "-v" => return Thing::Version,
        "app" | "ventana" | "gui" => return Thing::App,
        "tareas" | "mis tareas" | "pendientes" | "entregas" | "academia" => return Thing::Tasks(false),
        "tareas demo" | "academia demo" => return Thing::Tasks(true),
        "asistencia" => return Thing::Attendance,
        "conectar" | "conectar moodle" => return Thing::Connect,
        "limites" | "limits" | "cuota" | "uso" => return Thing::Limits,
        "equipo" | "sistema" | "pc" | "ram" | "cpu" | "memoria" | "procesador" => return Thing::Machine,
        "espacio" | "disco" | "almacenamiento" => return Thing::Space(None),
        "ajustes" | "configuracion" | "temas" => return Thing::Settings,
        "atajo" => return Thing::Shortcut(Shortcut::Show),
        "atajo no" | "atajo quitar" => return Thing::Shortcut(Shortcut::Off),
        "rutinas" | "mis rutinas" => return Thing::Routines,
        "rutina" | "ejecutar" => return Thing::Unknown(s.into(), Some("rutinas")),
        "apps" | "aplicaciones" | "favoritas" => return Thing::Apps,
        "notas" | "mis notas" => return Thing::Notes,
        "actualizar" | "update" => return Thing::Update,
        "nota" | "note" => return Thing::Unknown(s.into(), Some("nota comprar pan")),
        "ver" | "view" | "abrir" | "open" => return Thing::Unknown(s.into(), Some("ver apuntes.md")),
        "formula" => return Thing::Unknown(s.into(), Some("formula sqrt(x)/2")),
        "estilo" => return Thing::Unknown(s.into(), Some("estilo cuaderno")),
        "tema" | "theme" => return Thing::Unknown(s.into(), Some("tema bosque")),
        _ => {}
    }
    // Tres palabras o más suelen ser una frase, no una orden: «ver si llueve mañana» es una nota.
    let sentence = s.split_whitespace().count() >= 3;
    if !rest.is_empty() {
        // Una rutina o una aplicación con ese nombre exacto, como «YouTube Music», va antes que la búsqueda.
        if let Some(site) = search::Site::parse(&verb)
            && routines::exact(s).is_empty()
            && apps::exact(s).is_none()
        {
            let is_flag = |w: &&str| w.eq_ignore_ascii_case("--r");
            if !rest.split_whitespace().any(|w| is_flag(&w)) {
                return Thing::Search(site, rest.into());
            }
            let words: Vec<&str> = rest.split_whitespace().filter(|w| !is_flag(w)).collect();
            if words.is_empty() {
                let example = match site {
                    search::Site::Spotify => "spotify las mañanitas",
                    search::Site::YtMusic => "ytmusic las mañanitas --r",
                    search::Site::Youtube => "youtube gatos --r",
                };
                return Thing::Unknown(s.into(), Some(example));
            }
            return Thing::Random(site, words.join(" "));
        }
        match verb.as_str() {
            "abrir" | "open" | "lanzar" if !has_doc_ext(rest) && !is_local_file(rest) && is_app(rest, sentence) => {
                let new = || apps::App { id: String::new(), name: rest.into() };
                return Thing::Launch(apps::best(rest, apps::known()).unwrap_or_else(new));
            }
            "rutina" | "ejecutar" => match routine(routines::matching(rest)) {
                Some(t) => return t,
                None if !sentence => return Thing::Unknown(s.into(), Some("rutinas")),
                None => {}
            },
            "ver" | "view" | "abrir" | "open" if !sentence || has_doc_ext(rest) || is_local_file(rest) => {
                return doc(rest);
            }
            "nota" | "note" => return Thing::Note(rest.into()),
            "formula" if formula(rest, true).is_some() => return formula(rest, true).unwrap_or(Thing::Empty),
            "espacio" | "disco" if is_local_dir(rest) => return Thing::Space(Some(absolute(rest.trim_matches('"')))),
            "atajo" if shortcut::parse(rest).is_some() => {
                return shortcut::parse(rest).map(Shortcut::Set).map_or(Thing::Empty, Thing::Shortcut);
            }
            "atajo" if !sentence => return Thing::Unknown(s.into(), Some("atajo m")),
            "estilo" if !sentence => {
                return store::Style::parse(rest)
                    .map_or(Thing::Unknown(s.into(), Some("estilo cuaderno")), Thing::Style);
            }
            "tema" | "theme" if !sentence => {
                if let Some(t) = store::Theme::parse(rest) {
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
    if is_local_dir(s) {
        return Thing::Space(Some(absolute(s.trim_matches('"'))));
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
    if let Some(t) = routine(routines::exact(s)) {
        return t;
    }
    if let Some(a) = apps::exact(s) {
        return Thing::Launch(a);
    }
    match low.as_str() {
        "spotify" => return Thing::Unknown(s.into(), Some("spotify las mañanitas")),
        "ytmusic" => return Thing::Unknown(s.into(), Some("ytmusic las mañanitas")),
        "youtube" => return Thing::Unknown(s.into(), Some("youtube gatos")),
        _ => {}
    }
    if !has_doc_ext(s)
        && let Some(f) = formula(s, false)
    {
        return f;
    }
    if (!sentence || has_doc_ext(s))
        && let Some(c) = COMMANDS.iter().find(|c| close(&verb, c))
    {
        return Thing::Unknown(s.into(), Some(c));
    }
    if has_doc_ext(s) {
        return Thing::MissingDoc(s.into());
    }
    // Con una o dos palabras, mejor preguntar que guardar basura.
    if sentence {
        return Thing::Note(s.into());
    }
    Thing::Unknown(s.into(), None)
}

fn routine(mut list: Vec<(String, String)>) -> Option<Thing> {
    if list.len() > 1 {
        return Some(Thing::WhichRoutine(list));
    }
    list.pop().map(|(id, name)| Thing::Routine { id, name })
}

/// Una palabra o dos bastan para buscarla luego; una frase entera solo vale si ya se conoce.
fn is_app(name: &str, sentence: bool) -> bool {
    let path = name.contains(['/', '\\', '.', '"']);
    apps::AVAILABLE && !path && (!sentence || apps::best(name, apps::known()).is_some())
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

fn is_local_dir(s: &str) -> bool {
    let s = s.trim_matches('"');
    !is_network(s) && Path::new(s).is_dir()
}

fn absolute(s: &str) -> PathBuf {
    std::path::absolute(s).unwrap_or_else(|_| s.into())
}

fn has_doc_ext(s: &str) -> bool {
    Path::new(s).extension().and_then(|e| e.to_str()).is_some_and(|e| DOC_EXT.contains(&e.to_lowercase().as_str()))
}

/// Con `#` vale #abc o #aabbcc. Sin `#` (PowerShell lo toma por comentario) hacen falta
/// seis dígitos y al menos una letra, para no confundirlo con un número.
pub(crate) fn color(low: &str) -> Option<(u8, u8, u8)> {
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

/// En LaTeX o como en el cuaderno. Con `sure`, la persona ya dijo que es una fórmula.
fn formula(s: &str, sure: bool) -> Option<Thing> {
    if is_latex(s) {
        return Some(Thing::Formula(s.trim_matches('$').trim().into()));
    }
    Some(match formula::read(s, sure)? {
        formula::Math::Value(v) => Thing::Number(v),
        formula::Math::Tex(t) => Thing::Formula(t),
    })
}

fn is_latex(s: &str) -> bool {
    if s.len() > 2 && s.starts_with('$') && s.ends_with('$') {
        return true;
    }
    // Las rutas C:\notas y \\servidor\notas también llevan barras invertidas.
    let path = s.as_bytes().get(1) == Some(&b':') || s.starts_with("\\\\");
    !path && s.as_bytes().windows(2).any(|w| w[0] == b'\\' && w[1].is_ascii_alphabetic())
}

/// Minúsculas y sin tildes, para que «límites» y «limites» sean lo mismo.
pub(crate) fn plain(s: &str) -> String {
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
        assert_eq!(detect("x^2/3"), Thing::Formula(r"\frac{x^{2}}{3}".into()));
        assert_eq!(detect("sqrt(16)"), Thing::Number("4".into()));
        assert_eq!(detect("fórmula F = ma"), Thing::Formula("F = m a".into()));
        assert!(matches!(detect("formula 1 este domingo"), Thing::Note(_)));
        assert!(matches!(detect("formula"), Thing::Unknown(_, Some(_))));
        assert!(matches!(detect("PIN = 1234"), Thing::Note(_)));
        assert!(matches!(detect(r"\notas\apuntes.md"), Thing::MissingDoc(_)));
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
        assert!(matches!(detect("src"), Thing::Space(Some(p)) if p.is_absolute()));
        assert!(matches!(detect("espacio src"), Thing::Space(Some(_))));
        assert_eq!(detect("disco"), Thing::Space(None));
        assert_eq!(detect("RAM"), Thing::Machine);
        assert_eq!(detect("aplicaciones"), Thing::Apps);
        assert_eq!(detect("mis rutinas"), Thing::Routines);
        assert_eq!(detect("rutina zzqx"), Thing::Unknown("rutina zzqx".into(), Some("rutinas")));
        assert!(matches!(detect("rutina de ejercicios para el lunes"), Thing::Note(_)));
        assert_eq!(detect("atajo k"), Thing::Shortcut(Shortcut::Set('K')));
        assert_eq!(detect("estilo académico"), Thing::Style(store::Style::Academico));
        assert_eq!(detect("atajo q"), Thing::Unknown("atajo q".into(), Some("atajo m")));
        assert_eq!(detect("atajo no"), Thing::Shortcut(Shortcut::Off));
        assert!(matches!(detect("tema océano"), Thing::Theme(_)) && matches!(detect("tema #7d9f88"), Thing::Theme(_)));
        assert!(!matches!(detect("abrir apuntes.md"), Thing::Launch(_)));
        assert!(!matches!(detect(r"abrir C:\nada\x"), Thing::Launch(_)));
        assert_eq!(matches!(detect("abrir zzqx"), Thing::Launch(a) if a.id.is_empty()), cfg!(windows));
    }
}
