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

pub use system::{get, set};

#[cfg(not(windows))]
mod system {
    pub fn get() -> Option<char> {
        None
    }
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
            System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ, STGM_READWRITE},
            UI::{
                Controls::{HOTKEYF_ALT, HOTKEYF_CONTROL},
                Shell::{IShellLinkW, SHCNE_UPDATEITEM, SHCNF_PATHW, SHChangeNotify, ShellLink},
            },
        },
        core::{HSTRING, Interface, Result},
    };

    const CTRL_ALT: u16 = ((HOTKEYF_CONTROL | HOTKEYF_ALT) << 8) as u16;

    /// El que crea el instalador. Con MAESTRO_HOME, uno aparte: las pruebas no tocan el menú Inicio.
    fn link() -> PathBuf {
        match env::var_os("APPDATA").filter(|_| env::var_os("MAESTRO_HOME").is_none()) {
            Some(d) => PathBuf::from(d).join(r"Microsoft\Windows\Start Menu\Programs\Maestro.lnk"),
            None => store::home().join("Maestro.lnk"),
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
