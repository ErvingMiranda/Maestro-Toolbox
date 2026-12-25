//! Los comandos de Apps. La página manda un identificador y solo vale si está en la lista guardada.

use maestro_core::apps::{self, App};
use serde::Serialize;
use tauri::ipc::Response;

#[derive(Serialize)]
pub struct Shelf {
    all: Vec<App>,
    favorites: Vec<App>,
}

/// Lo guardado llega al momento; `fresh` vuelve a preguntar a Windows.
#[tauri::command(async)]
pub fn apps(fresh: bool) -> Result<Shelf, String> {
    let all = if fresh { apps::refresh()? } else { apps::known() };
    Ok(Shelf { all, favorites: apps::favorites() })
}

fn find(id: &str) -> Result<App, String> {
    apps::known().into_iter().find(|a| a.id == id).ok_or_else(|| "Esa aplicación ya no está instalada.".into())
}

#[tauri::command(async)]
pub fn app_open(id: String) -> Result<String, String> {
    apps::open(&find(&id)?)
}

#[tauri::command]
pub fn app_favorite(id: String) -> Result<bool, String> {
    apps::toggle_favorite(&id)
}

/// Los puntos del icono en RGBA, o nada si no tiene.
#[tauri::command(async)]
pub fn app_icon(id: String, side: u32) -> Response {
    let icon = find(&id).ok().and_then(|a| apps::icon(&a.id, side));
    Response::new(icon.unwrap_or_default())
}
