//! El cerebro de Maestro: recibe cualquier cosa y decide qué es.
//! La CLI, la TUI y la ventana usan este mismo código.

pub mod academia;
mod action;
pub mod apps;
pub mod calc;
pub mod claude;
mod detect;
pub mod formats;
mod formula;
pub mod guide;
pub mod limits;
pub mod machine;
pub mod markdown;
pub mod media;
pub mod routines;
pub mod say;
pub mod search;
pub mod shortcut;
pub mod space;
pub mod store;
pub mod system;
pub mod tex;
pub mod update;
pub mod when;
pub mod youtube;

pub use action::{RELEASES, describe, run};
pub use detect::detect;
use detect::plain;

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
    Apps,
    /// Abrir una aplicación. Sin `id`, hay que buscarla al ejecutar.
    Launch(apps::App),
    /// Buscar algo en Spotify, YouTube Music o YouTube.
    Search(search::Site, String),
    /// Nunca conserva el texto que pueda acompañar a la orden.
    YoutubeKey,
    /// Con `--r`: un video al azar de lo que se busca.
    Random(search::Site, String),
    Machine,
    Routines,
    /// Ejecutar una rutina que ya existe.
    Routine {
        id: String,
        name: String,
    },
    /// Varias encajan con lo escrito, y elegir por su cuenta podría ejecutar la que no es. Identificador y nombre.
    WhichRoutine(Vec<(String, String)>),
    /// Qué ocupa una carpeta. Sin ruta, el disco del sistema.
    Space(Option<PathBuf>),
    Update,
    Theme(store::Theme),
    Style(store::Style),
    Settings,
    Shortcut(Shortcut),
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

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shortcut {
    Show,
    Set(char),
    Off,
}

pub fn file_name(p: &Path) -> String {
    p.file_name().unwrap_or(p.as_os_str()).to_string_lossy().into_owned()
}
