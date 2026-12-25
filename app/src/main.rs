//! La ventana de Maestro. Decide con el mismo núcleo que la terminal.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use base64::{Engine, engine::general_purpose::STANDARD};
use maestro_core::{Thing, academia, describe, detect, file_name, limits, markdown, run, store, system, tex};
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};
use tauri::{Manager, State as Shared, WebviewWindow, http};
use tauri_plugin_dialog::DialogExt;

const MAX_TEXT: u64 = 8 << 20;
const MAX_IMAGE: u64 = 20 << 20;
const MAX_PDF: u64 = 200 << 20;

#[derive(Serialize)]
struct Recent {
    path: String,
    name: String,
    folder: String,
}

#[derive(Serialize)]
struct Home {
    theme: &'static str,
    recents: Vec<Recent>,
    notes: Vec<String>,
}

#[tauri::command]
fn state() -> Home {
    let recent = |p: &PathBuf| Recent {
        path: p.to_string_lossy().into(),
        name: file_name(p),
        folder: p.parent().map(file_name).unwrap_or_default(),
    };
    Home { theme: store::theme().name(), recents: store::recents().iter().map(recent).collect(), notes: store::notes() }
}

/// Con qué se abrió la ventana: un documento, una vista (`--academia`) o nada.
#[tauri::command]
fn initial() -> Option<String> {
    let arg = std::env::args_os().nth(1)?;
    if arg == "--academia" {
        return Some("--academia".into());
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
        Thing::Theme(_) => ("big", Some("Aplicar")),
        Thing::Tasks(_) | Thing::Attendance | Thing::Connect | Thing::Limits | Thing::Notes | Thing::Update => {
            ("text", Some("Ver"))
        }
        _ => ("text", None),
    };
    let view = match &t {
        Thing::Tasks(true) => Some("demo"),
        Thing::Tasks(false) => Some("academia"),
        Thing::Connect => Some("conectar"),
        Thing::Attendance => Some("asistencia"),
        Thing::Limits => Some("limites"),
        Thing::Notes => Some("inicio"),
        _ => None,
    };
    let path = if let Thing::Doc(p) = &t { Some(p.to_string_lossy().into()) } else { None };
    Some(Answer { kind, title, body, action, path, view })
}

/// Notas, temas y enlaces. Los documentos van por `read` y copiar lo hace la vista.
#[tauri::command]
fn act(text: String) -> Result<String, String> {
    match detect(&text) {
        t @ (Thing::Note(_) | Thing::Theme(_) | Thing::Link(_) | Thing::Update) => run(&t),
        _ => Err("Aquí no hay nada que hacer.".into()),
    }
}

#[derive(Serialize)]
struct View {
    path: String,
    name: String,
    /// `doc` trae HTML ya limpio; `pdf` y `page` van en el marco; `tex` es la fuente, aún sin compilar.
    kind: &'static str,
    html: String,
    stamp: String,
}

/// Lo único que el marco del visor puede cargar: el documento abierto ahora mismo.
#[derive(Default)]
struct Framed(Mutex<Option<PathBuf>>);

/// `None` si el documento se abrió con otra aplicación.
#[tauri::command(async)]
fn read(window: WebviewWindow, framed: Shared<Framed>, path: String) -> Result<Option<View>, String> {
    let p = PathBuf::from(&path);
    if !p.is_file() {
        return Err(format!("No encuentro {path}"));
    }
    if !system::viewable(&p) {
        system::open_external_doc(&p)?;
        store::add_recent(&p);
        return Ok(None);
    }
    // La marca se toma antes de leer: si cambia entre medias, la vista se refresca otra vez.
    let stamp = stamp(path.clone()).unwrap_or_default();
    let (kind, html) = match system::ext(&p).as_str() {
        "pdf" => ("pdf", String::new()),
        "html" | "htm" => ("page", String::new()),
        "tex" => ("tex", render(&p)?),
        _ => ("doc", render(&p)?),
    };
    *framed.0.lock().unwrap() = matches!(kind, "pdf" | "page").then(|| p.clone());
    store::add_recent(&p);
    let name = file_name(&p);
    let _ = window.set_title(&format!("{name} · Maestro"));
    Ok(Some(View { path, name, kind, html, stamp }))
}

/// Compila solo cuando la persona pulsa el botón: LaTeX puede leer archivos de tu cuenta.
#[tauri::command(async)]
fn compile(framed: Shared<Framed>, path: String) -> Result<(), String> {
    let pdf = tex::compile(Path::new(&path))?;
    *framed.0.lock().unwrap() = Some(pdf);
    Ok(())
}

fn serve(framed: &Framed) -> http::Response<Vec<u8>> {
    let empty = |code| http::Response::builder().status(code).body(Vec::new()).unwrap();
    let Some(p) = framed.0.lock().unwrap().clone() else { return empty(404) };
    let pdf = system::ext(&p) == "pdf";
    let Ok(meta) = fs::metadata(&p) else { return empty(404) };
    if meta.len() > if pdf { MAX_PDF } else { MAX_TEXT } {
        return empty(413);
    }
    let Ok(body) = fs::read(&p) else { return empty(404) };
    let r = http::Response::builder().header("X-Content-Type-Options", "nosniff").header("Cache-Control", "no-store");
    let r = if pdf {
        r.header("Content-Type", "application/pdf")
    } else {
        // Una página guardada se ve, pero no ejecuta nada ni llama a internet.
        let csp = "default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:; sandbox";
        r.header("Content-Type", "text/html").header("Content-Security-Policy", csp)
    };
    r.body(body).unwrap()
}

/// Cambia cuando el archivo cambia. La vista la consulta para actualizarse sola.
#[tauri::command]
fn stamp(path: String) -> Option<String> {
    let m = fs::metadata(path).ok()?;
    let t = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
    Some(format!("{}-{}", t.as_nanos(), m.len()))
}

#[tauri::command(async)]
fn pick(window: WebviewWindow) -> Option<String> {
    let file = window.dialog().file().set_parent(&window).blocking_pick_file()?;
    Some(file.into_path().ok()?.to_string_lossy().into())
}

#[tauri::command]
fn academia_session() -> Option<academia::Session> {
    academia::session()
}

#[tauri::command(async)]
fn academia_login(
    site: String,
    account: String,
    password: String,
    remember: bool,
) -> Result<academia::Session, String> {
    academia::login(&site, &account, &password, remember)
}

#[tauri::command(async)]
fn academia_forget() -> Result<(), String> {
    academia::forget()
}

#[tauri::command(async)]
fn academia_agenda(demo: bool) -> Result<academia::Agenda, String> {
    if demo { Ok(academia::demo()) } else { academia::agenda() }
}

#[tauri::command(async)]
fn academia_attendance() -> Result<Vec<academia::Attendance>, String> {
    academia::attendance()
}

#[tauri::command(async)]
fn academia_detail(course: u64, task: u64) -> Result<academia::Detail, String> {
    academia::detail(course, task)
}

/// La carpeta se elige aquí y no en la vista: la página nunca decide dónde se escribe.
#[tauri::command(async)]
fn academia_download(window: WebviewWindow, course: u64, task: u64, file: String) -> Result<Option<String>, String> {
    let Some(dir) = window.dialog().file().set_parent(&window).blocking_pick_folder() else { return Ok(None) };
    let dir = dir.into_path().map_err(|e| e.to_string())?;
    academia::download(course, task, &file, &dir).map(|p| Some(p.to_string_lossy().into()))
}

#[tauri::command(async)]
fn academia_plan(
    window: WebviewWindow,
    course: u64,
    task: u64,
    upload: bool,
) -> Result<Option<academia::Plan>, String> {
    if !upload {
        return academia::plan(course, task, None).map(Some);
    }
    let Some(file) = window.dialog().file().set_parent(&window).blocking_pick_file() else { return Ok(None) };
    let file = file.into_path().map_err(|e| e.to_string())?;
    academia::plan(course, task, Some(&file)).map(Some)
}

#[tauri::command(async)]
fn academia_confirm(plan: String) -> Result<academia::Detail, String> {
    academia::confirm(&plan)
}

#[tauri::command(async)]
fn limits_read() -> Vec<limits::Report> {
    limits::read()
}

fn render(p: &Path) -> Result<String, String> {
    if let Some(uri) = image_uri(p) {
        return Ok(format!("<img alt=\"{}\" src=\"{uri}\">", escape(&file_name(p))));
    }
    let size = fs::metadata(p).map_err(|e| e.to_string())?.len();
    if size > MAX_TEXT {
        return Err(format!("{} es demasiado grande para mostrarlo (máximo 8 MB).", file_name(p)));
    }
    let text = decode(&fs::read(p).map_err(|e| format!("No pude leer {}: {e}", file_name(p)))?);
    Ok(match system::ext(p).as_str() {
        "md" | "markdown" => {
            let dir = p.parent().unwrap_or(Path::new("")).to_path_buf();
            markdown::to_html(&text, |src| image_uri(&local_image(&dir, src)?))
        }
        _ => format!("<pre class=\"plain\">{}</pre>", escape(&text)),
    })
}

/// Solo imágenes relativas al documento. Una ruta de red en un Markdown ajeno haría que
/// Windows enviase credenciales a ese servidor.
fn local_image(dir: &Path, src: &str) -> Option<PathBuf> {
    let s = src.replace("%20", " ");
    if s.contains(':') || s.starts_with(['/', '\\']) {
        return None;
    }
    Some(dir.join(s))
}

fn image_uri(p: &Path) -> Option<String> {
    let mime = match system::ext(p).as_str() {
        "png" => "png",
        "jpg" | "jpeg" => "jpeg",
        "gif" => "gif",
        "webp" => "webp",
        "svg" => "svg+xml",
        _ => return None,
    };
    if fs::metadata(p).ok()?.len() > MAX_IMAGE {
        return None;
    }
    Some(format!("data:image/{mime};base64,{}", STANDARD.encode(fs::read(p).ok()?)))
}

/// UTF-8, o UTF-16 con BOM como el que escriben algunas herramientas de Windows.
fn decode(b: &[u8]) -> String {
    let wide = |f: fn([u8; 2]) -> u16| {
        String::from_utf16_lossy(&b[2..].as_chunks().0.iter().map(|c| f(*c)).collect::<Vec<_>>())
    };
    match b {
        [0xff, 0xfe, ..] => wide(u16::from_le_bytes),
        [0xfe, 0xff, ..] => wide(u16::from_be_bytes),
        _ => String::from_utf8_lossy(b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(b)).into_owned(),
    }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Framed::default())
        .register_uri_scheme_protocol("doc", |ctx, _| serve(&ctx.app_handle().state::<Framed>()))
        .invoke_handler(tauri::generate_handler![
            state,
            initial,
            remove_note,
            think,
            act,
            read,
            compile,
            stamp,
            pick,
            academia_session,
            academia_login,
            academia_forget,
            academia_agenda,
            academia_attendance,
            academia_detail,
            academia_download,
            academia_plan,
            academia_confirm,
            limits_read
        ])
        .run(tauri::generate_context!())
        .expect("no se pudo abrir la ventana de Maestro");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imagenes_solo_junto_al_documento() {
        let d = Path::new("docs");
        assert_eq!(local_image(d, "mi%20foto.png"), Some(d.join("mi foto.png")));
        for bad in ["\\\\servidor\\x.png", "//servidor/x.png", "https://a.com/x.png", "C:\\x.png", "file:///x.png"] {
            assert_eq!(local_image(d, bad), None, "{bad}");
        }
    }

    #[test]
    fn el_marco_solo_sirve_lo_abierto_y_sin_scripts() {
        let f = Framed::default();
        assert_eq!(serve(&f).status(), 404);
        let p = std::env::temp_dir().join(format!("maestro-marco-{}.html", std::process::id()));
        fs::write(&p, "<script>1</script>").unwrap();
        *f.0.lock().unwrap() = Some(p.clone());
        let r = serve(&f);
        fs::remove_file(p).unwrap();
        let csp = r.headers()["Content-Security-Policy"].to_str().unwrap();
        assert!(csp.contains("default-src 'none'") && csp.contains("sandbox") && !csp.contains("script"));
        assert_eq!(serve(&f).status(), 404);
    }

    #[test]
    fn lee_utf8_y_utf16() {
        assert_eq!(decode("\u{feff}año".as_bytes()), "año");
        assert_eq!(decode(&[0xff, 0xfe, b'h', 0, 0xf1, 0]), "hñ");
        assert_eq!(decode(b""), "");
    }
}
