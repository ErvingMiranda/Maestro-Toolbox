//! Conecta Maestro con la línea de estado de Claude Code, la única vía admitida para leer la cuota sin gastarla.
//! Solo admite una orden: si ya había otra, Maestro la encadena en lugar de quitarla.

use serde_json::{Value, json};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const MARK: &str = " estado-claude";

#[derive(Debug, PartialEq, serde::Serialize)]
pub struct Link {
    pub on: bool,
    /// La orden de otro programa que ya ocupa la línea de estado.
    pub other: Option<String>,
}

pub fn link() -> Link {
    match current(&read(&settings_file()).unwrap_or_default()) {
        Some(c) if c.contains(MARK) => Link { on: true, other: previous(&c) },
        other => Link { on: false, other },
    }
}

pub fn connect() -> Result<(), String> {
    change(&settings_file(), &program(), true)
}

pub fn disconnect() -> Result<(), String> {
    change(&settings_file(), &program(), false)
}

/// Pasa el mismo JSON a la línea de estado que ya había y devuelve lo que responda.
pub fn forward(program: &str, json: &str) -> Option<String> {
    let mut child = Command::new(std::path::absolute(program).ok()?)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    // Si no quiere leerlo todo, no es un fallo de Maestro.
    let _ = child.stdin.take()?.write_all(json.as_bytes());
    let out = String::from_utf8_lossy(&child.wait_with_output().ok()?.stdout).trim_end().to_string();
    (!out.is_empty()).then_some(out)
}

fn settings_file() -> PathBuf {
    let home = || env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default();
    let dir = env::var_os("CLAUDE_CONFIG_DIR").map_or_else(|| PathBuf::from(home()).join(".claude"), PathBuf::from);
    dir.join("settings.json")
}

/// El `mst` que acompaña a este programa. Con espacios en la ruta, el del PATH: las shells no la entrecomillan igual.
fn program() -> String {
    let name = if cfg!(windows) { "mst.exe" } else { "mst" };
    let near = env::current_exe().ok().and_then(|e| Some(e.parent()?.join(name))).filter(|p| p.is_file());
    let near = near.map(|p| p.to_string_lossy().replace('\\', "/")).filter(|p| !p.contains(' '));
    near.unwrap_or_else(|| "mst".into())
}

fn read(file: &Path) -> Result<Value, String> {
    if !file.exists() {
        return Ok(json!({}));
    }
    let text = fs::read_to_string(file).map_err(|e| format!("No pude leer {}: {e}", file.display()))?;
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_default();
    if v.is_object() { Ok(v) } else { Err(format!("No entiendo {}, así que no lo toqué.", file.display())) }
}

fn current(settings: &Value) -> Option<String> {
    settings["statusLine"]["command"].as_str().map(str::trim).filter(|c| !c.is_empty()).map(Into::into)
}

/// Lo que Maestro encadenó: va entre comillas detrás de su propia orden.
fn previous(command: &str) -> Option<String> {
    Some(command.split_once(MARK)?.1.trim().trim_matches('"').to_string()).filter(|p| !p.is_empty())
}

fn change(file: &Path, mst: &str, on: bool) -> Result<(), String> {
    let mut settings = read(file)?;
    let now = current(&settings);
    if now.as_ref().is_some_and(|c| c.contains(MARK)) == on {
        return Ok(());
    }
    let next = match (&now, on) {
        (None, _) => Some(format!("{mst}{MARK}")),
        (Some(c), false) => previous(c),
        (Some(c), true) => {
            // Encadenar una orden con argumentos obligaría a pasar por una shell.
            let path = c.trim_matches('"');
            if path.contains('"') || !Path::new(path).is_file() {
                return Err(format!(
                    "Claude Code ya usa otra línea de estado que no sé encadenar, así que no la toqué: {c}"
                ));
            }
            Some(format!("{mst}{MARK} \"{path}\""))
        }
    };
    match next {
        Some(c) if settings["statusLine"].is_object() => settings["statusLine"]["command"] = c.into(),
        Some(c) => settings["statusLine"] = json!({"type": "command", "command": c}),
        None => {
            settings.as_object_mut().map(|s| s.shift_remove("statusLine"));
        }
    }
    let error = |e: std::io::Error| format!("No pude cambiar {}: {e}", file.display());
    if file.exists() {
        fs::copy(file, file.with_extension("json.antes-de-maestro")).map_err(error)?;
    }
    let text = serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())? + "\n";
    crate::limits::write_atomic(file, &text).map_err(error)
}

#[test]
fn se_encadena_y_se_quita_sin_dejar_rastro() {
    let dir = env::temp_dir().join(format!("maestro-claude-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("settings.json");
    let other = dir.join("otra línea.cmd");
    fs::write(&other, "").unwrap();
    let get = || serde_json::from_str::<Value>(&fs::read_to_string(&file).unwrap()).unwrap();

    // Sin línea de estado previa.
    change(&file, "mst", true).unwrap();
    assert_eq!(get()["statusLine"], json!({"type": "command", "command": "mst estado-claude"}));
    change(&file, "mst", false).unwrap();
    assert_eq!(get(), json!({}));

    // Con la de otro programa: se conserva y vuelve a su sitio.
    let before = json!({"theme": "dark", "statusLine": {"type": "command", "command": other, "padding": 0}, "z": 1.50});
    fs::write(&file, before.to_string()).unwrap();
    change(&file, "mst", true).unwrap();
    change(&file, "mst", true).unwrap();
    let command = get()["statusLine"]["command"].as_str().unwrap().to_string();
    assert_eq!(previous(&command).as_deref(), other.to_str());
    assert_eq!(command.matches(MARK).count(), 1);
    change(&file, "mst", false).unwrap();
    assert_eq!(get(), before);

    // Lo que no se entiende no se toca.
    for text in [r#"{"statusLine":{"command":"node x.js | cat"}}"#, "{roto", "[]"] {
        fs::write(&file, text).unwrap();
        assert!(change(&file, "mst", true).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), text);
    }
    fs::remove_dir_all(dir).unwrap();
}
