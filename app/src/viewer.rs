//! Lo que la ventana sabe mostrar y cómo se sirve al marco del visor.

use base64::{Engine, engine::general_purpose::STANDARD};
use maestro_core::{
    file_name,
    formats::{self, escape},
    markdown, store, system, tex,
};
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};
use tauri::{State as Shared, WebviewWindow, http};

const MAX_TEXT: u64 = 8 << 20;
const MAX_IMAGE: u64 = 20 << 20;
const MAX_PDF: u64 = 200 << 20;

#[derive(Serialize)]
pub struct View {
    path: String,
    name: String,
    /// `doc` trae HTML ya limpio; `pdf` y `page` van en el marco; `tex` es la fuente, aún sin compilar; `folder`, una carpeta para medir.
    kind: &'static str,
    html: String,
    stamp: String,
}

/// Lo único que el marco del visor puede cargar: el documento abierto ahora mismo.
#[derive(Default)]
pub struct Framed(Mutex<Option<PathBuf>>);

/// `None` si el documento se abrió con otra aplicación.
#[tauri::command(async)]
pub fn read(window: WebviewWindow, framed: Shared<Framed>, path: String) -> Result<Option<View>, String> {
    let p = PathBuf::from(&path);
    if p.is_dir() {
        let view = View { path, name: file_name(&p), kind: "folder", html: String::new(), stamp: String::new() };
        return Ok(Some(view));
    }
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
pub fn compile(framed: Shared<Framed>, path: String) -> Result<(), String> {
    let pdf = tex::compile(Path::new(&path))?;
    *framed.0.lock().unwrap() = Some(pdf);
    Ok(())
}

/// Abre el diálogo de impresión, que también guarda en PDF.
#[tauri::command]
pub fn print(window: WebviewWindow) -> Result<(), String> {
    window.print().map_err(|e| format!("No pude imprimir: {e}"))
}

pub fn serve(framed: &Framed) -> http::Response<Vec<u8>> {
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
pub fn stamp(path: String) -> Option<String> {
    let m = fs::metadata(path).ok()?;
    let t = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
    Some(format!("{}-{}", t.as_nanos(), m.len()))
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
    let dir = p.parent().unwrap_or(Path::new("")).to_path_buf();
    let image = |src: &str| image_uri(&local_image(&dir, src)?);
    Ok(match system::ext(p).as_str() {
        "md" | "markdown" => markdown::to_html(&text, image),
        "ipynb" => formats::notebook(&text, image)?,
        "csv" => formats::csv(&text),
        e => match formats::language(e) {
            Some(lang) => formats::code(&text, lang),
            None => format!("<pre class=\"plain\">{}</pre>", escape(&text)),
        },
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
