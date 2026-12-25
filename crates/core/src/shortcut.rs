//! Ctrl + Alt + una letra abre Maestro desde cualquier sitio.
//! Es la tecla del acceso directo del menú Inicio: la vigila Windows y Maestro no gasta nada cerrado.

pub const AVAILABLE: bool = cfg!(windows);

/// Sin Q ni E: Windows trata AltGr como Ctrl + Alt, y con ellas se escriben @ y €.
pub fn parse(s: &str) -> Option<char> {
    let mut c = s.chars();
    let key = c.next()?.to_ascii_uppercase();
    (c.next().is_none() && key.is_ascii_uppercase() && !matches!(key, 'E' | 'Q')).then_some(key)
}

pub fn name(key: char) -> String {
    format!("Ctrl + Alt + {key}")
}

pub use system::{get, give_to, set};

#[cfg(not(windows))]
mod system {
    pub fn get() -> Option<char> {
        None
    }
    pub fn give_to(_: isize) {}
    pub fn set(_: Option<char>) -> Result<(), String> {
        Err("El atajo lo pone Maestro solo en Windows. En tu sistema, créalo en los ajustes de teclado.".into())
    }
}

#[cfg(windows)]
mod system {
    use crate::{store, system::com};
    use std::{env, path::PathBuf};
    use windows::{
        Win32::{
            Foundation::{HWND, LPARAM, WPARAM},
            System::{
                Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ, STGM_READWRITE},
                Threading::GetCurrentThreadId,
            },
            UI::{
                Controls::{HOTKEYF_ALT, HOTKEYF_CONTROL},
                Shell::{IShellLinkW, SHCNE_UPDATEITEM, SHCNF_PATHW, SHChangeNotify, ShellLink},
                WindowsAndMessaging::{EnumThreadWindows, SendMessageW, WM_GETHOTKEY, WM_SETHOTKEY},
            },
        },
        core::{BOOL, HSTRING, Interface, Result},
    };

    const CTRL_ALT: u16 = ((HOTKEYF_CONTROL | HOTKEYF_ALT) << 8) as u16;

    /// El que crea el instalador. Con MAESTRO_HOME, uno aparte: las pruebas no tocan el menú Inicio.
    fn link() -> PathBuf {
        match env::var_os("APPDATA").filter(|_| env::var_os("MAESTRO_HOME").is_none()) {
            Some(d) => PathBuf::from(d).join(r"Microsoft\Windows\Start Menu\Programs\Maestro.lnk"),
            None => store::home().join("Maestro.lnk"),
        }
    }

    /// Windows da el atajo a la primera ventana que crea el programa, y la de Tauri es una interna
    /// que no se ve. Se le pasa a la de verdad: si no, repetir el atajo no la trae al frente.
    pub fn give_to(window: isize) {
        unsafe extern "system" fn pass(from: HWND, to: LPARAM) -> BOOL {
            let to = HWND(to.0 as *mut _);
            // SAFETY: son ventanas de este mismo hilo y los mensajes solo llevan números.
            unsafe {
                let key = SendMessageW(from, WM_GETHOTKEY, None, None).0 as usize;
                if key != 0 && from != to {
                    SendMessageW(from, WM_SETHOTKEY, Some(WPARAM(0)), None);
                    SendMessageW(to, WM_SETHOTKEY, Some(WPARAM(key)), None);
                }
            }
            true.into()
        }
        // SAFETY: `pass` solo se usa durante la llamada.
        unsafe {
            let _ = EnumThreadWindows(GetCurrentThreadId(), Some(pass), LPARAM(window));
        }
    }

    pub fn get() -> Option<char> {
        let path = link();
        if !path.is_file() {
            return None;
        }
        let read = move || -> Result<u16> {
            // SAFETY: llamadas COM corrientes sobre un objeto propio.
            unsafe {
                let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                l.cast::<IPersistFile>()?.Load(&HSTRING::from(path.as_path()), STGM_READ)?;
                l.GetHotkey()
            }
        };
        let key = com(read)?.ok()?;
        super::parse(&char::from(key as u8).to_string()).filter(|_| key & 0xff00 == CTRL_ALT)
    }

    pub fn set(key: Option<char>) -> std::result::Result<(), String> {
        let path = link();
        if key.is_none() && !path.is_file() {
            return Ok(());
        }
        let app = env::current_exe().map_err(|e| e.to_string())?.with_file_name("maestro-app.exe");
        let write = move || -> Result<()> {
            let file = HSTRING::from(path.as_path());
            // SAFETY: las cadenas viven hasta el final del bloque.
            unsafe {
                let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                let disk: IPersistFile = l.cast()?;
                if path.is_file() {
                    disk.Load(&file, STGM_READWRITE)?;
                } else {
                    l.SetPath(&HSTRING::from(app.as_path()))?;
                }
                l.SetHotkey(key.map_or(0, |k| CTRL_ALT | k as u16))?;
                disk.Save(&file, true)?;
                SHChangeNotify(SHCNE_UPDATEITEM, SHCNF_PATHW, Some(file.as_ptr().cast()), None);
            }
            Ok(())
        };
        let failed = "No pude guardar el atajo en el menú Inicio.";
        com(write).ok_or(failed)?.map_err(|e| format!("{failed} {}", e.message()))
    }
}

#[test]
fn solo_una_letra() {
    assert_eq!((parse("m"), parse("Z")), (Some('M'), Some('Z')));
    assert_eq!((parse("ñ"), parse("mm"), parse("1"), parse("q")), (None, None, None, None));
}
