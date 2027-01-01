//! Los comandos de Rutinas. La página nombra rutinas y ejecuciones; las rutas y los programas los pone el núcleo.

use maestro_core::routines::{self as core, Arrival, Export, Overview, Preset, Pull, Routine, RunView, Saved, Setup};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    time::Duration,
};
use tauri::{Emitter, Manager, State, UserAttentionType, WebviewWindow, Window, WindowEvent};
use tauri_plugin_dialog::DialogExt;

#[derive(Serialize)]
pub struct Shelf {
    list: Vec<Saved>,
    /// De cada una, sus ejecuciones terminadas; la más reciente primero.
    history: Vec<RunView>,
}

#[tauri::command(async)]
pub fn routines() -> Shelf {
    Shelf { list: core::all(), history: core::history() }
}

/// Lo que cambia mientras algo está en marcha. Se pide a menudo, y fuera del hilo de la ventana: empezar otra puede
/// tener que esperar al llavero del sistema.
#[tauri::command(async)]
pub fn routine_runs() -> Vec<RunView> {
    core::active()
}

#[tauri::command(async)]
pub fn routine_start(id: String, setup: Setup) -> Result<String, String> {
    core::start(&id, setup)
}

#[tauri::command(async)]
pub fn routine_stop(run: String) {
    core::stop(&run);
}

#[tauri::command(async)]
pub fn routine_answer(run: String, yes: bool) {
    core::answer(&run, yes);
}

#[tauri::command(async)]
pub fn routine_log(run: String, step: usize) -> String {
    core::log(&run, step)
}

#[tauri::command(async)]
pub fn routine_open(run: String, link: usize) -> Result<(), String> {
    core::run_open(&run, link)
}

#[tauri::command(async)]
pub fn routine_clean(run: String) -> Result<(), String> {
    core::clean(&run)
}

#[tauri::command(async)]
pub fn routine_discard(run: String) -> Result<(), String> {
    core::forget(&run)
}

#[tauri::command(async)]
pub fn routine_forget(id: String) {
    core::clear_history(&id);
}

// --- Crear y editar ---

/// `renamed` dice de cada opción que cambió de identificador cuál tiene ahora; vacío si se quitó y otra usa el suyo.
#[tauri::command(async)]
pub fn routine_save(routine: Routine, renamed: BTreeMap<String, String>) -> Result<String, String> {
    core::save_renamed(routine, &renamed)
}

#[tauri::command(async)]
pub fn routine_delete(id: String) -> Result<(), String> {
    core::delete(&id)
}

/// Lo que se escribió, y lo que hubo que quitarle. Puede estar a medias: se revisa al guardar.
#[tauri::command]
pub fn routine_parse(text: String) -> Result<(Routine, Vec<String>), String> {
    Ok((core::parse(&text)?, core::dropped(&text)))
}

#[tauri::command]
pub fn routine_text(routine: Routine) -> String {
    core::text(&routine)
}

#[tauri::command(async)]
pub fn routine_suggest(path: PathBuf) -> Result<Routine, String> {
    core::suggest(&path)
}

// --- Compartir y recibir ---

#[tauri::command(async)]
pub fn routine_export(id: String, backup: bool, keep: Vec<usize>) -> Result<Export, String> {
    core::export(&id, backup, &keep)
}

/// Pregunta dónde y lo guarda. La página no elige la ruta. Dice cómo se llama el archivo, o nada si se canceló.
#[tauri::command(async)]
pub fn routine_export_save(
    window: WebviewWindow,
    id: String,
    backup: bool,
    keep: Vec<usize>,
) -> Result<Option<String>, String> {
    let e = core::export(&id, backup, &keep)?;
    write(&window, &e.file, &e.text)
}

/// Una rutina de ejemplo y el esquema del formato, para quien quiera escribir la suya.
#[tauri::command(async)]
pub fn routine_sample(window: WebviewWindow, schema: bool) -> Result<Option<String>, String> {
    match schema {
        true => write(&window, "rutina-1.schema.json", core::SCHEMA),
        false => write(&window, "copia-de-seguridad.maestro.json", core::EXAMPLE),
    }
}

fn write(window: &WebviewWindow, name: &str, text: &str) -> Result<Option<String>, String> {
    let ask = window.dialog().file().set_parent(window).set_file_name(name).add_filter("Rutina de Maestro", &["json"]);
    let Some(path) = ask.blocking_save_file().and_then(|f| f.into_path().ok()) else { return Ok(None) };
    maestro_core::store::replace(&path, text.as_bytes()).map_err(|e| format!("No pude guardar el archivo: {e}"))?;
    Ok(Some(maestro_core::file_name(&path)))
}

/// Lo que llegó en un archivo o pegado. Solo se lee.
#[tauri::command(async)]
pub fn routine_arrive(path: Option<PathBuf>, text: Option<String>) -> Result<Arrival, String> {
    const LIMIT: u64 = 1 << 20;
    let size = match (&path, &text) {
        (Some(p), _) => std::fs::metadata(p).map_or(0, |m| m.len()),
        (None, t) => t.as_ref().map_or(0, |t| t.len() as u64),
    };
    if size > LIMIT {
        return Err("Es demasiado grande para ser una rutina.".into());
    }
    core::arrive(&path.map_or_else(|| Ok(text.unwrap_or_default()), |p| core::read_text(&p))?)
}

/// Lo que se contestó al revisar una rutina.
#[derive(Deserialize)]
pub struct Reviewed {
    routine: Routine,
    memory: Option<core::Memory>,
    answers: BTreeMap<String, String>,
    /// Las opciones que cambiaron de identificador en el editor.
    #[serde(default)]
    renamed: BTreeMap<String, String>,
}

#[tauri::command(async)]
pub fn routine_receive(reviewed: Reviewed, replace: Option<String>) -> Result<String, String> {
    let Reviewed { routine, memory, answers, renamed } = reviewed;
    core::receive_renamed(routine, memory, &answers, replace.as_deref(), &renamed)
}

/// Con las respuestas puestas, para seguir en el editor.
#[tauri::command(async)]
pub fn routine_settle(reviewed: Reviewed) -> Result<(Routine, Option<core::Memory>), String> {
    core::settle(reviewed.routine, reviewed.memory, &reviewed.answers)
}

#[tauri::command(async)]
pub fn routine_adapt(id: String) -> Result<Arrival, String> {
    core::adapt(&id)
}

#[tauri::command(async)]
pub fn routine_adapted(id: String, answers: BTreeMap<String, String>) -> Result<(), String> {
    core::adapted(&id, &answers)
}

/// La referencia del formato: para leerla aquí o, con lo que pide una IA, para copiarla.
#[tauri::command(async)]
pub fn routine_guide(ai: bool) -> String {
    if ai { core::for_ai() } else { maestro_core::markdown::to_html(&core::guide(), |_| None) }
}

/// Un cambio en lo que Maestro recuerda de una rutina.
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Change {
    Favorite(bool),
    /// Marca o desmarca una rama.
    Star(String),
    Setup(Setup),
    /// Guarda una configuración con nombre, o reemplaza la que ya se llamaba así.
    Keep(Preset),
    Drop(String),
}

#[tauri::command(async)]
pub fn routine_remember(id: String, change: Change) -> Result<core::Memory, String> {
    core::remember(&id, |m| match change {
        Change::Favorite(on) => m.favorite = on,
        Change::Star(name) => match m.stars.iter().position(|s| *s == name) {
            Some(i) => drop(m.stars.remove(i)),
            None => m.stars.push(name),
        },
        Change::Setup(s) => m.last = s,
        Change::Keep(p) => {
            m.presets.retain(|x| x.name != p.name);
            m.presets.push(p);
        }
        Change::Drop(name) => m.presets.retain(|x| x.name != name),
    })
}

#[tauri::command(async)]
pub fn routine_secrets(id: String) -> Vec<String> {
    core::secrets(&id)
}

#[tauri::command(async)]
pub fn routine_secret(id: String, control: String, value: Option<String>) -> Result<(), String> {
    core::set_secret(&id, &control, value.as_deref())
}

// --- Versiones ---

fn repo(id: &str) -> Result<PathBuf, String> {
    core::get(id)?.repo.ok_or_else(|| "Esta rutina no usa un repositorio.".into())
}

#[tauri::command(async)]
pub fn routine_versions(id: String, fresh: bool) -> Result<Overview, String> {
    let path = repo(&id)?;
    if fresh {
        core::refresh(&path)?;
    }
    core::overview(&path)
}

#[tauri::command(async)]
pub fn routine_pulls(id: String) -> Result<Vec<Pull>, String> {
    core::pulls(&repo(&id)?)
}

#[tauri::command(async)]
pub fn routine_changes(id: String, branch: String) -> Result<usize, String> {
    core::changes(&repo(&id)?, &branch)
}

/// El número de un Pull Request, si lo escrito es uno.
#[tauri::command]
pub fn routine_pull(text: String, repo: Option<String>) -> Result<Option<u64>, String> {
    core::pull_number(&text, repo.as_deref())
}

// --- Entornos ---

#[derive(Serialize)]
pub struct Envs {
    root: PathBuf,
    free: Option<u64>,
    list: Vec<core::Env>,
}

#[tauri::command(async)]
pub fn routine_envs() -> Envs {
    Envs { root: core::envs_root(), free: core::envs_free(), list: core::envs() }
}

/// Aparte: recorrer decenas de miles de archivos tarda.
#[tauri::command(async)]
pub fn routine_env_size(name: String) -> u64 {
    core::env_size(&name)
}

#[tauri::command(async)]
pub fn routine_env_drop(name: String) -> Result<(), String> {
    core::drop_env(&name)
}

#[tauri::command(async)]
pub fn routine_envs_move(path: Option<PathBuf>) -> Result<(), String> {
    core::set_envs_root(path.as_deref().map(Path::new))
}

// --- Cerrar la ventana ---

#[derive(Default)]
pub struct Closing {
    /// Ya se preguntó.
    asked: AtomicBool,
    /// En el editor hay cambios sin guardar.
    draft: AtomicBool,
}

#[derive(Clone, Serialize)]
struct Why {
    draft: bool,
}

/// La página avisa de si hay cambios sin guardar. No es `async`: dos avisos seguidos tienen que llegar en su orden.
#[tauri::command]
pub fn routine_draft(state: State<Closing>, dirty: bool) {
    state.draft.store(dirty, Relaxed);
}

/// Con algo en marcha, recogiéndose o a medio escribir, pregunta antes de cerrar. La página contesta que lo ha oído; si
/// está colgada y no contesta, insistir cierra, y `leaving` detiene lo que quede.
pub fn closing(window: &Window, event: &WindowEvent) {
    let WindowEvent::CloseRequested { api, .. } = event else { return };
    let state = window.state::<Closing>();
    let draft = state.draft.load(Relaxed);
    if (draft || !core::active().is_empty() || core::cleaning()) && !state.asked.swap(true, Relaxed) {
        api.prevent_close();
        let _ = window.emit("closing", Why { draft });
    }
}

/// Maestro se va, se haya preguntado o no: en macOS, Cmd+Q ni siquiera avisa a la ventana.
/// Da para cerrar los programas, no para esperar a un paso final largo; ese queda anotado.
pub fn leaving() {
    core::quit(Duration::from_secs(3));
}

#[tauri::command(async)]
pub fn routines_quit(window: WebviewWindow, yes: bool) {
    if yes {
        core::quit(Duration::from_secs(180));
        window.app_handle().exit(0);
    } else {
        window.state::<Closing>().asked.store(false, Relaxed);
    }
}

/// Avisa en la barra de tareas de que algo necesita a la persona.
#[tauri::command]
pub fn routine_attention(window: WebviewWindow) {
    if !window.is_focused().unwrap_or(true) {
        let _ = window.request_user_attention(Some(UserAttentionType::Informational));
    }
}

#[test]
fn lo_que_pesa_demasiado_no_se_lee_ni_pegado() {
    let big = |n: usize| routine_arrive(None, Some(" ".repeat(n))).err().unwrap_or_default();
    assert!(big((1 << 20) + 1).contains("demasiado grande") && !big(1 << 20).contains("demasiado grande"));
}
