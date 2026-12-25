//! La conversación con Moodle: qué sitio se acepta, cómo se pide y qué texto se puede mostrar.

use regex::{Captures, Regex};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{sync::LazyLock, time::Duration};

const TIMEOUT: Duration = Duration::from_secs(15);
/// Subir o bajar un archivo entero. A 1 Mb/s, los 64 MB del límite caben en este tiempo.
const FILE_TIMEOUT: Duration = Duration::from_secs(600);
const JSON_LIMIT: u64 = 4 << 20;
pub const FILE_LIMIT: u64 = 64 << 20;
const FORM: &str = "application/x-www-form-urlencoded";
const REDIRECT: &str = "Moodle intentó redirigir la conexión y Maestro la bloqueó. Confirma con soporte la dirección HTTPS final, o usa Moodle en el navegador.";
const DOWN: &str = "Moodle no está disponible en este momento. Inténtalo más tarde.";

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Code {
    Expired,
    Redirect,
    SiteMismatch,
    Denied,
    Unavailable,
    Rejected,
    Other,
}

/// Un error con texto propio. Lo que diga el servidor nunca se copia aquí.
#[derive(Debug, Clone)]
pub struct Fail {
    pub code: Code,
    pub msg: String,
}
pub type Res<T> = Result<T, Fail>;

pub fn fail<T>(code: Code, msg: impl Into<String>) -> Res<T> {
    Err(Fail { code, msg: msg.into() })
}
impl From<Fail> for String {
    fn from(f: Fail) -> Self {
        f.msg
    }
}
fn expired<T>() -> Res<T> {
    fail(Code::Expired, "Tu sesión de Moodle venció o fue rechazada. Ejecuta `mst conectar` para iniciarla otra vez.")
}

pub fn hash(s: impl AsRef<[u8]>) -> String {
    Sha256::digest(s).iter().map(|b| format!("{b:02X}")).collect()
}

/// Un sitio ya validado: HTTPS, sin credenciales, consulta ni fragmento.
#[derive(Clone, PartialEq)]
pub struct Site {
    origin: String,
    /// Empieza y termina con `/`.
    pub path: String,
}

/// `https://host[:puerto]` en minúsculas y sin el puerto por defecto.
fn origin(scheme: &str, authority: &str) -> Option<String> {
    let (host, port) = match authority.split_once(':') {
        Some((h, p)) if (1..=5).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()) => {
            (h, p.parse::<u16>().ok().filter(|&p| p > 0)?)
        }
        Some(_) => return None,
        None => (authority, 443),
    };
    let label = |l: &str| !l.is_empty() && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    if !host.split('.').all(label) {
        return None;
    }
    let host = host.to_ascii_lowercase();
    if cfg!(test) && scheme == "http" && host == "127.0.0.1" {
        return Some(format!("http://{host}:{port}"));
    }
    if !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    Some(if port == 443 { format!("https://{host}") } else { format!("https://{host}:{port}") })
}

impl Site {
    pub fn parse(s: &str) -> Option<Self> {
        let (scheme, rest) = s.trim().split_once("://")?;
        let (authority, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
        let origin = origin(scheme, authority)?;
        let path = path.strip_suffix('/').unwrap_or(path);
        let segment = |p: &str| {
            !matches!(p, "" | "." | "..") && p.bytes().all(|b| b.is_ascii_alphanumeric() || b"._~-".contains(&b))
        };
        if !path.is_empty() && !path[1..].split('/').all(segment)
            || path.to_ascii_lowercase().ends_with("/webservice/rest/server.php")
        {
            return None;
        }
        Some(Self { origin, path: format!("{path}/") })
    }
    pub fn url(&self, route: &str) -> String {
        format!("{}{}{route}", self.origin, self.path)
    }
    /// Como se enseña y se guarda: sin la barra final.
    pub fn name(&self) -> String {
        self.url("").trim_end_matches('/').into()
    }
    pub fn endpoint(&self) -> String {
        self.url("webservice/rest/server.php")
    }
    /// Ata el token a un sitio y una cuenta. El formato es el de Maestro 0.9; no se puede cambiar.
    pub fn binding(&self, account: &str) -> String {
        format!("moodle-mobile-sha256:{}", hash(format!("{}\n{account}", self.endpoint())))
    }
}

pub fn account(s: &str) -> Option<&str> {
    let s = s.trim();
    (!s.is_empty() && s.encode_utf16().count() <= 255 && !CONTROL.is_match(s)).then_some(s)
}

fn percent(s: &str, keep: &[u8]) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || keep.contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") }
        })
        .collect()
}
fn form(fields: &[(&str, &str)]) -> String {
    let one = |(k, v): &(&str, &str)| format!("{}={}", percent(k, b"-._~"), percent(v, b"-._~"));
    fields.iter().map(one).collect::<Vec<_>>().join("&")
}

pub struct Reply {
    status: u16,
    pub json: bool,
    pub attachment: bool,
    pub body: Vec<u8>,
}
impl Reply {
    fn parse(&self) -> Option<Value> {
        let body = self.body.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&self.body);
        serde_json::from_slice(body).ok()
    }
}

fn agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    ureq::Agent::config_builder()
        .https_only(!cfg!(test))
        .http_status_as_error(false)
        .max_redirects(0)
        .proxy(None)
        .tls_config(tls)
        .max_idle_connections_per_host(super::tasks::THREADS)
        .build()
        .into()
}

fn send(agent: &ureq::Agent, url: &str, mime: &str, body: &[u8], limit: u64) -> Result<Reply, ureq::Error> {
    let file = limit == FILE_LIMIT || mime.starts_with("multipart/");
    let request = agent.post(url).config().timeout_global(Some(if file { FILE_TIMEOUT } else { TIMEOUT })).build();
    let mut r = request.header("Content-Type", mime).send(body)?;
    let mime = r.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("");
    Ok(Reply {
        status: r.status().as_u16(),
        json: mime.trim_start().to_ascii_lowercase().starts_with("application/json"),
        attachment: r.headers().contains_key("content-disposition"),
        body: r.body_mut().with_config().limit(limit).read_to_vec()?,
    })
}

/// Para el acceso: Moodle explica algunos rechazos en JSON con estado 4xx.
fn login_step(url: &str, mime: &str, body: &str) -> Result<(u16, Value), String> {
    let r = send(&agent(), url, mime, body.as_bytes(), JSON_LIMIT).map_err(
        |_| "No se pudo verificar la conexión HTTPS con Moodle. Comprueba la dirección y que el sitio esté disponible.",
    )?;
    match r.status {
        300..=399 => Err(REDIRECT.into()),
        200..=299 | 400 | 401 | 403 => Ok((r.status, r.parse().unwrap_or_default())),
        s => Ok((s, Value::Null)),
    }
}

/// Pregunta la configuración pública. Aquí no viaja usuario, contraseña ni token.
pub fn check_site(site: &Site) -> Result<(), String> {
    const NO_APP: &str = "Este sitio no ofrece inicio directo con la app móvil de Moodle. Usa Moodle en el navegador o consulta con soporte.";
    let (status, v) = login_step(
        &site.url("lib/ajax/service-nologin.php?info=tool_mobile_get_public_config"),
        "application/json",
        r#"[{"index":0,"methodname":"tool_mobile_get_public_config","args":{}}]"#,
    )?;
    if status >= 500 {
        return Err(DOWN.into());
    }
    let c = match v.as_array().map(Vec::as_slice) {
        Some([one]) if status == 200 && one["error"] == false && one["data"].is_object() => &one["data"],
        _ => return Err(NO_APP.into()),
    };
    if Site::parse(c["httpswwwroot"].as_str().unwrap_or("")).as_ref() != Some(site) {
        return Err("Moodle dice que su dirección es otra. Confirma con soporte la dirección HTTPS oficial.".into());
    }
    if !on(&c["enablewebservices"]) || !on(&c["enablemobilewebservice"]) {
        return Err("Este sitio no tiene activado el servicio móvil de Moodle. Consulta con soporte o usa Moodle en el navegador.".into());
    }
    if !on(&c["typeoflogin"]) || matches!(text(&c["showloginform"]).as_str(), "0" | "false") {
        return Err(
            "Este sitio pide otro método de acceso, como el navegador o SSO. Entra desde Moodle en el navegador."
                .into(),
        );
    }
    if on(&c["maintenanceenabled"]) {
        return Err("Moodle está en mantenimiento. Inténtalo más tarde.".into());
    }
    Ok(())
}

/// Cambia usuario y contraseña por el token y, si viene, el token privado.
pub fn ask_token(site: &Site, account: &str, password: &str) -> Result<(String, Option<String>), String> {
    let body = form(&[("username", account), ("password", password), ("service", "moodle_mobile_app")]);
    let (status, v) = login_step(&site.url("login/token.php"), FORM, &body)?;
    let code = text(&v["errorcode"]);
    Err(match (code.as_str(), status) {
        ("enablewsdescription" | "servicenotavailable" | "webservicesdisabled", _) | (_, 404 | 405) => {
            "Este sitio no ofrece inicio directo con la app móvil de Moodle. Usa Moodle en el navegador o consulta con soporte."
        }
        ("invalidlogin", _) | (_, 401) => "Moodle rechazó el usuario o la contraseña. Comprueba los datos de tu cuenta.",
        (_, 500..) => DOWN,
        (c, s) if !c.is_empty() || s == 403 => {
            "Moodle denegó el inicio de sesión móvil. Comprueba tu cuenta en el navegador o consulta con soporte."
        }
        _ => match v["token"].as_str().filter(|t| status == 200 && is_token(t) && v.get("exception").is_none()) {
            Some(t) => {
                let private = v["privatetoken"].as_str().filter(|p| !p.is_empty());
                return Ok((t.into(), private.map(String::from)));
            }
            None => "Moodle no devolvió una sesión válida. Usa Moodle en el navegador o consulta con soporte.",
        },
    }
    .into())
}

fn is_token(t: &str) -> bool {
    (1..=1280).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_graphic())
}

/// Un sitio, una cuenta y su token. Sin `Debug` a propósito.
pub struct Moodle {
    pub site: Site,
    pub binding: String,
    pub token: String,
    /// Formas en que un secreto podría aparecer repetido en un texto.
    hidden: Vec<String>,
    agent: ureq::Agent,
}

/// Lo que esta sesión puede hacer, según Moodle.
#[derive(Default)]
pub struct Service {
    pub known: bool,
    pub user: Option<u64>,
    pub upload: bool,
    pub download: bool,
    functions: Vec<String>,
}
impl Service {
    pub fn has(&self, function: &str) -> bool {
        self.functions.iter().any(|f| f == function)
    }
}

impl Moodle {
    pub fn new(site: Site, account: &str, token: String, private: Option<String>) -> Res<Self> {
        if !is_token(&token) || site.endpoint().contains(&token) {
            return expired();
        }
        let hidden = [Some(&token), private.as_ref()]
            .into_iter()
            .flatten()
            .flat_map(|s| [s.clone(), percent(s, b"-_.!*()"), percent(s, b"-_.~")])
            .collect();
        Ok(Self { binding: site.binding(account), agent: agent(), site, token, hidden })
    }

    pub fn post(&self, route: &str, mime: &str, body: &[u8], limit: u64) -> Res<Reply> {
        let r = send(&self.agent, &self.site.url(route), mime, body, limit);
        let r = match r {
            Ok(r) => r,
            Err(ureq::Error::Timeout(_)) => {
                return fail(Code::Other, "Moodle no respondió dentro del tiempo de espera.");
            }
            Err(ureq::Error::BodyExceedsLimit(_)) => {
                return fail(Code::Other, "La respuesta de Moodle supera el límite de Maestro.");
            }
            Err(_) => return fail(Code::Other, "No se pudo completar la conexión HTTPS con Moodle."),
        };
        match r.status {
            206 => {}
            200..=299 => return Ok(r),
            300..=399 => return fail(Code::Redirect, REDIRECT),
            401 => return expired(),
            403 => return fail(Code::Denied, "Moodle denegó esta operación para tu cuenta."),
            404 | 405 => return fail(Code::Unavailable, "Moodle no ofrece esta operación."),
            _ => {}
        }
        fail(Code::Other, format!("Moodle devolvió un error HTTP ({}).", r.status))
    }

    pub fn post_form(&self, route: &str, fields: &[(&str, &str)], limit: u64) -> Res<Reply> {
        self.post(route, FORM, form(fields).as_bytes(), limit)
    }

    /// Lee la respuesta y convierte los errores de Moodle, que llegan con estado 200.
    pub fn json(&self, r: &Reply) -> Res<Value> {
        let Some(v) = r.parse() else {
            return fail(Code::Other, "Moodle devolvió una respuesta que no se pudo verificar.");
        };
        if v.get("exception").is_none() && v.get("errorcode").is_none() {
            return Ok(v);
        }
        let debug = text(&v["debuginfo"]);
        match text(&v["errorcode"]).as_str() {
            "invalidtoken" | "expiredtoken" | "invalidtimedtoken" | "invalidsession" | "requireloginerror" => expired(),
            "accessexception" | "nopermissions" | "nopermission" | "required_capability_exception" | "cannotaccess" => {
                if debug.starts_with("Invalid token - token expired")
                    || debug.starts_with("Invalid session based token - session not found or expired")
                {
                    return expired();
                }
                fail(Code::Denied, "Moodle denegó la operación. Comprueba los permisos de tu cuenta.")
            }
            "servicenotavailable" | "webservicesdisabled" | "wsfunctionnotavailable" => {
                fail(Code::Unavailable, "Este Moodle no tiene habilitada la operación.")
            }
            _ => fail(Code::Rejected, "Moodle rechazó la operación."),
        }
    }

    pub fn call(&self, function: &str, fields: &[(&str, &str)]) -> Res<Value> {
        let mut all = vec![("wstoken", self.token.as_str()), ("wsfunction", function), ("moodlewsrestformat", "json")];
        all.extend_from_slice(fields);
        self.json(&self.post_form("webservice/rest/server.php", &all, JSON_LIMIT)?)
    }

    /// Si Moodle no deja preguntar, devuelve un servicio desconocido: se puede leer, no escribir.
    pub fn service(&self) -> Res<Service> {
        let v = match self.call("core_webservice_get_site_info", &[]) {
            Err(f) if matches!(f.code, Code::Denied | Code::Unavailable | Code::Rejected) => {
                return Ok(Service::default());
            }
            r => r?,
        };
        let Some(functions) = v["functions"].as_array() else {
            return Ok(Service::default());
        };
        if Site::parse(v["siteurl"].as_str().unwrap_or("")).as_ref() != Some(&self.site) {
            return fail(
                Code::SiteMismatch,
                "Moodle informó una dirección distinta de la de tu sesión. Ejecuta `mst conectar` con la dirección oficial.",
            );
        }
        Ok(Service {
            known: true,
            user: id(&v["userid"]),
            upload: on(&v["uploadfiles"]),
            download: on(&v["downloadfiles"]),
            functions: functions.iter().filter_map(|f| f["name"].as_str()).map(String::from).collect(),
        })
    }

    fn hide(&self, s: String) -> String {
        self.hidden.iter().fold(s, |s, secret| s.replace(secret, "[oculto]"))
    }

    fn clean(&self, s: &str, body: bool) -> String {
        let mut s = JUNK.replace_all(s, "").into_owned();
        if body {
            s = BREAK.replace_all(&s, "\n").into_owned();
        }
        let s = decode(&TAG.replace_all(&s, ""));
        let s = self.hide(LINK.replace_all(&s, "[enlace oculto]").into_owned());
        // Quitar caracteres invisibles puede volver a juntar un token partido, así que se tapa otra vez.
        let s = self.hide(INVISIBLE.replace_all(&s, "").into_owned());
        s.replace(|c: char| c.is_control() && !(body && matches!(c, '\r' | '\n' | '\t')), " ").trim().into()
    }
    /// Una línea que se puede mostrar: sin HTML, enlaces, secretos ni caracteres de control.
    pub fn line(&self, s: &str) -> String {
        self.clean(s, false)
    }
    /// Igual que `line`, pero conserva los saltos de los párrafos.
    pub fn body(&self, s: &str) -> String {
        self.clean(s, true)
    }
}

macro_rules! re {
    ($($name:ident = $re:expr;)*) => {
        $(static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($re).expect("regex fija"));)*
    };
}
re! {
    JUNK = concat!(
        r"(?is)<!--.*?(?:-->|\z)",
        r"|<script\b[^>]*>.*?(?:</script\s*>|\z)|<style\b[^>]*>.*?(?:</style\s*>|\z)",
        r"|<iframe\b[^>]*>.*?(?:</iframe\s*>|\z)|<object\b[^>]*>.*?(?:</object\s*>|\z)",
    );
    BREAK = r"(?i)<(?:br\b|/(?:p|div|li|h[1-6])\b)[^>]*>";
    TAG = r"<[^>]*>";
    ENTITY = r"&(?:#[0-9]{1,7}|#[xX][0-9a-fA-F]{1,6}|[A-Za-z][A-Za-z0-9]{1,31});";
    LINK = r#"(?i)(?:https?://|//)[^\s<>"]+|(?:\S*[?&])?(?:wstoken|token|privatetoken|sesskey|password)=[^\s<>"]+"#;
    INVISIBLE = r"[<>\p{Cf}]";
    CONTROL = r"\p{C}";
    BAD_NAME = r#"[<>:"/\\|?*\p{C}]"#;
    DEVICE = r"(?i)^(?:CON|PRN|AUX|NUL|COM[1-9¹²³]|LPT[1-9¹²³])(?: *\.|$)";
}

/// Traduce `&aacute;` o `&#39;`. pulldown-cmark ya trae la tabla de HTML5 completa.
pub fn decode(s: &str) -> String {
    let one = |c: &Captures| -> String {
        pulldown_cmark::Parser::new(&c[0])
            .filter_map(|e| match e {
                pulldown_cmark::Event::Text(t) => Some(t.into_string()),
                _ => None,
            })
            .collect()
    };
    ENTITY.replace_all(s, one).into_owned()
}
pub fn strip_tags(s: &str) -> String {
    TAG.replace_all(s, "").into_owned()
}
pub fn has_control(s: &str) -> bool {
    CONTROL.is_match(s)
}

/// Un nombre que sirve en cualquier sistema y no puede salir de la carpeta elegida.
pub fn file_name(s: &str) -> String {
    let mut s = BAD_NAME.replace_all(s, "_").trim().trim_end_matches('.').to_string();
    if s.is_empty() || DEVICE.is_match(&s) {
        s.insert(0, '_');
    }
    while s.len() > 180 {
        s.pop();
    }
    s.trim_end_matches(['.', ' ']).into()
}

/// Un valor suelto como texto. Moodle mezcla números y cadenas según la versión.
pub fn text(v: &Value) -> String {
    match v {
        Value::Null | Value::Array(_) | Value::Object(_) => String::new(),
        Value::String(s) => s.clone(),
        v => v.to_string(),
    }
}
/// Un ajuste activo: 1, "1" o true.
pub fn on(v: &Value) -> bool {
    matches!(text(v).as_str(), "1" | "true" | "True")
}
/// PARAM_BOOL de Moodle: solo 0, 1, true o false. Otra cosa no cuenta como respuesta.
pub fn flag(v: &Value) -> Option<bool> {
    v.as_bool().or(match v.as_u64() {
        Some(0) => Some(false),
        Some(1) => Some(true),
        _ => None,
    })
}
/// Un entero sin signo de hasta `digits` cifras.
pub fn number(v: &Value, digits: usize) -> Option<u64> {
    let s = text(v);
    let ok = (1..=digits).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit());
    ok.then(|| s.parse().ok()).flatten()
}
pub fn id(v: &Value) -> Option<u64> {
    number(v, 10).filter(|&n| n > 0 && !text(v).starts_with('0'))
}

impl Site {
    /// Extrae solo la ruta interna de un adjunto. El destino de la descarga se arma siempre con
    /// este sitio, así que un enlace del servidor no puede mandar el token a otro lugar.
    pub fn attachment(&self, url: &str, submission: Option<u64>, token: &str) -> Option<String> {
        if url.contains(['\\', '#']) || has_control(url) {
            return None;
        }
        let (scheme, rest) = url.split_once("://")?;
        let (authority, rest) = rest.split_at(rest.find(['/', '?'])?);
        if origin(scheme, authority)? != self.origin {
            return None;
        }
        let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
        let path = ["webservice/pluginfile.php", "pluginfile.php"].iter().find_map(|route| {
            let inner = path.strip_prefix(self.path.as_str())?.strip_prefix(route)?;
            if inner.is_empty() {
                let file = query.split('&').find_map(|p| p.strip_prefix("file="))?;
                return unescape(&file.replace('+', " "));
            }
            let low = inner.to_ascii_lowercase();
            if low.contains("%2f") || low.contains("%5c") { None } else { unescape(inner) }
        })?;
        let parts: Vec<&str> = path.strip_prefix('/')?.split('/').collect();
        let area = match (&parts[..], submission) {
            ([_, "assignsubmission_file", "submission_files", item, _, ..], Some(id)) => *item == id.to_string(),
            ([_, "mod_assign", "intro" | "introattachment" | "activityattachment", _, ..], None) => true,
            _ => false,
        };
        let safe = parts[0].bytes().all(|b| b.is_ascii_digit())
            && !parts[0].starts_with('0')
            && !parts.iter().any(|p| matches!(*p, "" | "." | ".."))
            && !path.contains(['\\', '%', '?', '#'])
            && !has_control(&path)
            && !path.contains(token);
        (area && safe).then_some(path)
    }
}

fn unescape(s: &str) -> Option<String> {
    let mut out = Vec::with_capacity(s.len());
    let mut b = s.bytes();
    while let Some(c) = b.next() {
        if c != b'%' {
            out.push(c);
            continue;
        }
        let hex = |c: u8| char::from(c).to_digit(16);
        out.push((hex(b.next()?)? * 16 + hex(b.next()?)?) as u8);
    }
    String::from_utf8(out).ok()
}
