//! Lo que acompaña a la bandeja: qué suena, la guía y la conexión con Claude Code.

use base64::{Engine, engine::general_purpose::STANDARD};
use maestro_core::{claude, guide, media};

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
