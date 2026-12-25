//! Los comandos de Academia. Aquí se eligen archivos y carpetas; la página nunca lo decide.

use maestro_core::academia;
use tauri::WebviewWindow;
use tauri_plugin_dialog::DialogExt;

#[tauri::command]
pub fn session() -> Option<academia::Session> {
    academia::session()
}

#[tauri::command(async)]
pub fn login(site: String, account: String, password: String, remember: bool) -> Result<academia::Session, String> {
    academia::login(&site, &account, &password, remember)
}

#[tauri::command(async)]
pub fn forget() -> Result<(), String> {
    academia::forget()
}

#[tauri::command(async)]
pub fn agenda(demo: bool) -> Result<academia::Agenda, String> {
    if demo { Ok(academia::demo()) } else { academia::agenda() }
}

#[tauri::command(async)]
pub fn attendance() -> Result<Vec<academia::Attendance>, String> {
    academia::attendance()
}

#[tauri::command(async)]
pub fn detail(course: u64, task: u64) -> Result<academia::Detail, String> {
    academia::detail(course, task)
}

/// La carpeta se elige aquí y no en la vista: la página nunca decide dónde se escribe.
#[tauri::command(async)]
pub fn download(window: WebviewWindow, course: u64, task: u64, file: String) -> Result<Option<String>, String> {
    let Some(dir) = window.dialog().file().set_parent(&window).blocking_pick_folder() else { return Ok(None) };
    let dir = dir.into_path().map_err(|e| e.to_string())?;
    academia::download(course, task, &file, &dir).map(|p| Some(p.to_string_lossy().into()))
}

#[tauri::command(async)]
pub fn plan(window: WebviewWindow, course: u64, task: u64, upload: bool) -> Result<Option<academia::Plan>, String> {
    if !upload {
        return academia::plan(course, task, None).map(Some);
    }
    let Some(file) = window.dialog().file().set_parent(&window).blocking_pick_file() else { return Ok(None) };
    let file = file.into_path().map_err(|e| e.to_string())?;
    academia::plan(course, task, Some(&file)).map(Some)
}

#[tauri::command(async)]
pub fn confirm(plan: String) -> Result<academia::Detail, String> {
    academia::confirm(&plan)
}
