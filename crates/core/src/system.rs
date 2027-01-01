//! Abrir cosas fuera de este proceso, sin pasar nunca por un intérprete de comandos.

use std::{
    ffi::OsStr,
    path::Path,
    process::{Command, Stdio},
};

/// Lo que la ventana de Maestro sabe mostrar.
const VIEWABLE: &[&str] = &[
    "md", "markdown", "txt", "json", "csv", "log", "tex", "pdf", "html", "htm", "png", "jpg", "jpeg", "gif", "webp",
    "svg", "ipynb",
];
/// Documentos que se delegan a la aplicación del sistema. Nada ejecutable.
const EXTERNAL: &[&str] = &["docx", "xlsx", "pptx"];
/// Lo demás que puede abrir una rutina. Es una lista cerrada: con lo que no se conoce, no se sabe si se ejecutaría.
const OPENABLE: &[&str] = &[
    "doc", "xls", "ppt", "odt", "ods", "odp", "rtf", "epub", "tsv", "bmp", "tif", "tiff", "heic", "avif", "mp3", "wav",
    "m4a", "ogg", "flac", "mp4", "m4v", "mov", "mkv", "webm", "avi", "zip", "7z",
];

pub fn ext(p: &Path) -> String {
    p.extension().unwrap_or_default().to_string_lossy().to_lowercase()
}

pub fn viewable(p: &Path) -> bool {
    let e = ext(p);
    VIEWABLE.contains(&e.as_str()) || crate::formats::language(&e).is_some()
}

/// `arg` es un documento o una vista, como `--academia`.
pub fn open_window(arg: Option<&OsStr>) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let app = exe.with_file_name(format!("maestro-app{}", std::env::consts::EXE_SUFFIX));
    if !app.is_file() {
        return Err(format!("No encuentro la ventana de Maestro en {}", app.display()));
    }
    spawn(app.as_os_str(), arg.as_slice())
}

pub fn open_external_doc(p: &Path) -> Result<(), String> {
    match ext(p).as_str() {
        e if EXTERNAL.contains(&e) => open_default(p.as_os_str()),
        e => Err(format!("Todavía no sé mostrar archivos «.{e}».")),
    }
}

/// ¿Se abre con su aplicación de siempre?
fn usual(p: &Path) -> bool {
    p.is_dir() || [VIEWABLE, EXTERNAL, OPENABLE].iter().any(|l| l.contains(&ext(p).as_str()))
}

/// ¿Puede abrirlo una rutina? Lo que podría ejecutarse, no.
pub fn opens(p: &Path) -> Result<(), String> {
    match usual(p) || viewable(p) {
        true => Ok(()),
        false => Err(format!("No abro archivos «.{}».", ext(p))),
    }
}

/// Abre una carpeta o un documento con su aplicación de siempre. El código, con la ventana de Maestro.
pub fn open_path(p: &Path) -> Result<(), String> {
    opens(p)?;
    if usual(p) { open_default(p.as_os_str()) } else { open_window(Some(p.as_os_str())) }
}

pub fn open_url(u: &str) -> Result<(), String> {
    let l = u.to_ascii_lowercase();
    if !(l.starts_with("https://") || l.starts_with("http://")) {
        return Err("Solo abro enlaces http y https.".into());
    }
    open_default(OsStr::new(u))
}

/// Busca en la aplicación de Spotify. `query` llega codificada: aquí solo se abre este esquema, nunca uno ajeno.
pub fn open_spotify_search(query: &str) -> Result<(), String> {
    open_default(OsStr::new(&format!("spotify:search:{query}")))
}

/// Abre la carpeta que contiene `p` y, donde se puede, lo deja seleccionado.
pub fn reveal(p: &Path) -> Result<(), String> {
    if cfg!(target_os = "macos") {
        return spawn(OsStr::new("open"), &[OsStr::new("-R"), p.as_os_str()]);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // explorer.exe quiere las comillas solo alrededor de la ruta. Un nombre no puede contenerlas.
        let arg = format!("/select,\"{}\"", p.display());
        let run = Command::new("explorer.exe").raw_arg(arg).spawn();
        run.map(drop).map_err(|e| format!("No pude abrir el Explorador: {e}"))
    }
    #[cfg(not(windows))]
    open_default(p.parent().unwrap_or(p).as_os_str())
}

/// COM pide preparar cada hilo; uno propio evita chocar con el de la ventana.
#[cfg(windows)]
pub(crate) fn com<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
    let run = move || {
        // SAFETY: se inicia y se cierra en el mismo hilo, y `work` no conserva nada de COM.
        let ready = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
        let out = work();
        if ready {
            unsafe { CoUninitialize() };
        }
        out
    };
    std::thread::spawn(run).join().ok()
}

fn open_default(target: &OsStr) -> Result<(), String> {
    if cfg!(windows) {
        spawn(OsStr::new("rundll32.exe"), &[OsStr::new("url.dll,FileProtocolHandler"), target])
    } else if cfg!(target_os = "macos") {
        spawn(OsStr::new("open"), &[target])
    } else {
        spawn(OsStr::new("xdg-open"), &[target])
    }
}

/// Lanza y no espera: la terminal queda libre al momento.
fn spawn(exe: &OsStr, args: &[&OsStr]) -> Result<(), String> {
    if let Some(log) = std::env::var_os("MAESTRO_UI_LOG") {
        let line: Vec<_> = std::iter::once(exe).chain(args.iter().copied()).map(|a| a.to_string_lossy()).collect();
        return std::fs::write(log, line.join("\t")).map_err(|e| e.to_string());
    }
    let mut cmd = Command::new(exe);
    // Sin esto la ventana retiene la salida de `mst`, y `$x = mst apuntes.md` espera a que se cierre.
    #[cfg(windows)]
    std::os::windows::process::CommandExt::inherit_handles(&mut cmd, false);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
        .map_err(|e| format!("No pude abrir {}: {e}", exe.to_string_lossy()))
}
