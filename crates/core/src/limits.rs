//! Cuánto te queda de los agentes que tengas instalados. No lee tokens ni gasta cuota.

mod agents;

use std::{
    env, fs, io,
    path::{Path, PathBuf},
    thread,
};

use chrono::DateTime;
use serde_json::{Map, Value, json};

use crate::{tex::path_dirs, when};

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Window {
    pub label: String,
    /// Porcentaje disponible, 0 a 100.
    pub left: u8,
    /// Segundos Unix.
    pub resets: Option<i64>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct Report {
    pub name: &'static str,
    /// `Err` lleva una explicación breve y útil.
    pub windows: Result<Vec<Window>, String>,
    /// Cuándo se midió, si no es de ahora mismo.
    pub measured: Option<i64>,
}

/// Los que Maestro conoce, en el orden en que se muestran.
const AGENTS: [&str; 7] = ["Codex", "Claude", "Antigravity", "Copilot", "Grok Build", "Cursor", "Gemini CLI"];
/// Las dos ventanas que Claude Code entrega: nombre, minutos y etiqueta corta.
const CLAUDE_WINDOWS: [(&str, i64, &str); 2] = [("five_hour", 300, "5h"), ("seven_day", 10080, "7d")];
const CLAUDE_SOURCE: &str = "claude-code-statusline";

/// Los que hay en este equipo. No arranca ninguno.
pub fn installed() -> Vec<&'static str> {
    let dirs = dirs();
    let has = |name: &str| match name {
        "Claude" => {
            agents::command(name, &dirs).is_some()
                || crate::claude::link().on
                || claude_files().iter().any(|f| f.is_file())
        }
        // Grok Build ya da la cuota que comparte con Cursor.
        "Cursor" => agents::command(name, &dirs).is_some() && agents::command("Grok Build", &dirs).is_none(),
        _ => agents::command(name, &dirs).is_some(),
    };
    AGENTS.into_iter().filter(|a| has(a)).collect()
}

/// Consulta uno. Arranca su programa, así que puede tardar.
pub fn read_one(name: &str) -> Option<Report> {
    let name = AGENTS.into_iter().find(|a| *a == name)?;
    if name == "Claude" {
        return Some(claude_report(&claude_files(), when::now(), crate::claude::link().on));
    }
    let windows = agents::command(name, &dirs())
        .ok_or_else(|| format!("Ya no encuentro {name} en este equipo."))
        .and_then(|cmd| agents::ask(name, cmd));
    Some(Report { name, windows, measured: None })
}

/// Consulta todos a la vez.
pub fn read() -> Vec<Report> {
    thread::scope(|s| {
        let asked: Vec<_> = installed().into_iter().map(|a| s.spawn(move || read_one(a))).collect();
        asked.into_iter().filter_map(|t| t.join().ok()?).collect()
    })
}

/// El PATH y las carpetas de los instaladores: una ventana abierta desde el menú no siempre hereda el de la terminal.
fn dirs() -> Vec<PathBuf> {
    let home = env::home_dir().unwrap_or_default();
    let mut dirs = path_dirs(&env::var_os("PATH").unwrap_or_default());
    let grok = env::var_os("GROK_HOME").map_or_else(|| home.join(".grok"), PathBuf::from);
    dirs.extend([home.join(".local/bin"), grok.join("bin")]);
    dirs.extend(env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("agy/bin")));
    dirs
}

/// Para usarlo como `statusLine` de Claude Code: recibe su JSON, guarda la cuota y devuelve la línea.
pub fn claude_status_line(json: &str) -> Option<String> {
    save_claude(json, &claude_file(), when::now())
}

/// Prefiere tapar de más: esto solo se usa en mensajes de error.
fn redact(text: &str) -> String {
    const NAMES: [&str; 8] = ["token", "key", "secret", "session", "password", "auth", "cookie", "bearer"];
    const HIDDEN: &str = "[redactado]";
    let clean: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let is_sep = |c: char| c == '=' || c == ':';
    let mut out: Vec<&str> = Vec::new();
    let mut hide_next = false;
    let mut words = clean.split_whitespace().peekable();
    while let Some(word) = words.next() {
        let low = word.to_lowercase();
        let bearer = low.trim_matches(|c: char| !c.is_alphanumeric()) == "bearer";
        if word.chars().all(is_sep) {
            out.push(word);
            continue;
        }
        let named = NAMES.iter().any(|n| low.contains(n));
        // «token=x» lleva el valor dentro; «token: x» y «token = x», en la palabra siguiente.
        let ends_open = word.ends_with(is_sep);
        let next_is_value = bearer || named && (ends_open || words.peek().is_some_and(|w| w.starts_with(is_sep)));
        let looks_secret = word.split(|c: char| !(c.is_alphanumeric() || "-_.+/".contains(c))).any(|p| {
            p.to_lowercase().starts_with("sk-")
                || p.len() >= 20 && p.bytes().any(|b| b.is_ascii_digit()) && p.bytes().any(|b| b.is_ascii_alphabetic())
        });
        let hide = hide_next || looks_secret || named && !ends_open && word.contains(is_sep);
        out.push(if hide { HIDDEN } else { word });
        hide_next = next_is_value;
    }
    out.join(" ").chars().take(140).collect()
}

// --- Claude ---

fn claude_file() -> PathBuf {
    crate::store::home().join("claude-limits.json")
}

/// La segunda es la que dejaba la versión en PowerShell; solo se lee.
fn claude_files() -> Vec<PathBuf> {
    let old = env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Maestro/state/claude-rate-limits.json"));
    [Some(claude_file()), old].into_iter().flatten().collect()
}

fn claude_report(files: &[PathBuf], now: i64, linked: bool) -> Report {
    let readings: Vec<(i64, Vec<Window>)> =
        files.iter().filter_map(|f| parse_claude(&fs::read_to_string(f).ok()?, now)).collect();
    let expired = !readings.is_empty();
    let current = readings.into_iter().filter(|(_, w)| !w.is_empty()).max_by_key(|(measured, _)| *measured);
    let (windows, measured) = match current {
        Some((measured, windows)) => (Ok(windows), Some(measured)),
        None if expired => (
            Err("La última lectura ya caducó. Se renueva cuando Claude Code responda en una terminal; mientras tanto, usa /usage en Claude.".into()),
            None,
        ),
        None if linked => (
            Err("Conectado. La cuota llegará con la próxima respuesta de Claude Code en una terminal. Mientras tanto, usa /usage en Claude.".into()),
            None,
        ),
        None => (
            Err("Todavía no hay lectura de Claude Code. Conéctalo con «mst conectar claude» o en Límites, y llegará con su próxima respuesta en una terminal. Mientras tanto, usa /usage en Claude.".into()),
            None,
        ),
    };
    Report { name: "Claude", windows, measured }
}

/// Las ventanas que ya reiniciaron se descartan: su porcentaje no dice nada.
fn parse_claude(text: &str, now: i64) -> Option<(i64, Vec<Window>)> {
    let data: Value = serde_json::from_str(text).ok()?;
    if data["version"] != 1 || data["source"] != CLAUDE_SOURCE {
        return None;
    }
    let measured = instant(&data["measured_utc"])?.min(now);
    let windows = CLAUDE_WINDOWS
        .iter()
        .filter_map(|(name, mins, _)| window(&data["windows"][name], Some(*mins)))
        .map(|(_, w)| w)
        .filter(|w| w.resets.is_some_and(|r| r > now))
        .collect();
    Some((measured, windows))
}

/// Guarda solo porcentajes y reinicios: la sesión, las rutas y el resto del JSON se descartan.
fn save_claude(json: &str, file: &Path, now: i64) -> Option<String> {
    let data: Value = serde_json::from_str(json).ok()?;
    let mut windows = Map::new();
    let mut line = Vec::new();
    for (name, mins, short) in CLAUDE_WINDOWS {
        let raw = &data["rate_limits"][name];
        if let (Some(used), Some((_, w))) = (number(&raw["used_percentage"]), window(raw, Some(mins)))
            && let Some(resets) = w.resets
        {
            windows.insert(name.into(), json!({"used_percentage": used, "resets_at": resets}));
            line.push(format!("{short} {}% libre", w.left));
        }
    }
    // Sin dato no se escribe nada: mejor la lectura anterior que un cero inventado.
    if windows.is_empty() {
        return None;
    }
    let snapshot = json!({
        "version": 1,
        "source": CLAUDE_SOURCE,
        "measured_utc": DateTime::from_timestamp(now, 0)?.to_rfc3339(),
        "windows": windows,
    });
    // La línea sirve aunque no se pueda guardar, y aquí no hay dónde avisar.
    let _ = write_atomic(file, &snapshot.to_string());
    Some(format!("Claude {}", line.join(" | ")))
}

pub(crate) fn write_atomic(file: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = file.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&tmp, text).and_then(|()| fs::rename(&tmp, file)).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

// --- Común ---

/// Devuelve también los minutos, que sirven para ordenar.
fn window(raw: &Value, mins: Option<i64>) -> Option<(i64, Window)> {
    let used = ["usedPercent", "used_percentage"].iter().find_map(|k| number(&raw[k]))?;
    let resets = ["resetsAt", "resets_at"].iter().find_map(|k| instant(&raw[k]));
    let window = Window { label: label(mins), left: (100.0 - used).clamp(0.0, 100.0).round() as u8, resets };
    Some((mins.unwrap_or(0), window))
}

fn label(mins: Option<i64>) -> String {
    match mins {
        None => "Ventana".into(),
        Some(300) => "5 horas".into(),
        Some(10080) => "Semanal".into(),
        Some(m) if m >= 1440 && m % 1440 == 0 => format!("{} d", m / 1440),
        Some(m) if (60..1440).contains(&m) && m % 60 == 0 => format!("{} h", m / 60),
        Some(m) => format!("{m} min"),
    }
}

fn number(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str()?.trim().parse().ok()).filter(|n| n.is_finite())
}

/// Segundos, milisegundos o fecha ISO. Lo que no sea una fecha posible queda como desconocido.
fn instant(v: &Value) -> Option<i64> {
    let n = match v.as_str() {
        Some(s) => s.parse().ok().or_else(|| Some(DateTime::parse_from_rfc3339(s).ok()?.timestamp()))?,
        None => v.as_i64().or_else(|| v.as_f64().map(|f| f as i64))?,
    };
    let secs = if n > 100_000_000_000 { n / 1000 } else { n };
    (secs >= 0 && DateTime::from_timestamp(secs, 0).is_some()).then_some(secs)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_791_741_600;

    fn temp(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("maestro-prueba-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn porcentajes_etiquetas_y_fechas() {
        let left = |used: Value| window(&json!({"usedPercent": used}), None).map(|(_, w)| w.left);
        assert_eq!(left(json!(28)), Some(72));
        assert_eq!(left(json!("28")), Some(72));
        assert_eq!(left(json!(140)), Some(0));
        assert_eq!(left(json!(-5)), Some(100));
        assert_eq!(left(json!(23.5)), Some(77));
        for bad in [json!("NaN"), json!("Infinity"), json!(null), json!({})] {
            assert_eq!(left(bad), None);
        }
        let labels = [300, 10080, 45, 60, 1440, 2880, 90, 0].map(|m| label(Some(m)));
        assert_eq!(labels, ["5 horas", "Semanal", "45 min", "1 h", "1 d", "2 d", "90 min", "0 min"]);
        assert_eq!(label(None), "Ventana");
        for v in [
            json!(NOW),
            json!(NOW * 1000),
            json!(NOW.to_string()),
            json!("2026-10-11T18:00:00.0000000Z"),
            json!("2026-10-11T12:00:00-06:00"),
        ] {
            assert_eq!(instant(&v), Some(NOW), "{v}");
        }
        for v in [json!(-1), json!("mañana"), json!(1e300), json!(i64::MAX), json!(null)] {
            assert_eq!(instant(&v), None, "{v}");
        }
    }

    #[test]
    fn no_deja_secretos_en_los_errores() {
        for text in [
            "fallo token=SECRETO1 bearer SECRETO2",
            "Authorization: Bearer SECRETO1",
            "api_key = SECRETO1 y \"access_token\": \"SECRETO2\"",
            "api-key: SECRETO1",
            "sessionId =SECRETO1",
            "usó sk-SECRETO1",
            "(sk-proj-SECRETO1)",
            "falló eyJhbGciOiJIUzI1NiJ9.SECRETO1",
            "https://api.example.test/?key=SECRETO1",
        ] {
            let shown = redact(text);
            assert!(!shown.contains("SECRETO"), "{text} -> {shown}");
            assert!(shown.contains("[redactado]"), "{text} -> {shown}");
        }
        assert_eq!(redact("no\u{1b}[31m  hay\nred"), "no [31m hay red");
        assert_eq!(redact(&"a ".repeat(400)).chars().count(), 140);
        assert!(agents::rpc_error("Codex", "codex login", "Not logged in token=x").contains("codex login"));
    }

    #[test]
    fn claude_guarda_y_lee_solo_la_cuota() {
        let dir = temp("limites");
        let file = dir.join("nueva/claude-limits.json");
        let line = save_claude(
            &json!({
                "session_id": "sess-privada", "cwd": "C:/privado", "model": {"id": "x"},
                "rate_limits": {
                    "five_hour": {"used_percentage": 23.5, "resets_at": NOW + 8040},
                    "seven_day": {"used_percentage": 41, "resets_at": NOW + 367200},
                },
            })
            .to_string(),
            &file,
            NOW,
        );
        assert_eq!(line.as_deref(), Some("Claude 5h 77% libre | 7d 59% libre"));
        let stored = fs::read_to_string(&file).unwrap();
        assert!(!stored.contains("priva") && !stored.contains("model"), "{stored}");
        assert_eq!(fs::read_dir(file.parent().unwrap()).unwrap().count(), 1);

        let old = dir.join("vieja.json");
        let files = [file.clone(), old.clone()];
        let seen = |now| {
            let r = claude_report(&files, now, false);
            (r.windows.map(|w| w.len()), r.measured)
        };
        assert_eq!(seen(NOW + 60), (Ok(2), Some(NOW)));
        assert_eq!(seen(NOW + 8040), (Ok(1), Some(NOW)), "la de 5 horas reinició");
        let (expired, measured) = seen(NOW + 367200);
        assert!(expired.unwrap_err().contains("caducó") && measured.is_none());

        // Sin dato no se pisa la lectura anterior.
        for silent in ["", "{}", r#"{"rate_limits":{"five_hour":{"used_percentage":3}}}"#] {
            assert_eq!(save_claude(silent, &file, NOW + 9), None);
        }
        assert_eq!(fs::read_to_string(&file).unwrap(), stored);

        // La lectura de la versión anterior vale si es más reciente.
        fs::write(
            &old,
            r#"{"version":1,"source":"claude-code-statusline","measured_utc":"2026-10-11T18:05:00.1234567Z",
               "windows":{"seven_day":{"used_percentage":50.0,"resets_at":1799999999}}}"#,
        )
        .unwrap();
        assert_eq!(seen(NOW + 600), (Ok(1), Some(NOW + 300)));

        fs::write(&file, "{roto").unwrap();
        fs::write(&old, r#"{"version":1,"source":"otro","measured_utc":"x"}"#).unwrap();
        let none = seen(NOW).0.unwrap_err();
        assert!(none.contains("/usage") && none.contains("mst conectar claude"));
        let linked = claude_report(&[], 0, true).windows.unwrap_err();
        assert!(linked.starts_with("Conectado") && linked.contains("/usage"), "{linked}");
        fs::remove_dir_all(dir).unwrap();
    }
}
