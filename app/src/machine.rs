//! Los comandos de Equipo y Espacio.

use maestro_core::{
    machine::{Machine, Monitor},
    space::{Folder, Progress, Scan, default_root},
    system,
};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, atomic::Ordering::Relaxed},
};
use tauri::{State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

#[derive(Default)]
pub struct Watching(Mutex<Option<Monitor>>);

/// La medición en curso y la última terminada. Solo se actúa sobre lo que se midió.
#[derive(Default)]
pub struct Measured {
    scan: Mutex<Option<Scan>>,
    progress: Mutex<Arc<Progress>>,
}

#[tauri::command(async)]
pub fn machine(at: State<Watching>) -> Result<Machine, String> {
    let mut m = at.0.lock().unwrap();
    if m.is_none() {
        *m = Some(Monitor::new()?);
    }
    Ok(m.as_mut().unwrap().read())
}

/// Al salir de la vista, para no conservar la lista de procesos sin necesidad.
#[tauri::command]
pub fn machine_done(at: State<Watching>) {
    *at.0.lock().unwrap() = None;
}

#[tauri::command(async)]
pub fn space_scan(at: State<Measured>, path: Option<String>) -> Result<Folder, String> {
    let progress = Arc::new(Progress::default());
    let old = std::mem::replace(&mut *at.progress.lock().unwrap(), progress.clone());
    old.stop.store(true, Relaxed);
    let root = path.map_or_else(default_root, PathBuf::from);
    let root = std::path::absolute(root).map_err(|e| e.to_string())?;
    let scan = Scan::new(&root, &progress)?;
    let folder = scan.folder(&root).ok_or("No pude medir esa carpeta.")?;
    *at.scan.lock().unwrap() = Some(scan);
    Ok(folder)
}

#[tauri::command(async)]
pub fn space_pick(window: WebviewWindow) -> Option<String> {
    let folder = window.dialog().file().set_parent(&window).blocking_pick_folder()?;
    Some(folder.into_path().ok()?.to_string_lossy().into_owned())
}

#[tauri::command]
pub fn space_stop(at: State<Measured>) {
    at.progress.lock().unwrap().stop.store(true, Relaxed);
}

/// Archivos y bytes que lleva la medición.
#[tauri::command]
pub fn space_progress(at: State<Measured>) -> (u64, u64) {
    let p = at.progress.lock().unwrap();
    (p.files.load(Relaxed), p.bytes.load(Relaxed))
}

#[tauri::command]
pub fn space_folder(at: State<Measured>, path: String) -> Option<Folder> {
    at.scan.lock().unwrap().as_ref()?.folder(Path::new(&path))
}

#[tauri::command]
pub fn space_reveal(at: State<Measured>, path: String) -> Result<(), String> {
    let p = Path::new(&path);
    if !at.scan.lock().unwrap().as_ref().is_some_and(|s| s.contains(p)) {
        return Err("Eso no está en la carpeta que mediste.".into());
    }
    system::reveal(p)
}

/// La vista ya preguntó. Devuelve la carpeta que lo contenía, con los tamaños al día.
#[tauri::command(async)]
pub fn space_recycle(at: State<Measured>, path: String) -> Result<Option<Folder>, String> {
    let p = Path::new(&path);
    let mut scan = at.scan.lock().unwrap();
    let scan = scan.as_mut().ok_or("Mide primero una carpeta.")?;
    scan.recycle(p)?;
    Ok(p.parent().and_then(|d| scan.folder(d)))
}
