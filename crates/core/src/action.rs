//! Qué se muestra de cada cosa y qué se hace con ella.

use crate::{
    Shortcut, Thing, academia, apps, file_name, limits, machine, routines, say, search, shortcut, space, store, system,
    when,
};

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
        Thing::Limits => ("Límites de uso", "Enter para ver cuánto te queda de tus agentes.".into()),
        Thing::Notes => ("Tus notas", "Enter para verlas.".into()),
        Thing::Apps => ("Tus aplicaciones", "Enter para verlas.".into()),
        Thing::Launch(a) => ("Una aplicación", a.name.clone()),
        Thing::YoutubeKey => (
            "Clave de YouTube",
            "Usa Ajustes o escribe mst conectar youtube en la terminal. Pega la clave solo cuando se te pida.".into(),
        ),
        Thing::Search(site, q) => ("Una búsqueda", format!("«{q}» en {}", site.name())),
        Thing::Random(search::Site::Spotify, _) => {
            ("En Spotify no puedo elegir al azar", "Quita --r y te abro la búsqueda, o prueba con ytmusic.".into())
        }
        Thing::Random(site, q) => ("Un video al azar", format!("«{q}» en {}", site.name())),
        Thing::Machine => ("Tu equipo", "Enter para ver procesador, memoria y discos.".into()),
        Thing::Routines => ("Tus rutinas", "Enter para verlas.".into()),
        Thing::Routine { name, .. } => ("Una rutina", name.clone()),
        Thing::WhichRoutine(list) => ("Varias rutinas encajan", say::which(list)),
        Thing::Space(None) => ("Espacio en disco", "Enter para medir qué lo ocupa.".into()),
        Thing::Space(Some(p)) => ("Una carpeta", format!("Enter para medir qué ocupa {}", p.display())),
        Thing::Update => ("Actualizar", "Enter para ver la última versión.".into()),
        Thing::Theme(t) => ("Un tema", t.name()),
        Thing::Style(s) => ("Un estilo de lectura", s.name().into()),
        Thing::Settings => ("Ajustes", "Enter para cambiar el tema, el estilo o el atajo.".into()),
        Thing::Shortcut(Shortcut::Show) => ("El atajo de teclado", "Enter para ver cuál es.".into()),
        Thing::Shortcut(Shortcut::Set(k)) => ("El atajo de teclado", shortcut::name(*k)),
        Thing::Shortcut(Shortcut::Off) => ("El atajo de teclado", "Enter para quitarlo.".into()),
        Thing::Number(v) => ("Una cuenta", v.clone()),
        Thing::Color(r, g, b) => ("Un color", format!("rgb({r}, {g}, {b})")),
        Thing::Json(j) => ("JSON válido", j.clone()),
        Thing::BadJson => ("Parece JSON, pero no se puede leer", "Revisa comas, comillas y llaves.".into()),
        Thing::Link(u) => ("Un enlace", u.clone()),
        Thing::Formula(f) => ("Una fórmula, en LaTeX", f.clone()),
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
        Thing::Style(s) => store::set_style(*s).map(|_| format!("Los documentos se verán en estilo {}.", s.name())),
        Thing::Settings => system::open_window(Some("--ajustes".as_ref())).map(|_| "Abriendo Ajustes".into()),
        Thing::Shortcut(Shortcut::Show) => Ok(match shortcut::get() {
            Some(k) => format!("{} abre Maestro.", shortcut::name(k)),
            None => "No hay atajo. Para ponerlo: mst atajo m".into(),
        }),
        Thing::Shortcut(Shortcut::Set(k)) => {
            shortcut::set(Some(*k)).map(|_| format!("{} abrirá Maestro.", shortcut::name(*k)))
        }
        Thing::Shortcut(Shortcut::Off) => shortcut::set(None).map(|_| "Atajo quitado.".into()),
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
        Thing::Apps => {
            let all = apps::refresh()?;
            Ok(say::apps(&apps::favorites(), &all))
        }
        Thing::Routines => Ok(say::routines(&routines::all(), &routines::history(), when::now())),
        Thing::Routine { id, name } => {
            system::open_window(Some(format!("--rutina={id}").as_ref())).map(|_| format!("Ejecutando {name}"))
        }
        Thing::Launch(a) => apps::open(a),
        Thing::Search(site, q) => search::open(*site, q),
        Thing::Random(site, q) if *site != search::Site::Spotify => search::open_random(*site, q),
        Thing::Machine => machine::read().map(|m| say::machine(&m)),
        Thing::Space(p) => {
            let root = p.clone().unwrap_or_else(space::default_root);
            let scan = space::Scan::new(&root, &space::Progress::default())?;
            Ok(scan.folder(&root).map(|f| say::folder(&f)).unwrap_or_default())
        }
        Thing::Update => {
            system::open_url(RELEASES).map(|_| format!("Tienes la {}. Abriendo {RELEASES}", env!("CARGO_PKG_VERSION")))
        }
        Thing::MissingDoc(_)
        | Thing::BadJson
        | Thing::Unknown(..)
        | Thing::WhichRoutine(_)
        | Thing::Random(..)
        | Thing::YoutubeKey => {
            let (title, body) = describe(t);
            Err(format!("{title}: {body}"))
        }
    }
}
