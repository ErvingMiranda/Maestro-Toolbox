//! La ventana de Maestro. Decide con el mismo núcleo que la terminal.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod academia;
mod apps;
mod home;
mod machine;
mod routines;
mod viewer;

use maestro_core::{Thing, describe, detect, file_name, limits, run, search::Site, shortcut, store};
use serde::Serialize;
use std::path::PathBuf;
use tauri::{Emitter, Manager, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

#[derive(Serialize)]
struct Recent {
    path: String,
    name: String,
    folder: String,
}

#[derive(Serialize)]
struct Home {
    theme: String,
    /// El color del que sale el tema, si no es de los dibujados a mano.
    seed: Option<String>,
    style: &'static str,
    recents: Vec<Recent>,
    notes: Vec<String>,
    favorites: Vec<maestro_core::apps::App>,
    routines: Vec<maestro_core::routines::Routine>,
}

fn seed(t: store::Theme) -> Option<String> {
    let store::Theme::Color(r, g, b) = t else { return None };
    Some(format!("#{r:02x}{g:02x}{b:02x}"))
}

#[derive(Serialize)]
struct Settings {
    themes: Vec<(String, Option<String>)>,
    styles: [&'static str; 4],
    shortcut: Option<char>,
    can_shortcut: bool,
}

#[tauri::command(async)]
fn settings() -> Settings {
    Settings {
        themes: store::Theme::all().map(|t| (t.name(), seed(t))).into(),
        styles: store::Style::ALL.map(store::Style::name),
        shortcut: shortcut::get(),
        can_shortcut: shortcut::AVAILABLE,
    }
}

#[tauri::command(async)]
fn set_shortcut(key: Option<char>) -> Result<(), String> {
    match key {
        Some(k) => shortcut::set(Some(shortcut::parse(&k.to_string()).ok_or("Tiene que ser una letra.")?)),
        None => shortcut::set(None),
    }
}

#[tauri::command]
fn state() -> Home {
    let recent = |p: &PathBuf| Recent {
        path: p.to_string_lossy().into(),
        name: file_name(p),
        folder: p.parent().map(file_name).unwrap_or_default(),
    };
    Home {
        theme: store::theme().name(),
        seed: seed(store::theme()),
        style: store::style().name(),
        recents: store::recents().iter().map(recent).collect(),
        notes: store::notes(),
        favorites: maestro_core::apps::favorites(),
        routines: maestro_core::routines::favorites(),
    }
}

/// Con qué se abrió la ventana: un documento, una vista (`--academia`, `--rutina=mi-rutina`) o nada.
#[tauri::command]
fn initial() -> Option<String> {
    let arg = std::env::args_os().nth(1)?;
    if arg.to_string_lossy().starts_with("--") {
        return arg.into_string().ok();
    }
    Some(std::path::absolute(arg).ok()?.to_string_lossy().into())
}

#[tauri::command]
fn remove_note(text: String) -> Result<(), String> {
    store::remove_note(&text)
}

#[derive(Serialize)]
struct Answer {
    kind: &'static str,
    title: &'static str,
    body: String,
    action: Option<&'static str>,
    path: Option<String>,
    view: Option<&'static str>,
}

#[tauri::command]
fn think(text: String) -> Option<Answer> {
    let t = detect(&text);
    let (title, body) = describe(&t);
    let (kind, action) = match &t {
        Thing::Empty => return None,
        Thing::Doc(_) => ("doc", Some("Abrir")),
        Thing::Number(_) => ("big", Some("Copiar")),
        Thing::Color(..) => ("color", Some("Copiar")),
        Thing::Json(_) => ("code", Some("Copiar")),
        Thing::Formula(_) => ("formula", Some("Copiar")),
        Thing::Link(_) => ("text", Some("Abrir")),
        Thing::Note(_) => ("text", Some("Guardar")),
        Thing::Theme(_) | Thing::Style(_) => ("big", Some("Aplicar")),
        Thing::Launch(_) => ("big", Some("Abrir")),
        Thing::Search(..) => ("text", Some("Buscar")),
        Thing::Random(site, _) if *site != Site::Spotify => ("text", Some("Elegir")),
        Thing::Routine { .. } => ("big", Some("Ejecutar")),
        Thing::Tasks(_)
        | Thing::Attendance
        | Thing::Connect
        | Thing::Limits
        | Thing::Notes
        | Thing::Machine
        | Thing::Apps
        | Thing::Routines
        | Thing::WhichRoutine(_)
        | Thing::Settings
        | Thing::Shortcut(_) => ("text", Some("Ver")),
        Thing::Update => ("update", Some("Consultar")),
        Thing::Space(_) => ("text", Some("Medir")),
        _ => ("text", None),
    };
    let view = match &t {
        Thing::Tasks(true) => Some("demo"),
        Thing::Tasks(false) => Some("academia"),
        Thing::Connect => Some("conectar"),
        Thing::Attendance => Some("asistencia"),
        Thing::Limits => Some("limites"),
        Thing::Notes => Some("inicio"),
        Thing::Machine => Some("equipo"),
        Thing::Apps => Some("apps"),
        Thing::Routines | Thing::WhichRoutine(_) => Some("rutinas"),
        Thing::Routine { .. } => Some("rutina"),
        Thing::Settings | Thing::Shortcut(_) => Some("ajustes"),
        Thing::Space(_) => Some("espacio"),
        _ => None,
    };
    let path = match &t {
        Thing::Doc(p) | Thing::Space(Some(p)) => Some(p.to_string_lossy().into()),
        Thing::Routine { id, .. } => Some(id.clone()),
        _ => None,
    };
    Some(Answer { kind, title, body, action, path, view })
}

/// Notas, temas, enlaces, búsquedas y aplicaciones. Los documentos van por `read` y copiar lo hace la vista.
#[tauri::command(async)]
fn act(text: String) -> Result<String, String> {
    match detect(&text) {
        t @ (Thing::Note(_)
        | Thing::Theme(_)
        | Thing::Style(_)
        | Thing::Link(_)
        | Thing::Launch(_)
        | Thing::Search(..)
        | Thing::Random(..)
        | Thing::Update) => run(&t),
        _ => Err("Aquí no hay nada que hacer.".into()),
    }
}

#[tauri::command(async)]
fn pick(window: WebviewWindow) -> Option<String> {
    let file = window.dialog().file().set_parent(&window).blocking_pick_file()?;
    Some(file.into_path().ok()?.to_string_lossy().into())
}

#[tauri::command(async)]
fn limits_agents() -> Vec<&'static str> {
    limits::installed()
}

#[tauri::command(async)]
fn limits_read(name: String) -> Option<limits::Report> {
    limits::read_one(&name)
}

#[tauri::command(async)]
fn check_update() -> Result<maestro_core::update::Offer, String> {
    maestro_core::update::check()
}

type Download = (u64, std::sync::Arc<std::sync::atomic::AtomicBool>);
static DOWNLOAD: std::sync::Mutex<Option<Download>> = std::sync::Mutex::new(None);

#[tauri::command(async)]
fn download_update(id: u64, name: String) -> Result<String, String> {
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    {
        let mut current = DOWNLOAD.lock().unwrap_or_else(|e| e.into_inner());
        if current.is_some() {
            return Err("Ya hay una descarga en curso. Espera a que termine.".into());
        }
        *current = Some((id, stop.clone()));
    }
    let result = maestro_core::update::download(&name, &stop);
    *DOWNLOAD.lock().unwrap_or_else(|e| e.into_inner()) = None;
    result
}

#[tauri::command]
fn cancel_update(id: u64) -> bool {
    let current = DOWNLOAD.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((job, stop)) = current.as_ref()
        && *job == id
    {
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        return true;
    }
    false
}

fn main() {
    let mut builder = tauri::Builder::default();
    // Sin documento, una sola ventana: el atajo trae la que ya está abierta.
    if std::env::args_os().nth(1).is_none_or(|a| a.to_string_lossy().starts_with("--")) {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize().and_then(|_| w.show()).and_then(|_| w.set_focus());
                let _ = w.emit("again", args.get(1));
            }
        }));
    }
    builder
        .plugin(tauri_plugin_dialog::init())
        .manage(viewer::Framed::default())
        .manage(machine::Watching::default())
        .manage(machine::Measured::default())
        .manage(routines::Closing::default())
        .on_window_event(routines::closing)
        .register_uri_scheme_protocol("doc", |ctx, _| viewer::serve(&ctx.app_handle().state::<viewer::Framed>()))
        .setup(|_app| {
            #[cfg(windows)]
            if let Some(w) = _app.get_webview_window("main") {
                shortcut::give_to(w.hwnd()?.0 as isize);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            state,
            initial,
            remove_note,
            think,
            act,
            check_update,
            download_update,
            cancel_update,
            viewer::read,
            viewer::compile,
            viewer::print,
            viewer::stamp,
            pick,
            academia::session,
            academia::login,
            academia::forget,
            academia::agenda,
            academia::attendance,
            academia::detail,
            academia::download,
            academia::plan,
            academia::confirm,
            settings,
            set_shortcut,
            limits_agents,
            limits_read,
            home::playing,
            home::playing_cover,
            home::guide_read,
            home::claude_link,
            home::claude_connect,
            home::youtube_connected,
            home::youtube_connect,
            apps::apps,
            apps::app_open,
            apps::app_favorite,
            apps::app_icon,
            machine::machine,
            machine::machine_done,
            machine::space_scan,
            machine::space_pick,
            machine::space_stop,
            machine::space_progress,
            machine::space_folder,
            machine::space_reveal,
            machine::space_recycle,
            routines::routines,
            routines::routine_runs,
            routines::routine_start,
            routines::routine_stop,
            routines::routine_answer,
            routines::routine_log,
            routines::routine_open,
            routines::routine_clean,
            routines::routine_discard,
            routines::routine_forget,
            routines::routine_save,
            routines::routine_delete,
            routines::routine_parse,
            routines::routine_text,
            routines::routine_export,
            routines::routine_export_save,
            routines::routine_sample,
            routines::routine_arrive,
            routines::routine_receive,
            routines::routine_settle,
            routines::routine_adapt,
            routines::routine_adapted,
            routines::routine_guide,
            routines::routine_suggest,
            routines::routine_remember,
            routines::routine_secrets,
            routines::routine_secret,
            routines::routine_versions,
            routines::routine_pulls,
            routines::routine_changes,
            routines::routine_pull,
            routines::routine_envs,
            routines::routine_env_size,
            routines::routine_env_drop,
            routines::routine_envs_move,
            routines::routine_draft,
            routines::routines_quit,
            routines::routine_attention
        ])
        .build(tauri::generate_context!())
        .expect("no se pudo abrir la ventana de Maestro")
        .run(|_, event| {
            if let tauri::RunEvent::Exit = event {
                routines::leaving();
            }
        });
}
