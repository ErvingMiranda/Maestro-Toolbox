//! Lo que acompaña a la bandeja: qué suena, la guía y las conexiones con Claude Code y YouTube.

use base64::{Engine, engine::general_purpose::STANDARD};
use maestro_core::{claude, guide, media, youtube};

#[tauri::command(async)]
pub fn playing() -> Option<media::Playing> {
    media::playing()
}

/// Aparte de `playing`: solo se pide al cambiar de canción.
#[tauri::command(async)]
pub fn playing_cover() -> Option<String> {
    media::cover().map(|(kind, bytes)| format!("data:{kind};base64,{}", STANDARD.encode(bytes)))
}

#[tauri::command]
pub fn guide_read() -> &'static [guide::Entry] {
    &guide::GUIDE
}

#[tauri::command(async)]
pub fn claude_link() -> claude::Link {
    claude::link()
}

#[tauri::command(async)]
pub fn claude_connect(on: bool) -> Result<(), String> {
    if on { claude::connect() } else { claude::disconnect() }
}

/// Dice si hay clave. La clave no vuelve nunca a la interfaz.
#[tauri::command(async)]
pub fn youtube_connected() -> Result<bool, String> {
    youtube::connected()
}

/// Sin clave, quita la que hubiera.
#[tauri::command(async)]
pub fn youtube_connect(key: Option<String>) -> Result<(), String> {
    key.map_or_else(youtube::disconnect, |k| youtube::connect(&k))
}
