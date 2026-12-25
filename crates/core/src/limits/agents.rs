//! Cómo se le pregunta a cada agente. Siempre es su propio programa el que usa su sesión: aquí no se leen tokens.

use std::{
    io::{self, BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};

use chrono::{DateTime, Datelike, TimeZone, Utc};
use serde_json::{Map, Value, json};

use super::{Window, instant, number, redact, window};
use crate::tex::{Tree, find_program, is_program};

type Answer = Result<Vec<Window>, String>;

/// El primer arranque de algunos agentes tarda más de medio minuto.
const TIMEOUT: Duration = Duration::from_secs(60);
const MAX_OUTPUT: u64 = 1 << 20;

/// El programa de un agente. Los que se instalan con npm traen también la ruta de su script.
pub(super) fn command(name: &str, dirs: &[PathBuf]) -> Option<Command> {
    match name {
        "Codex" => program(dirs, "codex", "@openai/codex/bin/codex.js"),
        "Claude" => program(dirs, "claude", ""),
        "Copilot" => {
            // VS Code deja en el PATH un `copilot` que solo sirve para instalar el de verdad.
            let real = |d: &&PathBuf| !d.ends_with("copilot-shim") && !d.to_string_lossy().contains("copilot-chat");
            let dirs: Vec<PathBuf> = dirs.iter().filter(real).cloned().collect();
            program(&dirs, "copilot", "@github/copilot/npm-loader.js")
        }
        // Solo el ejecutable: el editor Antigravity trae un `agy.cmd` que abriría una ventana.
        "Antigravity" => find_program(dirs, "agy").map(Command::new),
        "Grok Build" => find_program(dirs, "grok").map(Command::new),
        "Cursor" => ["cursor", "cursor-agent"].iter().find_map(|n| program(dirs, n, "")),
        "Gemini CLI" => program(dirs, "gemini", ""),
        _ => None,
    }
}

pub(super) fn ask(name: &str, cmd: Command) -> Answer {
    match name {
        "Codex" => codex(cmd, TIMEOUT),
        "Copilot" => copilot(cmd, TIMEOUT),
        "Antigravity" => antigravity(cmd.get_program().as_ref()),
        "Grok Build" => grok(cmd.get_program().as_ref()),
        "Cursor" => Err("El editor no deja consultar su cuota desde fuera. Mírala en sus ajustes o en grok.com/dashboard/usage. Grok Build, su programa de terminal, sí la comparte.".into()),
        "Gemini CLI" => Err("Solo enseña su cuota por dentro: escribe /stats model en Gemini CLI.".into()),
        _ => Err("No sé consultar este agente.".into()),
    }
}

fn program(dirs: &[PathBuf], name: &str, script: &str) -> Option<Command> {
    dirs.iter().find_map(|dir| {
        let shim = dir.join(format!("{name}.cmd"));
        let mut cmd = if let Some(exe) = find_program(std::slice::from_ref(dir), name) {
            Command::new(exe)
        } else if cfg!(windows) && is_program(&shim) {
            // npm deja un .cmd; llamar a Node directamente evita pasar por cmd.exe.
            let js = dir.join("node_modules").join(script);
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
        cmd.current_dir(dir);
        Some(cmd)
    })
}

// --- Codex y Copilot: una conversación JSON-RPC ---

fn codex(mut cmd: Command, timeout: Duration) -> Answer {
    cmd.args(["app-server", "--stdio"]);
    let mut rpc = Rpc::start(cmd, "Codex", "codex login", false, timeout)?;
    rpc.ask(
        "initialize",
        json!({
            "clientInfo": {"name": "maestro", "version": env!("CARGO_PKG_VERSION")},
            "capabilities": {"experimentalApi": true}
        }),
    )?;
    rpc.send(json!({"jsonrpc": "2.0", "method": "initialized"}))?;
    known("Codex", codex_windows(&rpc.ask("account/rateLimits/read", json!({}))?))
}

fn copilot(mut cmd: Command, timeout: Duration) -> Answer {
    cmd.args(["--headless", "--no-auto-update", "--log-level", "error", "--stdio"]);
    let mut rpc = Rpc::start(cmd, "Copilot", "copilot login", true, timeout)?;
    rpc.ask("connect", json!({}))?;
    let quota = rpc.ask("account.getQuota", json!({}))?;
    let windows = copilot_windows(&quota, Utc::now());
    if windows.is_empty() && quota["quotaSnapshots"].as_object().is_some_and(|q| !q.is_empty()) {
        return Err("Tu plan de Copilot no tiene un límite mensual que mostrar.".into());
    }
    known("Copilot", windows)
}

fn known(name: &str, windows: Vec<Window>) -> Answer {
    if windows.is_empty() { Err(format!("{name} respondió en un formato que no reconozco.")) } else { Ok(windows) }
}

struct Rpc {
    name: &'static str,
    login: &'static str,
    /// Copilot separa los mensajes con cabeceras, como los servidores de lenguaje; Codex, con saltos de línea.
    headers: bool,
    input: ChildStdin,
    messages: Receiver<Vec<u8>>,
    deadline: Instant,
    last: i64,
    /// Al soltarlo muere el agente con todo lo que abrió.
    _tree: Tree,
}

impl Rpc {
    fn start(
        mut cmd: Command,
        name: &'static str,
        login: &'static str,
        headers: bool,
        timeout: Duration,
    ) -> Result<Self, String> {
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut tree = Tree::spawn(&mut cmd).map_err(|e| format!("No pude iniciar {name}: {e}"))?;
        let input = tree.child.stdin.take().ok_or_else(|| closed(name))?;
        let mut output = BufReader::new(tree.child.stdout.take().ok_or_else(|| closed(name))?);
        let (tx, messages) = mpsc::channel();
        // Leer en otro hilo permite respetar el límite aunque el agente no escriba nada.
        // Termina solo: al salir de aquí muere el árbol y se cierra la tubería.
        thread::spawn(move || {
            while let Ok(Some(m)) = if headers { framed(&mut output) } else { line(&mut output) } {
                if tx.send(m).is_err() {
                    break;
                }
            }
        });
        Ok(Rpc { name, login, headers, input, messages, deadline: Instant::now() + timeout, last: 0, _tree: tree })
    }

    fn send(&mut self, msg: Value) -> Result<(), String> {
        let body = msg.to_string();
        let sent = if self.headers {
            write!(self.input, "Content-Length: {}\r\n\r\n{body}", body.len())
        } else {
            writeln!(self.input, "{body}")
        };
        sent.and_then(|()| self.input.flush()).map_err(|_| closed(self.name))
    }

    fn ask(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.last += 1;
        self.send(json!({"jsonrpc": "2.0", "id": self.last, "method": method, "params": params}))?;
        loop {
            let left = self.deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(format!("{} no respondió a tiempo.", self.name));
            }
            let bytes = match self.messages.recv_timeout(left) {
                Ok(bytes) => bytes,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return Err(closed(self.name)),
            };
            let Ok(mut msg) = serde_json::from_slice::<Value>(&bytes) else {
                continue;
            };
            // El agente numera también sus propias peticiones: sin resultado ni error no es para nosotros.
            if msg["id"] != self.last {
                continue;
            }
            if let Some(e) = msg.get("error").filter(|e| !e.is_null()) {
                return Err(rpc_error(self.name, self.login, e["message"].as_str().unwrap_or_default()));
            }
            if let Some(result) = msg.get_mut("result") {
                return Ok(result.take());
            }
        }
    }
}

fn closed(name: &str) -> String {
    format!("{name} se cerró sin responder.")
}

fn line(r: &mut impl BufRead) -> io::Result<Option<Vec<u8>>> {
    let mut line = Vec::new();
    Ok((r.read_until(b'\n', &mut line)? > 0).then_some(line))
}

fn framed(r: &mut impl BufRead) -> io::Result<Option<Vec<u8>>> {
    let mut size = None;
    while let Some(header) = line(r)? {
        let header = String::from_utf8_lossy(&header).trim().to_lowercase();
        if let Some(n) = header.strip_prefix("content-length:") {
            size = n.trim().parse::<u64>().ok().filter(|n| *n <= MAX_OUTPUT);
        } else if let (true, Some(n)) = (header.is_empty(), size) {
            let mut body = Vec::new();
            return Ok((r.take(n).read_to_end(&mut body)? as u64 == n).then_some(body));
        }
    }
    Ok(None)
}

pub(super) fn rpc_error(name: &str, login: &str, message: &str) -> String {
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
        return format!("{name} no tiene la sesión iniciada. Ejecuta: {login}");
    }
    match redact(message) {
        m if m.is_empty() => format!("{name} respondió con un error."),
        m => format!("{name} respondió con un error: {m}"),
    }
}

pub(super) fn codex_windows(result: &Value) -> Vec<Window> {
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

fn copilot_windows(result: &Value, now: DateTime<Utc>) -> Vec<Window> {
    // El `resetDate` de Copilot es la hora de la consulta (github/copilot-cli#4504). Su cuota se renueva el día 1, en UTC.
    let (year, month) = if now.month() == 12 { (now.year() + 1, 1) } else { (now.year(), now.month() + 1) };
    let next = Utc.with_ymd_and_hms(year, month, 1, 0, 0, 0).single().map(|d| d.timestamp());
    [("premium_interactions", "Mensual"), ("chat", "Chat"), ("completions", "Autocompletar")]
        .into_iter()
        .filter_map(|(id, label)| {
            let q = &result["quotaSnapshots"][id];
            // Sin límite, o sin nada incluido en el plan, un porcentaje no dice nada.
            if q["isUnlimitedEntitlement"] == true || number(&q["entitlementRequests"]).is_some_and(|n| n <= 0.0) {
                return None;
            }
            Some(Window { label: label.into(), left: percent(number(&q["remainingPercentage"])?), resets: next })
        })
        .collect()
}

// --- Antigravity y Grok Build: una orden que responde en JSON ---

fn antigravity(exe: &Path) -> Answer {
    // Antes de la 1.5.28 no hay forma de saber si preguntar abriría la página para entrar en la cuenta.
    if version(&run(exe, &["--version"], "Antigravity")?.1) < Some((1, 5, 28)) {
        return Err("Actualiza Antigravity CLI para ver aquí su cuota. Hace falta la 1.5.28 o posterior.".into());
    }
    if !run(exe, &["login", "--status"], "Antigravity")?.0 {
        return Err("Antigravity no tiene la sesión iniciada. Ejecuta: agy login".into());
    }
    let (_, out) = run(exe, &["usage", "--json"], "Antigravity")?;
    known("Antigravity", antigravity_windows(&serde_json::from_str(&out).unwrap_or_default(), crate::when::now()))
}

fn antigravity_windows(data: &Value, now: i64) -> Vec<Window> {
    let mut found = Vec::new();
    for group in data["command"]["data"]["groups"].as_array().into_iter().flatten() {
        for b in group["buckets"].as_array().into_iter().flatten().filter(|b| b["disabled"] != true) {
            let Some(left) = number(&b["remaining_fraction"]) else { continue };
            let id = b["id"].as_str().unwrap_or_default();
            let models = match id.split('-').next() {
                Some("gemini") => "Gemini",
                Some("3p") => "Claude y GPT",
                _ => group["name"].as_str().unwrap_or("Otros"),
            };
            let (order, span) = match b["window"].as_str() {
                Some("5h") => (0, "5 horas"),
                Some("weekly") => (1, "semanal"),
                other => (2, other.unwrap_or("cuota")),
            };
            found.push((
                order,
                Window {
                    label: format!("{models}, {span}"),
                    left: percent(left * 100.0),
                    // Lo que aún no se ha usado trae 1970 como fecha.
                    resets: instant(&b["reset_time"]).filter(|r| *r > now),
                },
            ));
        }
    }
    found.sort_by_key(|(order, _)| *order);
    found.into_iter().map(|(_, w)| w).collect()
}

fn grok(exe: &Path) -> Answer {
    // Una versión anterior tomaría «usage» por una pregunta al modelo, y eso gasta cuota.
    if version(&run(exe, &["--version"], "Grok Build")?.1) < Some((2, 0, 0)) {
        return Err("Actualiza Grok Build para ver aquí su cuota. Hace falta la versión 2.".into());
    }
    let (_, out) = run(exe, &["usage", "--json"], "Grok Build")?;
    grok_windows(&serde_json::from_str(&out).unwrap_or_default())
}

fn grok_windows(data: &Value) -> Answer {
    let Some(used) =
        number(&data["usedPercent"]).filter(|_| data["status"] == "ok" && data["partialFailure"].is_null())
    else {
        return Err(
            "Grok Build no dio tu cuota. Comprueba que entraste con «grok login» o mírala en grok.com/dashboard/usage."
                .into(),
        );
    };
    let label = match data["period"].as_str() {
        Some("weekly") => "Semanal",
        Some("monthly") => "Mensual",
        _ => "Ventana",
    };
    Ok(vec![Window { label: label.into(), left: percent(100.0 - used), resets: instant(&data["resetsAt"]) }])
}

fn percent(n: f64) -> u8 {
    n.clamp(0.0, 100.0).round() as u8
}

/// La primera versión `x.y.z` del texto. Un editor derivado de VS Code la acompaña del commit, y ese no nos sirve.
fn version(text: &str) -> Option<(u32, u32, u32)> {
    if text.lines().any(|l| l.trim().len() == 40 && l.trim().bytes().all(|b| b.is_ascii_hexdigit())) {
        return None;
    }
    text.split(|c: char| !(c.is_ascii_digit() || c == '.')).find_map(|w| {
        let mut n = w.split('.').map(str::parse);
        Some((n.next()?.ok()?, n.next()?.ok()?, n.next()?.ok()?))
    })
}

/// Devuelve si terminó bien y lo que escribió.
fn run(exe: &Path, args: &[&str], name: &str) -> Result<(bool, String), String> {
    let mut cmd = Command::new(exe);
    // Si se actualizara a medias, al terminar aquí se cortaría.
    cmd.args(args).env("NO_COLOR", "1").env("GROK_DISABLE_AUTOUPDATER", "1");
    if let Some(dir) = exe.parent() {
        cmd.current_dir(dir);
    }
    output(cmd, name, TIMEOUT)
}

fn output(mut cmd: Command, name: &str, timeout: Duration) -> Result<(bool, String), String> {
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut tree = Tree::spawn(&mut cmd).map_err(|e| format!("No pude iniciar {name}: {e}"))?;
    let mut out = tree.child.stdout.take().ok_or_else(|| closed(name))?.take(MAX_OUTPUT);
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut chunk = [0; 4096];
        while let Ok(n @ 1..) = out.read(&mut chunk) {
            if tx.send(chunk[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let deadline = Instant::now() + timeout;
    let mut bytes = Vec::new();
    loop {
        // Primero el estado: así lo que escribió justo antes de terminar todavía se recoge.
        let done = tree.child.try_wait().map_err(|e| format!("{name} falló: {e}"))?;
        // Un servicio que quede en segundo plano puede tener la tubería abierta: no se espera a que la cierre.
        while let Ok(chunk) = rx.recv_timeout(Duration::from_millis(if done.is_some() { 300 } else { 50 })) {
            bytes.extend(chunk);
        }
        if let Some(status) = done {
            return Ok((status.success(), String::from_utf8_lossy(&bytes).into_owned()));
        }
        if Instant::now() > deadline {
            return Err(format!("{name} no respondió a tiempo."));
        }
        // Con la tubería ya cerrada, `recv_timeout` vuelve al momento.
        thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    const NOW: i64 = 1_791_741_600;

    fn seen(windows: Vec<Window>) -> Vec<(String, u8, Option<i64>)> {
        windows.into_iter().map(|w| (w.label, w.left, w.resets.map(|r| r - NOW))).collect()
    }

    #[test]
    fn lee_las_ventanas_de_codex() {
        let windows = |json: Value| seen(codex_windows(&json));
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
    fn lee_la_cuota_de_antigravity() {
        let at = |secs| DateTime::from_timestamp(NOW + secs, 0).unwrap().to_rfc3339();
        let data = json!({"status": "SUCCESS", "command": {"name": "usage", "data": {"groups": [
            {"name": "Gemini Models", "buckets": [
                {"id": "gemini-weekly", "window": "weekly", "remaining_fraction": 0.57, "reset_time": at(900)},
                {"id": "gemini-5h", "window": "5h", "remaining_fraction": 0, "reset_time": at(60)},
            ]},
            {"name": "Claude and GPT models", "buckets": [
                {"id": "3p-weekly", "window": "weekly", "remaining_fraction": 1, "reset_time": "1970-01-01T00:00:00Z"},
                {"id": "3p-5h", "window": "5h", "disabled": true, "remaining_fraction": 1},
                {"id": "3p-otra", "window": "5h", "reset_time": at(60)},
            ]},
        ]}}});
        assert_eq!(
            seen(antigravity_windows(&data, NOW)),
            [
                ("Gemini, 5 horas".to_string(), 0, Some(60)),
                ("Gemini, semanal".to_string(), 57, Some(900)),
                ("Claude y GPT, semanal".to_string(), 100, None),
            ],
            "sin porcentaje no se inventa un cero"
        );
        assert_eq!(antigravity_windows(&json!({"status": "ERROR"}), NOW), []);
    }

    #[test]
    fn lee_la_cuota_de_grok_y_copilot() {
        let mut data = json!({"status": "ok", "period": "weekly", "usedPercent": 68.31,
            "resetsAt": "2026-10-11T18:01:00Z", "partialFailure": null});
        assert_eq!(seen(grok_windows(&data).unwrap()), [("Semanal".to_string(), 32, Some(60))]);
        data["partialFailure"] = json!("x");
        assert!(grok_windows(&data).is_err());
        assert!(grok_windows(&json!({"status": "modelEndpoint"})).unwrap_err().contains("grok login"));

        let quota = json!({"quotaSnapshots": {
            "premium_interactions": {"entitlementRequests": 1500, "remainingPercentage": 80.4, "resetDate": "2026-12-10T04:49:40Z"},
            "chat": {"isUnlimitedEntitlement": true, "entitlementRequests": -1, "remainingPercentage": 100},
            "completions": {"entitlementRequests": 0, "remainingPercentage": 0},
        }});
        let december = Utc.with_ymd_and_hms(2026, 12, 10, 4, 49, 28).unwrap();
        let january = Utc.with_ymd_and_hms(2027, 1, 1, 0, 0, 0).unwrap().timestamp();
        assert_eq!(
            copilot_windows(&quota, december),
            [Window { label: "Mensual".into(), left: 80, resets: Some(january) }]
        );
    }

    #[test]
    fn solo_pregunta_a_una_version_que_entiende() {
        assert_eq!(version("grok 2.0.15 (f5c6f2a85b5a) [unified]"), Some((2, 0, 15)));
        assert_eq!(version("1.5.28\n"), Some((1, 5, 28)));
        assert!(version("1.0.25") < Some((2, 0, 0)));
        assert!(version("nada") < Some((1, 5, 28)));
        let editor = "1.107.0\n0123456789abcdef0123456789abcdef01234567\nx64";
        assert_eq!(version(editor), None, "el editor Antigravity no es su CLI");
    }

    #[test]
    #[cfg(windows)]
    fn encuentra_codex_de_npm_sin_pasar_por_cmd() {
        use std::fs;
        let dir = env::temp_dir().join(format!("maestro-prueba-codex-npm-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let dirs = [dir.clone()];
        assert!(command("Codex", &dirs).is_none());
        fs::write(dir.join("codex.cmd"), "").unwrap();
        let program = |dirs: &[PathBuf]| command("Codex", dirs).unwrap().get_program().to_owned();
        assert_eq!(program(&dirs), dir.join("codex.cmd"));
        let bin = dir.join("node_modules/@openai/codex/bin");
        fs::create_dir_all(&bin).unwrap();
        fs::write(bin.join("codex.js"), "").unwrap();
        fs::write(dir.join("node.exe"), "").unwrap();
        assert_eq!(program(&dirs), dir.join("node.exe"));
        fs::write(dir.join("codex.exe"), "").unwrap();
        assert_eq!(program(&dirs), dir.join("codex.exe"));

        // Ni el lanzador de VS Code es Copilot, ni el del editor Antigravity es su CLI.
        let shim = dir.join("copilot-shim");
        fs::create_dir_all(&shim).unwrap();
        fs::write(shim.join("copilot.exe"), "").unwrap();
        assert!(command("Copilot", &[shim]).is_none());
        fs::write(dir.join("agy.cmd"), "").unwrap();
        assert!(command("Antigravity", &dirs).is_none());
        fs::remove_dir_all(dir).unwrap();
    }

    const FAKE: &str = "MAESTRO_PRUEBA_AGENTE";

    /// No prueba nada por sí sola: las siguientes relanzan este ejecutable como un agente falso.
    #[test]
    fn agente_falso() {
        let Ok(mode) = env::var(FAKE) else { return };
        if mode == "orden" {
            println!("\nuna orden");
            return;
        }
        let mut input = BufReader::new(io::stdin());
        if mode == "cabeceras" {
            let say = |v: Value| {
                let body = v.to_string();
                print!("Content-Length: {}\r\n\r\n{body}", body.len());
                io::stdout().flush().unwrap();
            };
            println!();
            while let Ok(Some(m)) = framed(&mut input) {
                let msg: Value = serde_json::from_slice(&m).unwrap();
                say(json!({"id": msg["id"], "method": "pregunta/del/agente"}));
                say(match msg["method"].as_str().unwrap() {
                    "connect" => json!({"id": msg["id"], "result": {"protocolVersion": 4}}),
                    _ => json!({"id": msg["id"], "result": {"quotaSnapshots": {
                        "premium_interactions": {"entitlementRequests": 300, "remainingPercentage": 25}
                    }}}),
                });
            }
            return;
        }
        while let Ok(Some(m)) = line(&mut input) {
            let msg: Value = serde_json::from_slice(&m).unwrap();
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

    fn fake(mode: &str) -> Command {
        let mut cmd = Command::new(env::current_exe().unwrap());
        // `--` deja fuera del arnés los argumentos que añade cada agente.
        cmd.args(["--exact", "limits::agents::tests::agente_falso", "--nocapture", "--"]).env(FAKE, mode);
        cmd
    }

    #[test]
    fn habla_con_codex() {
        let ask = |mode: &str, secs| codex(fake(mode), Duration::from_secs(secs));
        assert_eq!(ask("bien", 20), Ok(vec![Window { label: "5 horas".into(), left: 72, resets: Some(NOW) }]));
        let error = ask("error", 20).unwrap_err();
        assert!(error.contains("[redactado]") && !error.contains("SECRETO"));
        assert_eq!(ask("cierra", 20), Err(closed("Codex")));
        let start = Instant::now();
        assert!(ask("calla", 2).unwrap_err().contains("a tiempo"));
        assert!(start.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn habla_con_copilot_y_ejecuta_ordenes() {
        let windows = copilot(fake("cabeceras"), Duration::from_secs(20)).unwrap();
        assert_eq!((windows[0].label.as_str(), windows[0].left), ("Mensual", 25));
        let (ok, text) = output(fake("orden"), "Prueba", Duration::from_secs(20)).unwrap();
        assert!(ok && text.contains("una orden"), "{text}");
        assert!(output(fake("calla"), "Prueba", Duration::from_secs(20)).is_ok(), "sin entrada termina solo");
    }
}
