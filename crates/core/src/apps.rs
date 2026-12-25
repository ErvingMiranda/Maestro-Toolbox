//! Tus aplicaciones: la lista del menú Inicio, tus favoritas y cómo abrirlas.
//! `detect` solo lee la lista guardada; pedírsela a Windows tarda y se hace aparte.

use crate::store;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct App {
    /// Como la identifica Windows. Vacío si aún no se ha buscado.
    pub id: String,
    pub name: String,
}

pub const AVAILABLE: bool = cfg!(windows);
#[cfg(not(windows))]
const ONLY_WINDOWS: &str = "Abrir aplicaciones funciona, por ahora, solo en Windows.";

pub fn known() -> Vec<App> {
    serde_json::from_str(&store::read("apps.json")).unwrap_or_default()
}

/// Vuelve a preguntar a Windows y guarda la respuesta.
pub fn refresh() -> Result<Vec<App>, String> {
    let mut apps = system::installed()?;
    apps.retain(useful);
    apps.sort_by_key(|a| crate::plain(&a.name));
    apps.dedup();
    let text = serde_json::to_string(&apps).map_err(|e| e.to_string())?;
    // Sin lista guardada solo se pierde velocidad la próxima vez.
    let _ = store::write("apps.json", &text);
    Ok(apps)
}

/// El menú Inicio también lista desinstaladores, manuales y páginas web.
fn useful(a: &App) -> bool {
    let name = crate::plain(&a.name);
    let ext = Path::new(&a.id).extension().and_then(|e| e.to_str()).unwrap_or_default().to_lowercase();
    !(a.id.starts_with("http")
        || ["chm", "txt", "html", "htm", "url", "pdf", "rtf"].contains(&ext.as_str())
        || ["uninstall", "desinstalar"].iter().any(|w| name.contains(w)))
}

pub fn exact(name: &str) -> Option<App> {
    let name = crate::plain(name.trim());
    if name.chars().count() < 2 {
        return None;
    }
    known().into_iter().find(|a| crate::plain(&a.name) == name)
}

/// La que mejor encaja: primero las que empiezan así y, entre ellas, la de nombre más corto.
pub fn best(query: &str, apps: Vec<App>) -> Option<App> {
    let q = crate::plain(query.trim());
    if q.chars().count() < 2 {
        return None;
    }
    let rank = |a: &App| {
        let n = crate::plain(&a.name);
        let at = n.find(&q)?;
        let word = at == 0 || n[..at].ends_with(|c: char| !c.is_alphanumeric());
        Some((n != q, at != 0, !word, n.chars().count()))
    };
    apps.into_iter().filter_map(|a| Some((rank(&a)?, a))).min_by_key(|(r, _)| *r).map(|(_, a)| a)
}

/// Abre una aplicación. Sin `id`, la busca entre las instaladas en este momento.
pub fn open(app: &App) -> Result<String, String> {
    let found = if app.id.is_empty() { best(&app.name, refresh()?) } else { Some(app.clone()) };
    let app = found.ok_or_else(|| format!("No encuentro una aplicación ni un archivo que se llame «{}».", app.name))?;
    system::launch(&app.id)?;
    Ok(format!("Abriendo {}", app.name))
}

/// En el orden en que las añadiste. Se omiten las que ya no están instaladas.
pub fn favorites() -> Vec<App> {
    let apps = known();
    store::read("favoritas.txt").lines().filter_map(|id| apps.iter().find(|a| a.id == id).cloned()).collect()
}

/// Añade o quita una favorita y dice si ahora lo es.
pub fn toggle_favorite(id: &str) -> Result<bool, String> {
    let text = store::read("favoritas.txt");
    let mut ids: Vec<&str> = text.lines().filter(|l| !l.is_empty()).collect();
    let was = ids.contains(&id);
    if was {
        ids.retain(|x| *x != id);
    } else if known().iter().any(|a| a.id == id) {
        ids.push(id);
    } else {
        return Err("Esa aplicación ya no está instalada.".into());
    }
    store::write("favoritas.txt", &ids.join("\n"))?;
    Ok(!was)
}

/// Un cuadrado de `side` × `side` puntos en RGBA.
pub fn icon(id: &str, side: u32) -> Option<Vec<u8>> {
    system::icon(id, side.clamp(16, 256))
}

#[cfg(not(windows))]
mod system {
    pub fn installed() -> Result<Vec<super::App>, String> {
        Err(super::ONLY_WINDOWS.into())
    }
    pub fn launch(_: &str) -> Result<(), String> {
        Err(super::ONLY_WINDOWS.into())
    }
    pub fn icon(_: &str, _: u32) -> Option<Vec<u8>> {
        None
    }
}

#[cfg(windows)]
mod system {
    use super::App;
    use std::{ffi::c_void, thread};
    use windows::{
        Win32::{
            Foundation::SIZE,
            Graphics::Gdi::{
                BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits, HBITMAP,
                ReleaseDC,
            },
            System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize, IBindCtx},
            UI::{
                Shell::{
                    BHID_EnumItems, IEnumShellItems, IShellItem, IShellItemImageFactory, SHCreateItemFromParsingName,
                    SIGDN, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING, SIIGBF_ICONONLY, ShellExecuteW,
                },
                WindowsAndMessaging::SW_SHOWNORMAL,
            },
        },
        core::{HSTRING, PCWSTR, Result},
    };

    const FOLDER: &str = "shell:AppsFolder";

    /// COM pide preparar cada hilo; uno propio evita chocar con el de la ventana.
    fn com<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
        let run = move || {
            // SAFETY: se inicia y se cierra en el mismo hilo, y `work` no conserva nada de COM.
            let ready = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
            let out = work();
            if ready {
                unsafe { CoUninitialize() };
            }
            out
        };
        thread::spawn(run).join().ok()
    }

    fn text(item: &IShellItem, kind: SIGDN) -> Result<String> {
        // SAFETY: Windows entrega una cadena suya, que se copia y se libera una sola vez.
        unsafe {
            let p = item.GetDisplayName(kind)?;
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as *const c_void));
            Ok(s)
        }
    }

    pub fn installed() -> std::result::Result<Vec<App>, String> {
        let list = || -> Result<Vec<App>> {
            let mut out = Vec::new();
            // SAFETY: llamadas COM corrientes; los objetos se liberan solos al salir.
            unsafe {
                let folder: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(FOLDER), None::<&IBindCtx>)?;
                let items: IEnumShellItems = folder.BindToHandler(None::<&IBindCtx>, &BHID_EnumItems)?;
                let mut next = [None];
                while items.Next(&mut next, None).is_ok() {
                    let Some(item) = next[0].take() else { break };
                    if let (Ok(id), Ok(name)) =
                        (text(&item, SIGDN_PARENTRELATIVEPARSING), text(&item, SIGDN_NORMALDISPLAY))
                    {
                        out.push(App { id, name });
                    }
                }
            }
            Ok(out)
        };
        let failed = || "No pude leer la lista de aplicaciones de Windows.".to_string();
        com(list).ok_or_else(failed)?.map_err(|e| format!("{} {}", failed(), e.message()))
    }

    pub fn launch(id: &str) -> std::result::Result<(), String> {
        let target = HSTRING::from(format!("{FOLDER}\\{id}"));
        let run = move || {
            // SAFETY: las cadenas viven hasta que la llamada termina.
            unsafe { ShellExecuteW(None, PCWSTR::null(), &target, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) }.0
                as usize
        };
        // Por compatibilidad histórica, hasta 32 es un error.
        if com(run).is_some_and(|code| code > 32) {
            Ok(())
        } else {
            Err("Windows no pudo abrir esa aplicación.".into())
        }
    }

    pub fn icon(id: &str, side: u32) -> Option<Vec<u8>> {
        let path = HSTRING::from(format!("{FOLDER}\\{id}"));
        com(move || {
            // SAFETY: el mapa de bits es nuestro y se libera aquí.
            unsafe {
                let f: IShellItemImageFactory = SHCreateItemFromParsingName(&path, None::<&IBindCtx>).ok()?;
                let bitmap = f.GetImage(SIZE { cx: side as i32, cy: side as i32 }, SIIGBF_ICONONLY).ok()?;
                let out = pixels(bitmap, side);
                let _ = DeleteObject(bitmap.into());
                out
            }
        })?
    }

    /// # Safety
    /// `bitmap` tiene que ser un mapa de bits válido.
    unsafe fn pixels(bitmap: HBITMAP, side: u32) -> Option<Vec<u8>> {
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: side as i32,
                biHeight: -(side as i32), // negativo: de arriba abajo
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut px = vec![0u8; (side * side * 4) as usize];
        // SAFETY: `px` mide justo lo que describe `info`.
        let lines = unsafe {
            let dc = GetDC(None);
            let n = GetDIBits(dc, bitmap, 0, side, Some(px.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
            ReleaseDC(None, dc);
            n
        };
        if lines != side as i32 {
            return None;
        }
        let opaque = px.as_chunks::<4>().0.iter().all(|p| p[3] == 0); // iconos antiguos, sin transparencia
        for p in px.as_chunks_mut::<4>().0 {
            p.swap(0, 2);
            match p[3] {
                _ if opaque => p[3] = 255,
                0 => {}
                a => (0..3).for_each(|i| p[i] = (u32::from(p[i]) * 255 / u32::from(a)).min(255) as u8),
            }
        }
        Some(px)
    }

    #[test]
    fn lee_las_aplicaciones_de_este_equipo() {
        let apps = installed().unwrap();
        assert!(!apps.is_empty() && apps.iter().all(|a| !a.id.is_empty() && !a.name.is_empty()));
        assert_eq!(apps.iter().find_map(|a| icon(&a.id, 48)).map(|i| i.len()), Some(48 * 48 * 4));
        assert!(icon("esto-no-existe-maestro", 48).is_none());
    }
}

#[test]
fn elige_la_aplicacion_que_mejor_encaja() {
    let apps = || ["Visual Studio Code", "Visual Studio Installer", "Código QR", "Spotify", "Editor de Spotify"];
    let list = || apps().iter().map(|n| App { id: n.to_string(), name: n.to_string() }).collect::<Vec<_>>();
    let pick = |q| best(q, list()).map(|a| a.name);
    assert_eq!(pick("spotify").as_deref(), Some("Spotify"));
    assert_eq!(pick("code").as_deref(), Some("Visual Studio Code"));
    assert_eq!(pick("codigo").as_deref(), Some("Código QR"));
    assert_eq!((pick("visual").as_deref(), pick("x"), pick("nada")), (Some("Visual Studio Code"), None, None));
    let keep = |id: &str, name: &str| useful(&App { id: id.into(), name: name.into() });
    assert!(keep("Spotify.exe", "Spotify") && !keep("http://a", "Web") && !keep("a.chm", "Manual"));
    assert!(!keep("x", "Desinstalar Spotify"));
}
