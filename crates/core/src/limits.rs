//! Cuánto te queda de Codex y Claude Code. No lee tokens ni gasta cuota.

use std::{
    env, fs,
    io::{self, BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};

use chrono::DateTime;
use serde_json::{Map, Value, json};

use crate::{
    tex::{Tree, find_program, is_program, path_dirs},
    when,
};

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

const CODEX_TIMEOUT: Duration = Duration::from_secs(30);
const CLOSED: &str = "Codex se cerró sin responder.";
const STRANGE: &str = "Codex respondió en un formato que no reconozco.";
/// Las dos ventanas que Claude Code entrega: nombre, minutos y etiqueta corta.
const CLAUDE_WINDOWS: [(&str, i64, &str); 2] = [("five_hour", 300, "5h"), ("seven_day", 10080, "7d")];
const CLAUDE_SOURCE: &str = "claude-code-statusline";

/// Consulta ambos a la vez. Puede tardar unos segundos.
pub fn read() -> Vec<Report> {
    thread::scope(|s| {
        let codex = s.spawn(|| {
            let dirs = path_dirs(&env::var_os("PATH").unwrap_or_default());
            let cmd = codex_command(&dirs).ok_or("No encuentro Codex en el PATH.")?;
            ask_codex(cmd, CODEX_TIMEOUT)
        });
        let claude = claude_report(&claude_files(), when::now(), crate::claude::link().on);
        let codex = Report {
            name: "Codex",
            windows: codex.join().unwrap_or_else(|_| Err("No pude consultar Codex.".into())),
            measured: None,
        };
        vec![codex, claude]
    })
}

/// Para usarlo como `statusLine` de Claude Code: recibe su JSON, guarda la cuota y devuelve la línea.
pub fn claude_status_line(json: &str) -> Option<String> {
    save_claude(json, &claude_file(), when::now())
}

// --- Codex ---

fn codex_command(dirs: &[PathBuf]) -> Option<Command> {
    dirs.iter().find_map(|dir| {
        let exe = find_program(std::slice::from_ref(dir), "codex");
        let shim = dir.join("codex.cmd");
        let mut cmd = if let Some(exe) = exe {
            Command::new(exe)
        } else if cfg!(windows) && is_program(&shim) {
            // npm deja un .cmd; llamar a Node directamente evita pasar por cmd.exe.
            let js = dir.join("node_modules/@openai/codex/bin/codex.js");
            match find_program(dirs, "node") {
                Some(node) if js.is_file() => {
                    let mut c = Command::new(node);
                    c.arg(js);
                    c
                }
                _ => Command::new(shim),
            }
        } else {
            return None;
        };
        // Desde su propia carpeta: cmd.exe busca «node» primero en la carpeta actual.
        cmd.args(["app-server", "--stdio"]).current_dir(dir);
        Some(cmd)
    })
}

fn ask_codex(mut cmd: Command, timeout: Duration) -> Result<Vec<Window>, String> {
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut tree = Tree::spawn(&mut cmd).map_err(|e| format!("No pude iniciar Codex: {e}"))?;
    let deadline = Instant::now() + timeout;
    let mut input = tree.child.stdin.take().ok_or(CLOSED)?;
    let output = tree.child.stdout.take().ok_or(CLOSED)?;
    let (tx, rx) = mpsc::channel();
    // Leer en otro hilo permite respetar el límite aunque Codex no escriba nada.
    // Termina solo: al salir de aquí muere el árbol y se cierra la tubería.
    thread::spawn(move || {
        for line in BufReader::new(output).split(b'\n').map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });

    let mut send = |msg: Value| writeln!(input, "{msg}").map_err(|_| CLOSED.to_string());
    send(json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "clientInfo": {"name": "maestro", "version": env!("CARGO_PKG_VERSION")},
        "capabilities": {"experimentalApi": true}
    }}))?;
    answer(&rx, 1, deadline)?;
    send(json!({"jsonrpc": "2.0", "method": "initialized"}))?;
    send(json!({"jsonrpc": "2.0", "id": 2, "method": "account/rateLimits/read", "params": {}}))?;
    let windows = codex_windows(&answer(&rx, 2, deadline)?);
    if windows.is_empty() {
        return Err(STRANGE.into());
    }
    Ok(windows)
}

fn answer(rx: &Receiver<Vec<u8>>, id: i64, deadline: Instant) -> Result<Value, String> {
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err("Codex no respondió a tiempo.".into());
        }
        let line = match rx.recv_timeout(left) {
            Ok(line) => line,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return Err(CLOSED.into()),
        };
        let Ok(mut msg) = serde_json::from_slice::<Value>(&line) else {
            continue;
        };
        // El servidor numera también sus propias peticiones: sin resultado ni error no es para nosotros.
        if msg["id"] != id {
            continue;
        }
        if let Some(e) = msg.get("error").filter(|e| !e.is_null()) {
            return Err(rpc_error(e["message"].as_str().unwrap_or_default()));
        }
        if let Some(result) = msg.get_mut("result") {
            return Ok(result.take());
        }
    }
}

fn rpc_error(message: &str) -> String {
    let low = message.to_lowercase();
    let auth = [
        "not logged in",
        "not authenticated",
        "unauthorized",
        "unauthorised",
        "authentication required",
        "login required",
        "please log in",
        "please sign in",
        "auth required",
    ];
    if auth.iter().any(|a| low.contains(a)) {
        return "Codex no tiene la sesión iniciada. Ejecuta: codex login".into();
    }
    match redact(message) {
        m if m.is_empty() => "Codex respondió con un error.".into(),
        m => format!("Codex respondió con un error: {m}"),
    }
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

fn codex_windows(result: &Value) -> Vec<Window> {
    let pair = |limits: &Value| {
        ["primary", "secondary"].map(|name| {
            let w = &limits[name];
            window(w, w["windowDurationMins"].as_i64())
        })
    };
    let mut found: Vec<(i64, Window)> =
        result["rateLimitsByLimitId"].as_object().into_iter().flat_map(Map::values).flat_map(pair).flatten().collect();
    if found.is_empty() {
        found = pair(&result["rateLimits"]).into_iter().flatten().collect();
    }
    found.sort_by_key(|(mins, _)| match mins {
        300 => (0, 0),
        10080 => (1, 0),
        m => (2, *m),
    });
    let mut unique: Vec<Window> = Vec::new();
    for (_, w) in found {
        // Una ventana sin estrenar se repite en varios límites con segundos de diferencia.
        let same = |u: &Window| {
            u.label == w.label
                && u.left == w.left
                && match (u.resets, w.resets) {
                    (Some(a), Some(b)) => a.abs_diff(b) < 60,
                    (a, b) => a == b,
                }
        };
        if !unique.iter().any(same) {
            unique.push(w);
        }
    }
    unique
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

    fn windows(json: Value) -> Vec<(String, u8, Option<i64>)> {
        codex_windows(&json).into_iter().map(|w| (w.label, w.left, w.resets.map(|r| r - NOW))).collect()
    }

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
    fn lee_las_ventanas_de_codex() {
        let five = json!({"usedPercent": 28, "windowDurationMins": 300, "resetsAt": NOW + 8040});
        let week = json!({"usedPercent": 59, "windowDurationMins": 10080, "resetsAt": NOW + 367200});
        let expected = [("5 horas".to_string(), 72, Some(8040)), ("Semanal".to_string(), 41, Some(367200))];
        assert_eq!(windows(json!({"rateLimits": {"primary": five, "secondary": week}})), expected);
        assert_eq!(
            windows(json!({"rateLimits": {"primary": week, "secondary": five}})),
            expected,
            "el orden depende de la duración"
        );
        assert_eq!(windows(json!({"rateLimits": {"primary": null, "secondary": week}})).len(), 1);
        assert_eq!(windows(json!({"rateLimits": {}})), []);
        assert_eq!(windows(json!({"rateLimits": null, "rateLimitsByLimitId": null})), []);

        // Los límites por id mandan, y los repetidos se juntan.
        let almost = json!({"usedPercent": 28, "windowDurationMins": 300, "resetsAt": NOW + 8041});
        let other = json!({"usedPercent": 10, "windowDurationMins": 45});
        assert_eq!(
            windows(json!({
                "rateLimits": {"primary": {"usedPercent": 90, "windowDurationMins": 300}},
                "rateLimitsByLimitId": {
                    "a": {"primary": other, "secondary": week},
                    "b": {"primary": five, "secondary": week},
                    "c": {"primary": almost, "secondary": null},
                },
            })),
            [expected[0].clone(), expected[1].clone(), ("45 min".to_string(), 90, None),]
        );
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
        assert!(rpc_error("Not logged in token=x").contains("codex login"));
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

    #[test]
    #[cfg(windows)]
    fn encuentra_codex_de_npm_sin_pasar_por_cmd() {
        let dir = temp("codex-npm");
        let dirs = [dir.clone()];
        assert!(codex_command(&dirs).is_none());
        fs::write(dir.join("codex.cmd"), "").unwrap();
        let program = |dirs: &[PathBuf]| codex_command(dirs).unwrap().get_program().to_owned();
        assert_eq!(program(&dirs), dir.join("codex.cmd"));
        let bin = dir.join("node_modules/@openai/codex/bin");
        fs::create_dir_all(&bin).unwrap();
        fs::write(bin.join("codex.js"), "").unwrap();
        fs::write(dir.join("node.exe"), "").unwrap();
        assert_eq!(program(&dirs), dir.join("node.exe"));
        fs::write(dir.join("codex.exe"), "").unwrap();
        assert_eq!(program(&dirs), dir.join("codex.exe"));
        fs::remove_dir_all(dir).unwrap();
    }

    const FAKE: &str = "MAESTRO_PRUEBA_CODEX";

    /// No prueba nada por sí sola: `habla_con_codex` relanza este ejecutable como un Codex falso.
    #[test]
    fn codex_falso() {
        let Ok(mode) = env::var(FAKE) else { return };
        for line in io::stdin().lines() {
            let msg: Value = serde_json::from_str(&line.unwrap()).unwrap();
            let id = &msg["id"];
            // El salto inicial separa la respuesta de lo que imprime el arnés de pruebas.
            match msg["method"].as_str().unwrap() {
                "initialize" => println!("\n{}", json!({"id": id, "result": {}})),
                "account/rateLimits/read" if mode == "bien" => println!(
                    "aviso\n{}\n{}",
                    json!({"id": 2, "method": "pregunta/del/servidor"}),
                    json!({"id": id, "result": {"rateLimits": {
                        "primary": {"usedPercent": 28, "windowDurationMins": 300, "resetsAt": NOW}
                    }}})
                ),
                "account/rateLimits/read" if mode == "error" => {
                    println!("{}", json!({"id": id, "error": {"message": "falló token=SECRETO"}}))
                }
                "account/rateLimits/read" if mode == "cierra" => return,
                _ => {}
            }
        }
    }

    #[test]
    fn habla_con_codex() {
        let ask = |mode: &str, secs| {
            let mut cmd = Command::new(env::current_exe().unwrap());
            cmd.args(["--exact", "limits::tests::codex_falso", "--nocapture"]).env(FAKE, mode);
            ask_codex(cmd, Duration::from_secs(secs))
        };
        assert_eq!(ask("bien", 20), Ok(vec![Window { label: "5 horas".into(), left: 72, resets: Some(NOW) }]));
        let error = ask("error", 20).unwrap_err();
        assert!(error.contains("[redactado]") && !error.contains("SECRETO"));
        assert_eq!(ask("cierra", 20), Err(CLOSED.into()));
        let start = Instant::now();
        assert!(ask("calla", 2).unwrap_err().contains("a tiempo"));
        assert!(start.elapsed() < Duration::from_secs(10));
    }
}
