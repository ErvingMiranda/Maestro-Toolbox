//! Una rutina que sale de este equipo o que llega de otro.
//!
//! Lo que solo vale aquí se cambia por un hueco, como `{falta:carpeta:mi-web}`, y quien la recibe lo rellena.
//! Las contraseñas no salen nunca: donde se puede, pasan a ser una opción secreta que cada persona escribe en su equipo.
//! Recibir solo lee: no ejecuta nada, no pregunta a otros equipos y no trae permisos.

use super::{
    BUILT_IN, ControlKind, Kind, Memory, Routine, Step, active, all, file, get, get_file, give_secrets, history,
    memory, memory_file, parse, run, save, slug, steps, take_secrets, text,
};
use crate::{plain, store};
use regex::Regex;
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::{collections::BTreeMap, env, fs, ops::Range, path::Path, sync::LazyLock};

/// Se sube solo si una rutina de hoy dejara de entenderse. Un campo nuevo no lo necesita.
const FORMAT: u64 = 1;
const SCHEMA_URL: &str =
    "https://raw.githubusercontent.com/ErvingMiranda/Maestro-Toolbox/main/docs/esquemas/rutina-1.json";
/// La referencia del formato. Va dentro del programa para que siempre hable de la versión que tienes.
const GUIDE: &str = include_str!("../../../../wiki/Formato-de-rutinas.md");
pub const EXAMPLE: &str = include_str!("../../../../docs/ejemplos/mi-web.maestro.json");
pub const SCHEMA: &str = include_str!("../../../../docs/esquemas/rutina-1.json");

/// Qué hay que poner en un hueco.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Gap {
    Folder,
    File,
    Text,
    Secret,
}

impl Gap {
    const ALL: [(Gap, &'static str); 4] =
        [(Gap::Folder, "carpeta"), (Gap::File, "archivo"), (Gap::Text, "texto"), (Gap::Secret, "secreto")];

    fn write(self, name: &str) -> String {
        let word = Self::ALL.iter().find(|(g, _)| *g == self).map_or("", |(_, w)| w);
        format!("{{falta:{word}:{name}}}")
    }
}

// --- Encontrar lo que no debe viajar ---

/// Dónde está un texto, que decide qué se busca en él y cómo se escribe lo que lo reemplaza.
#[derive(Clone, Copy, PartialEq)]
enum Spot {
    /// Un campo que admite marcadores.
    Marks,
    Script,
    /// Una ruta o un valor, tal cual.
    Value,
    /// Algo escrito para leerse.
    Prose,
    /// Una carpeta o un archivo que se elige: todo él es una ruta.
    Disk,
}

#[derive(Debug, Clone, PartialEq)]
enum What {
    Gap(Gap, String),
    Path,
    /// `sure` si solo puede ser una credencial. El texto dice cómo la llaman ahí.
    Secret {
        sure: bool,
        name: String,
    },
    Mail,
    /// El valor de una opción que la persona marcó como suya.
    Own,
}

#[derive(Debug)]
struct Hit {
    at: Range<usize>,
    what: What,
}

const SECRET_WORDS: &str = r"password|passwd|passphrase|contrase(?:ñ|n)a|clave|secret|token|api[_-]?key|access[_-]?key|private[_-]?key|auth[_-]?key|credential|credencial";

/// Los argumentos que van delante de una variable para otro programa, como `docker run -e CLAVE=valor`.
const PASSES: [&str; 5] = ["e", "env", "build-arg", "set", "var"];

macro_rules! patterns {
    ($($name:ident = $re:expr;)*) => {
        $(static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new(&$re).expect("regex fija"));)*
    };
}
patterns! {
    GAP = r"\{falta:(carpeta|archivo|texto|secreto):([^{}\n]{1,80})\}";
    // Las formas que tienen las credenciales de los servicios más comunes.
    KNOWN = concat!(
        r"(?s:-----BEGIN [A-Z ]*PRIVATE KEY-----.*?(?:-----END [A-Z ]*PRIVATE KEY-----|\z))",
        r"|\bgh[pousr]_[A-Za-z0-9]{20,}|\bgithub_pat_\w{20,}|\bglpat-[\w-]{16,}|\bnpm_[A-Za-z0-9]{30,}|\bhf_[A-Za-z0-9]{30,}",
        r"|\bsk-[\w-]{20,}|\b[rs]k_(?:live|test)_\w{10,}|\b(?:AKIA|ASIA)[0-9A-Z]{16}\b|\bAIza[\w-]{30,}",
        r"|\bxox[abprs]-[\w-]{10,}|\beyJ[\w-]{8,}\.eyJ[\w-]{8,}\.[\w-]*|\b\d{8,10}:AA[\w-]{30,}"
    );
    IN_URL = r"://[^/\s:@'{}]*:([^/\s@'{}]+)@";
    IN_QUERY = r#"(?i)[?&]((?:[\w-]*(?:token|api[_-]?key|access[_-]?key|signature|password|secret|clave))|key|sig|auth|pass|pwd)=([^&\s"'`#]+)"#;
    BEARER = r"(?i)\b(Bearer|Basic)\s+([A-Za-z0-9._~+/-]{12,}=*)";
    HEADER = r#"(?i)\bauthorization["']?\s*[:=]\s*["']?(?:(?:Bearer|Basic|Token)\s+)?([^\s"']+)"#;
    // `--clave=valor`, un argumento entero, y `CLAVE=valor` detrás de un `-e` que se la pasa a otro programa.
    FLAG = r"(?s)^--?([\w.-]+)=(.+)$";
    VARIABLE = r"(?s)^(\w+)=(.+)$";
    NAMED = format!(r#"(?i)([\w.-]*(?:{SECRET_WORDS})[\w-]*)["']?\s*(?:=|:)\s*(?:"([^"]+)"|'([^']+)'|([^\s"'&;,<>]+))"#);
    // En un script, `token = leer()` no es una credencial: tiene que ser un texto entre comillas o una variable de entorno.
    EQUALS = format!(r#"(?i)([\w.-]*(?:{SECRET_WORDS})[\w-]*)["']?\]?\s*=>?\s*(?:"([^"\n]+)"|'([^'\n]+)')"#);
    QUOTED = format!(r#"(?i)([\w.-]*(?:{SECRET_WORDS})[\w-]*)["']?\]?\s*(?::|,)\s*["']([^"'\s]*[^\W_][^"'\s]*)["']"#);
    ASSIGNED = format!(r#"(?m)^\s*(?:export\s+|set\s+|-\s+)?([A-Z][A-Z0-9_]*(?:{})[A-Z0-9_]*)\s*[=:]\s*([^\s"'`{{}}$<>,;()][^\s"'`{{}}<>,;()]*)"#, "PASSWORD|PASSWD|SECRET|TOKEN|API_?KEY|ACCESS_?KEY|PRIVATE_?KEY|CLAVE|CONTRASENA|CREDENTIAL");
    SECRET_NAME = format!(r"(?i){SECRET_WORDS}|(?:^|[_.-])(?:pass|pwd|pat|pin|jwt|psk|auth)(?:$|[_.-])|^(?:pg|db|mysql|redis)(?:pass|pwd)$");
    DRIVE = r"(?:^|[^A-Za-z0-9])([A-Za-z]:(?:\\+|/))";
    NETWORK = r#"(?:^|[\s"'`=(,;])(\\{2,4}[\w.$-]{3,}\\{1,2}[\w$.-]{2,})"#;
    UNIX = r#"(?:^|[\s"'`=:;,(\[]|file://)(/(?:home|Users|root|mnt|media|Volumes|[a-zA-Z]/Users)/)"#;
    MAIL = r"[\w.+-]+@[\w-]+(?:\.[\w-]+)+";
    LOCAL_NET = r"\b(?:192\.168|10\.\d{1,3}|172\.(?:1[6-9]|2\d|3[01]))\.\d{1,3}\.\d{1,3}\b";
}

/// En una orden o un script, lo que toma su valor de otro sitio o no es ninguno.
fn reference(v: &str) -> bool {
    static VARIABLE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^\\?(?:\$(?:env:)?\w+|\$\{\{?\w+(?::?\?[^}]*|:?-)?\}?\}|%\w+%|\$\(.*)$").expect("regex fija")
    });
    let v = v.trim();
    v.is_empty() || ["true", "false", "null", "none", "undefined"].contains(&&*v.to_lowercase()) || VARIABLE.is_match(v)
}

/// ¿Ese nombre es el de una contraseña? `TOKEN_FILE=/run/token` dice dónde está, no cuál es.
fn sensitive(name: &str, value: &str) -> bool {
    static WHERE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)[_-](?:file|path|dir|url|uri)$").expect("regex fija"));
    SECRET_NAME.is_match(name)
        && !name.to_lowercase().ends_with("stdin")
        && !(WHERE.is_match(name) && value.contains(['/', '\\']))
}

/// Lo escrito a mano en el valor de una contraseña. Lo que viene de una opción se queda: `Bearer {clave}` no dice nada.
/// Aquí no se mira cómo es el valor: corto, con barras o de ejemplo, quien le puso ese nombre dijo que era secreto.
fn typed(value: &str, spot: Spot) -> Vec<Range<usize>> {
    static MARK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{\{|\}\}|\{[^{}]*\}").expect("regex fija"));
    let marks: &Regex = if spot == Spot::Marks { &MARK } else { &GAP };
    let marks: Vec<_> = marks.find_iter(value).filter(|m| !["{{", "}}"].contains(&m.as_str())).collect();
    let starts = [0].into_iter().chain(marks.iter().map(|m| m.end()));
    let ends = marks.iter().map(|m| m.start()).chain([value.len()]);
    starts
        .zip(ends)
        .filter_map(|(from, to)| {
            let part = value[from..to].trim();
            let word = part.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
            let link = !marks.is_empty() && ["", "bearer", "basic", "token"].contains(&&*word);
            let at = from + value[from..to].find(part)?;
            (!part.is_empty() && !link).then(|| at..at + part.len())
        })
        .collect()
}

/// Todo lo que hay en un texto, en orden y sin solaparse. `name` es cómo se llama ese valor: su variable o su argumento.
fn scan(text: &str, spot: Spot, name: &str) -> Vec<Hit> {
    let mut out: Vec<Hit> = Vec::new();
    let mut add = |at: Range<usize>, what: What| {
        if !at.is_empty() && out.iter().all(|h| at.end <= h.at.start || at.start >= h.at.end) {
            out.push(Hit { at, what });
        }
    };
    for c in GAP.captures_iter(text) {
        let kind = Gap::ALL.iter().find(|(_, w)| *w == &c[1]).map_or(Gap::Text, |(g, _)| *g);
        add(c.get(0).unwrap().range(), What::Gap(kind, c[2].trim().into()));
    }
    // Primero lo que se llama como una contraseña, entero: un trozo reconocido por su forma no debe dejar el resto.
    let mut field = |name: &str, value: Range<usize>| {
        for part in typed(&text[value.clone()], spot) {
            let at = value.start + part.start..value.start + part.end;
            let sure = KNOWN.is_match(&text[at.clone()]);
            add(at, What::Secret { sure, name: name.into() });
        }
    };
    if sensitive(name, text) {
        field(name, 0..text.len());
    } else if spot == Spot::Marks
        && let Some(c) = FLAG.captures(text).or_else(|| VARIABLE.captures(text).filter(|_| PASSES.contains(&name)))
        && sensitive(&c[1], &c[2])
    {
        // Es el argumento entero, así que tampoco hay una consola que le dé otro sentido a `$` o a un espacio.
        field(&c[1], c.get(2).unwrap().range());
    }
    let secret = |sure, name: &str| What::Secret { sure, name: name.into() };
    for m in KNOWN.find_iter(text) {
        add(m.range(), secret(true, if name.is_empty() { "token" } else { name }));
    }
    // Con `what`, lo que hay antes ya dice que es una credencial. Sin él se mira su nombre.
    let mut group = |re: &Regex, what: Option<&str>| {
        for c in re.captures_iter(text) {
            let Some(m) = c.iter().skip(1).flatten().last() else { continue };
            let start = c.get(0).unwrap().start();
            // En `http://token:80` eso es un equipo y su puerto.
            let host = what.is_none() && (text[..start].ends_with("//") || text[..start].ends_with('@'));
            let value = m.as_str().strip_suffix("}}").unwrap_or(m.as_str());
            if host || reference(value) || (what.is_none() && !sensitive(&c[1], value)) {
                continue;
            }
            for part in typed(value, spot) {
                add(
                    m.start() + part.start..m.start() + part.end,
                    secret(false, what.filter(|w| !w.is_empty()).unwrap_or(c[1].trim_start_matches('-'))),
                );
            }
        }
    };
    group(&IN_URL, Some("contraseña"));
    group(&IN_QUERY, Some(""));
    group(&BEARER, Some("token"));
    group(&HEADER, Some("token"));
    match spot {
        Spot::Marks | Spot::Value | Spot::Disk => group(&NAMED, None),
        Spot::Script => {
            group(&EQUALS, None);
            group(&QUOTED, None);
            group(&ASSIGNED, None);
        }
        Spot::Prose => {}
    }
    for at in paths(text, spot) {
        add(at, What::Path);
    }
    for m in MAIL.find_iter(text) {
        let low = m.as_str().to_lowercase();
        let made_up = low.contains("@example.") || low.ends_with(".test") || low.ends_with(".example");
        if !made_up && !low.starts_with("git@") && !low.contains("noreply") {
            add(m.range(), What::Mail);
        }
    }
    out.sort_by_key(|h| h.at.start);
    out
}

/// Las rutas absolutas de un texto. Ante la duda se toma de más: mejor pedir una carpeta que enseñar su nombre.
fn paths(text: &str, spot: Spot) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    let mut starts: Vec<usize> = [&*DRIVE, &*NETWORK, &*UNIX]
        .iter()
        .flat_map(|re| re.captures_iter(text).map(|c| c.get(1).unwrap().start()))
        .collect();
    // Una carpeta personal puede estar en cualquier sitio.
    let home = people().home;
    if home.len() > 3 {
        starts.extend(text.match_indices(&home).map(|(i, _)| i));
    }
    // Donde se elige una carpeta o un archivo no hay duda, esté en `/srv` o en `/opt`.
    if spot == Spot::Disk && text.starts_with('/') {
        starts.push(0);
    }
    starts.sort();
    for from in starts {
        if out.last().is_some_and(|r| from < r.end) {
            continue;
        }
        let quote = text[..from].chars().next_back().filter(|c| ['"', '\'', '`'].contains(c));
        let stops = |i: usize, c: char| match (quote, spot) {
            // El `:` de la unidad es suyo; cualquier otro separa dos rutas.
            _ if c == '\n' || c == '{' || (c == ':' && i > 1) => true,
            (Some(q), _) => c == q || (c == '$' && spot == Spot::Script),
            (None, Spot::Script) => c.is_whitespace() || "\"'`<>|;,)&$".contains(c),
            (None, Spot::Prose) => "\"'`<>|;,()«»".contains(c),
            (None, _) => "\"<>|;,".contains(c),
        };
        let rest = &text[from..];
        let len = rest.char_indices().find(|(i, c)| stops(*i, *c)).map_or(rest.len(), |(i, _)| i);
        // «C:\Copias\Copia {ahora}»: lo que ya existe es la carpeta; el nombre lo termina el marcador.
        let whole = &rest[..len];
        let whole = match whole.rfind(['/', '\\']) {
            Some(bar) if rest[len..].starts_with('{') && bar > 3 => &whole[..bar],
            _ => whole,
        };
        let path = whole.trim_end_matches(|c: char| c.is_whitespace() || ['\\', '/', '.'].contains(&c));
        // La raíz de un disco no dice nada de nadie.
        if path.len() > 2 {
            out.push(from..from + path.len());
        }
    }
    out
}

/// La misma ruta, se escriba como se escriba.
fn norm(path: &str) -> String {
    static BARS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\\/]+").expect("regex fija"));
    let p = BARS.replace_all(path.trim(), "/").trim_end_matches('/').to_string();
    if p.as_bytes().get(1) == Some(&b':') { p.to_lowercase() } else { p }
}

/// Está en otro equipo. Solo con mirar si existe, Windows le mandaría tus credenciales.
fn remote(path: &str) -> bool {
    path.trim().replace('\\', "/").starts_with("//")
}

/// Donde Windows instala los programas: es igual para todos.
fn shared(path: &str) -> bool {
    let p = norm(path);
    let rest = p.get(2..).unwrap_or_default();
    ["/windows", "/program files", "/program files (x86)", "/programdata"]
        .iter()
        .any(|s| rest.strip_prefix(s).is_some_and(|r| r.is_empty() || r.starts_with('/')))
}

fn last(path: &str) -> String {
    norm_case(path).rsplit('/').next().unwrap_or_default().into()
}
fn norm_case(path: &str) -> String {
    path.trim().replace('\\', "/").trim_end_matches('/').into()
}

fn gap_for(path: &str) -> Gap {
    let p = Path::new(path);
    let (dir, file) = if remote(path) { (false, false) } else { (p.is_dir(), p.is_file()) };
    let named = p.extension().is_some_and(|e| (1..=10).contains(&e.len()));
    if file || (!dir && named) { Gap::File } else { Gap::Folder }
}

/// Cómo se llama quien usa este equipo, para no dejarlo escrito.
struct People {
    home: String,
    names: Vec<String>,
}
fn people() -> People {
    const COMMON: [&str; 10] =
        ["user", "usuario", "admin", "administrator", "root", "home", "runner", "users", "public", "maestro"];
    let var = |k: &str| env::var(k).unwrap_or_default();
    let home = if cfg!(windows) { var("USERPROFILE") } else { var("HOME") };
    let mut names = vec![last(&home), var("USERNAME"), var("USER"), var("COMPUTERNAME"), var("HOSTNAME")];
    names.retain(|n| n.chars().count() > 2 && !COMMON.contains(&&*n.to_lowercase()));
    names.sort();
    names.dedup();
    People { home, names }
}
fn mentions(text: &str, names: &[String]) -> Option<String> {
    let whole = |n: &&String| Regex::new(&format!(r"(?i)\b{}\b", regex::escape(n))).is_ok_and(|r| r.is_match(text));
    names.iter().find(whole).cloned()
}

// --- Recorrer una rutina ---

/// Un texto de la rutina: dónde está y cómo se llama.
struct Place {
    spot: Spot,
    /// En palabras, para mostrarlo.
    said: String,
    /// La variable, el argumento o la opción que lo recibe.
    name: String,
    /// La carpeta o el archivo que se elige en una opción, con su identificador.
    choice: Option<(String, Gap)>,
    /// La opción de texto que lo tiene de valor.
    typed_in: Option<String>,
    /// La opción dice que esto es de quien la usa, y cómo se llama.
    own: Option<String>,
    folder: bool,
    /// Lo crea el propio paso: es normal que aún no exista.
    made: bool,
}

/// Pasa por todos los textos de un documento, estén donde estén: un campo nuevo no se escapa.
fn walk(doc: &mut Value, visit: &mut dyn FnMut(&Place, &str) -> Option<String>) {
    let known = doc.clone();
    each(doc, &mut Vec::new(), &mut |path, text| {
        if let Some(place) = place(&known, path)
            && let Some(new) = visit(&place, text)
        {
            *text = new;
        }
    });
}

fn each(v: &mut Value, path: &mut Vec<String>, visit: &mut dyn FnMut(&[String], &mut String)) {
    let mut go = |key: String, v: &mut Value| {
        path.push(key);
        each(v, path, visit);
        path.pop();
    };
    match v {
        Value::Object(m) => m.iter_mut().for_each(|(k, v)| go(k.clone(), v)),
        Value::Array(l) => l.iter_mut().enumerate().for_each(|(i, v)| go(i.to_string(), v)),
        Value::String(s) => visit(path, s),
        _ => {}
    }
}

/// Una opción donde se escribe. Las demás guardan un sí, una de su lista o una ruta: por su nombre no son un secreto.
fn is_text(control: &Value) -> bool {
    !["switch", "choice", "file", "folder"].contains(&control["kind"].as_str().unwrap_or_default())
}

/// De los dos nombres de una opción, el que diga que es una contraseña.
fn called<'a>(id: &'a str, label: &'a str) -> &'a str {
    if SECRET_NAME.is_match(id) { id } else { label }
}

fn place(doc: &Value, path: &[String]) -> Option<Place> {
    let keys: Vec<&str> = path.iter().map(|p| p.as_str()).collect();
    let word = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let new = |spot, said: &str, name: &str| Place {
        spot,
        said: said.into(),
        name: name.into(),
        choice: None,
        typed_in: None,
        own: None,
        folder: false,
        made: false,
    };
    Some(match keys[..] {
        ["name"] => new(Spot::Prose, "El nombre", ""),
        ["about"] => new(Spot::Prose, "La descripción", ""),
        ["icon"] => new(Spot::Prose, "El sello", ""),
        ["repo"] => Place { folder: true, ..new(Spot::Disk, "La carpeta del proyecto", "") },
        ["folder"] => Place { folder: true, ..new(Spot::Disk, "La carpeta donde trabaja", "") },
        // Son nombres con un formato fijo; `check` no admite otra cosa.
        ["$schema"] | [.., "kind" | "id" | "control"] | ["memory", .., "source", _] => return None,
        ["controls", i, ref rest @ ..] => {
            let c = &doc["controls"][i.parse::<usize>().ok()?];
            let (id, label) = (word(&c["id"]), word(&c["label"]));
            let choice = match (rest, c["kind"].as_str()) {
                (["default"], Some("file")) => Some((id.clone(), Gap::File)),
                (["default"], Some("folder")) => Some((id.clone(), Gap::Folder)),
                _ => None,
            };
            let spot = match rest {
                ["label" | "help"] | [.., "label"] => Spot::Prose,
                _ if choice.is_some() => Spot::Disk,
                _ => Spot::Value,
            };
            let initial = *rest == ["default"];
            let text = initial && is_text(c);
            let own = (initial && c["personal"] == true && (text || choice.is_some())).then(|| label.clone());
            let name = if text { called(&id, &label) } else { "" };
            let typed_in = text.then(|| id.clone());
            Place { choice, typed_in, own, ..new(spot, &format!("Opción «{label}»"), name) }
        }
        [group @ ("steps" | "finally"), i, field, ref rest @ ..] => {
            let i = i.parse::<usize>().ok()?;
            let step = &doc[group][i];
            let which = if group == "steps" { "Paso" } else { "Paso final" };
            let at = format!("{which} {}, «{}»", i + 1, word(&step["label"]));
            match field {
                "label" => new(Spot::Prose, &at, ""),
                "script" => new(Spot::Script, &format!("{at}: su script"), ""),
                "env" => new(Spot::Marks, &format!("{at}: {}", rest.first()?), rest.first()?),
                "cmd" => {
                    // `--token abc`: el nombre está en el argumento anterior.
                    let n = rest.first()?.parse::<usize>().ok()?;
                    let before = n.checked_sub(1).map(|b| word(&step["cmd"][b])).unwrap_or_default();
                    let flag = before.starts_with('-') && !before.contains('=');
                    new(Spot::Marks, &at, if flag { before.trim_start_matches('-') } else { "" })
                }
                "to" => Place { made: true, ..new(Spot::Marks, &at, "") },
                "dir" | "ready" | "from" | "target" => new(Spot::Marks, &at, ""),
                _ => new(Spot::Value, &at, ""),
            }
        }
        ["memory", .., "values", id] => {
            let control = doc["controls"].as_array().and_then(|l| l.iter().find(|c| c["id"] == *id));
            let disk = control.is_some_and(|c| c["kind"] == "file" || c["kind"] == "folder");
            let label = control.map(|c| word(&c["label"])).unwrap_or_default();
            let text = control.is_none_or(is_text);
            let name = if text { called(id, &label) } else { "" };
            let spot = if disk { Spot::Disk } else { Spot::Value };
            Place {
                typed_in: control.filter(|_| text).map(|_| id.to_string()),
                ..new(spot, "Tus configuraciones guardadas", name)
            }
        }
        ["memory", ..] => new(Spot::Prose, "Tus configuraciones guardadas", ""),
        _ => new(Spot::Value, "Otro dato", ""),
    })
}

/// Cambia lo que `f` decida de cada hallazgo y deja lo demás como estaba.
fn rewrite(text: &str, hits: &[Hit], mut f: impl FnMut(&Hit, &str) -> Option<String>) -> String {
    let (mut out, mut done) = (String::new(), 0);
    for h in hits {
        let was = &text[h.at.clone()];
        out += &text[done..h.at.start];
        out += &f(h, was).unwrap_or_else(|| was.into());
        done = h.at.end;
    }
    out + &text[done..]
}

/// La rutina como documento, con el número del formato y sin lo que está vacío.
pub(super) fn document(r: &Routine, memory: Option<&Memory>) -> Value {
    fn empty(v: &Value) -> bool {
        matches!(v, Value::Null | Value::Bool(false))
            || v.as_str().is_some_and(str::is_empty)
            || v.as_array().is_some_and(Vec::is_empty)
            || v.as_object().is_some_and(Map::is_empty)
    }
    let mut body = serde_json::to_value(r).unwrap_or_default();
    let mut doc = Map::new();
    doc.insert("maestro".into(), FORMAT.into());
    if let Some(m) = body.as_object_mut() {
        m.shift_remove("id");
        // Un proyecto sin elegir sigue siendo un proyecto.
        m.retain(|k, v| !empty(v) || (k == "repo" && v.is_string()) || k == "steps");
        for c in m.get_mut("controls").and_then(Value::as_array_mut).into_iter().flatten() {
            c.as_object_mut().into_iter().for_each(|c| c.retain(|k, v| !empty(v) || k == "id" || k == "label"));
        }
        doc.append(m);
    }
    if let Some(m) = memory {
        let mut m = json!(m);
        // Los permisos no viajan ni vacíos: así nadie piensa que debería haberlos.
        m.as_object_mut().into_iter().for_each(|m| m.retain(|k, v| k != "trusted" && !empty(v)));
        doc.insert("memory".into(), m);
    }
    Value::Object(doc)
}

/// Lo que dice un documento ya cambiado. Los textos cambian, la forma no.
fn read(doc: Value) -> Result<(Routine, Option<Memory>), String> {
    // Se vuelve a escribir y a leer: `serde_json` no pasa bien los números de un `Value` a una enumeración.
    open(&doc.to_string())
}

fn open(text: &str) -> Result<(Routine, Option<Memory>), String> {
    #[derive(serde::Deserialize)]
    struct Backup {
        memory: Option<Memory>,
    }
    let r = parse(text)?;
    let b: Backup = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(explain)?;
    // Un permiso es de la persona y del equipo donde lo dio.
    Ok((r, b.memory.map(|m| Memory { trusted: Vec::new(), ..m })))
}

/// ¿Es de una versión que se entiende? Se mira antes que nada: lo que no se conoce no debe parecer un error de quien la escribió.
pub(super) fn supported(text: &str) -> Result<(), String> {
    #[derive(serde::Deserialize)]
    struct Head {
        maestro: Option<Value>,
    }
    // Si ni siquiera es un JSON, ya lo dirá quien lea la rutina.
    let Ok(Head { maestro: Some(v) }) = serde_json::from_str(text) else { return Ok(()) };
    match v.as_u64() {
        Some(FORMAT) => Ok(()),
        Some(n) if n > FORMAT => Err(format!(
            "Esta rutina usa el formato {n} y este Maestro entiende hasta el {FORMAT}. Actualízalo y vuelve a abrirla."
        )),
        _ => Err(format!("En «maestro» va el número del formato, que ahora es {FORMAT}. Escribiste {v}.")),
    }
}

/// Lo que dijo quien lee el JSON, en español y con dónde mirar.
pub(super) fn explain(e: serde_json::Error) -> String {
    patterns! {
        FIELD = r"^unknown field `(.*?)`(?:, expected (?:one of )?(.*?))?(?: at line|$)";
        TWICE = r"^duplicate field `(.*?)`";
        MISSING = r"^missing field `(.*?)`";
        VARIANT = r"^unknown variant `(.*?)`, expected (?:one of )?(.*?)(?: at line|$)";
        TYPE = r"^invalid type: (.*?), expected (.*?)(?: at line|$)";
    }
    let raw = e.to_string();
    let list = |s: Option<regex::Match>| s.map_or("", |m| m.as_str()).replace('`', "").replace(" or ", ", ");
    let what = if let Some(c) = FIELD.captures(&raw) {
        format!("no conozco el campo «{}». Aquí caben: {}.", &c[1], list(c.get(2)))
    } else if let Some(c) = TWICE.captures(&raw) {
        format!("«{}» está dos veces en el mismo sitio.", &c[1])
    } else if let Some(c) = MISSING.captures(&raw) {
        format!("falta «{}».", &c[1])
    } else if let Some(c) = VARIANT.captures(&raw) {
        format!("«{}» no es una opción. Las que hay: {}.", &c[1], list(c.get(2)))
    } else if let Some(c) = TYPE.captures(&raw) {
        let say = |s: &str| {
            let words = [
                ("a sequence", "una lista entre corchetes"),
                ("sequence", "una lista"),
                ("a map", "un objeto entre llaves"),
                ("map", "un objeto"),
                ("a string", "un texto entre comillas"),
                ("string", "el texto"),
                ("a boolean", "true o false"),
                ("boolean", "el valor"),
                ("integer", "el número"),
                ("floating point", "el número"),
                ("null", "nada"),
            ];
            let found = words.iter().find(|(en, _)| s.starts_with(en));
            match found {
                Some((en, es)) => format!("{es}{}", &s[en.len()..]),
                None if s.starts_with(['u', 'i']) && s[1..].parse::<u8>().is_ok() => "un número entero".into(),
                None if s.starts_with("struct") => "un objeto entre llaves".into(),
                None => s.into(),
            }
        };
        format!("encontré {} donde iba {}.", say(&c[1]), say(&c[2]))
    } else if e.is_syntax() || e.is_eof() {
        "el JSON no está bien escrito. Suele ser una coma, una comilla o una llave de más o de menos.".into()
    } else {
        raw
    };
    format!("No puedo leer la rutina (línea {}, columna {}): {what}", e.line(), e.column())
}

// --- Compartir ---

/// Algo que se quitó, o que se quitaría si no pidieras dejarlo.
#[derive(Debug, Clone, Serialize)]
pub struct Taken {
    pub kind: Gap,
    /// Lo que había. Las credenciales, tapadas.
    pub was: String,
    /// Cómo lo verá quien la reciba.
    pub name: String,
    pub places: Vec<String>,
    /// Una contraseña dentro de un script no se puede pedir: quien la reciba tendrá que editarlo.
    pub by_hand: bool,
    /// Puede dejarse si no era lo que parecía.
    pub can_keep: bool,
    pub kept: bool,
}

#[derive(Debug, Serialize)]
pub struct Export {
    /// Nombre propuesto para el archivo.
    pub file: String,
    pub text: String,
    pub taken: Vec<Taken>,
    /// Lo que conviene mirar antes de darla.
    pub notes: Vec<String>,
}

/// Prepara una rutina para salir de aquí. Una plantilla pierde lo que es de este equipo; un respaldo lo conserva, junto
/// a lo que se recuerda de ella. `keep` son los hallazgos que la persona dice que no hay que quitar.
pub fn export(id: &str, backup: bool, keep: &[usize]) -> Result<Export, String> {
    let (r, m) = (get(id)?, memory(id));
    pack(r, backup.then_some(m), keep)
}

fn pack(r: Routine, memory: Option<Memory>, keep: &[usize]) -> Result<Export, String> {
    let backup = memory.is_some();
    let secret: Vec<String> = r.secret_ids();
    let ids: Vec<String> = r.controls.iter().map(|c| c.id.clone()).collect();
    let r = lean(r);
    let memory = memory.map(|mut m| {
        m.trusted.clear();
        for v in m.presets.iter_mut().map(|p| &mut p.setup.values).chain([&mut m.last.values]) {
            v.retain(|k, _| ids.contains(k) && !secret.contains(k));
        }
        m
    });
    let mut doc = document(&r, memory.as_ref());
    let mut taken: Vec<Taken> = Vec::new();
    let mut index: BTreeMap<String, usize> = BTreeMap::new();
    // Lo que había de verdad en lo que no se enseña, para ver si se repite en otro sitio. Y las opciones de texto que
    // resultaron ser una contraseña.
    let (mut private, mut hidden) = (Vec::<(usize, String)>::new(), Vec::<String>::new());
    let mut stays: Vec<String> = Vec::new();
    walk(&mut doc, &mut |at, text| {
        let mut hits = scan(text, at.spot, &at.name);
        let of = |f: fn(&What) -> bool| hits.iter().any(|h| f(&h.what));
        let known =
            of(|w| matches!(w, What::Gap(..) | What::Secret { .. })) || (at.choice.is_some() && !hits.is_empty());
        if at.own.is_some() && !backup && !known {
            hits = vec![Hit { at: 0..text.len(), what: What::Own }];
        }
        let mut cleared = false;
        let new = rewrite(text, &hits, |h, was| {
            let (key, kind, name, can_keep) = match &h.what {
                What::Gap(..) => return None,
                What::Path if backup || shared(was) => return None,
                What::Mail if backup => return None,
                What::Path => {
                    let kind =
                        at.choice.as_ref().map_or_else(|| if at.folder { Gap::Folder } else { gap_for(was) }, |c| c.1);
                    let name = last(was);
                    let person = people();
                    let own = norm(was) == norm(&person.home) || mentions(&name, &person.names).is_some();
                    let word = if kind == Gap::File { "archivo" } else { "carpeta" };
                    (norm(was), kind, if own { format!("{word} personal") } else { name }, true)
                }
                What::Mail => (was.to_lowercase(), Gap::Text, "correo".into(), true),
                What::Own => {
                    let kind = at.choice.as_ref().map_or(Gap::Text, |c| c.1);
                    (format!("de {}", at.said), kind, at.own.clone().unwrap_or_default(), true)
                }
                // Con su propia clave: el mismo texto puede ser también una ruta.
                What::Secret { sure, name } => (format!("secreto {was}"), Gap::Secret, name.clone(), !sure),
            };
            let n = *index.entry(key).or_insert_with(|| {
                let mut name: String = name.chars().filter(|c| !"{}\n\r".contains(*c)).take(60).collect();
                if name.trim().is_empty() {
                    name = "dato".into();
                }
                let base = name.clone();
                let repeated = |n: &str| taken.iter().any(|t| t.name == n);
                for i in 2.. {
                    if !repeated(&name) {
                        break;
                    }
                    name = format!("{base} {i}");
                }
                let was = if kind == Gap::Secret { steps::HIDDEN.into() } else { was.to_string() };
                taken.push(Taken {
                    kind,
                    was,
                    name,
                    places: Vec::new(),
                    by_hand: false,
                    can_keep,
                    kept: can_keep && keep.contains(&taken.len()),
                });
                taken.len() - 1
            });
            let t = &mut taken[n];
            t.by_hand |= t.kind == Gap::Secret && at.spot == Spot::Script;
            if !t.places.contains(&at.said) {
                t.places.push(at.said.clone());
            }
            if t.kept {
                stays.extend(at.own.clone());
                return None;
            }
            if matches!(h.what, What::Secret { .. } | What::Own) && !private.iter().any(|(i, w)| *i == n && w == was) {
                private.push((n, was.into()));
            }
            // Un hueco en una opción de texto solo se podría rellenar escribiéndolo en el archivo.
            if let (What::Secret { .. }, Some(id)) = (&h.what, &at.typed_in) {
                hidden.push(id.clone());
                cleared = true;
            }
            cleared |= at.choice.is_some() || h.what == What::Own;
            Some(t.kind.write(&t.name))
        });
        // Una opción sin valor ya se pide al ejecutar: no hace falta un hueco.
        Some(if cleared { String::new() } else { new })
    });
    let mut notes = Vec::new();
    if !backup {
        let who = people();
        walk(&mut doc, &mut |at, text| {
            if let Some(n) = mentions(text, &who.names) {
                notes.push(format!("Todavía dice «{n}», que es tu nombre de usuario o el de tu equipo. {}.", at.said));
            }
            if let Some(ip) = LOCAL_NET.find(text) {
                notes.push(format!("Nombra {}, una dirección de tu red. {}.", ip.as_str(), at.said));
            }
            None
        });
        for name in &stays {
            notes.push(format!("«{name}» está marcada como dato tuyo y su valor se queda en el archivo."));
        }
        for c in r.controls.iter().filter(|c| c.personal && c.kind == ControlKind::Choice) {
            notes.push(format!(
                "«{}» está marcada como dato tuyo, y lo que se puede elegir en ella se queda en el archivo. Repásalo.",
                c.label
            ));
        }
        notes.dedup();
    }
    for c in r.controls.iter().filter(|c| c.kind == ControlKind::Choice) {
        if SECRET_NAME.is_match(&c.id) || SECRET_NAME.is_match(&c.label) {
            notes.push(format!("«{}» se llama como una contraseña, y lo que se puede elegir en ella se queda en el archivo. Si lo es, cámbiala a contraseña.", c.label));
        }
    }
    for (i, was) in private.iter().filter(|(_, was)| was.chars().count() > 3) {
        let mut places: Vec<String> = Vec::new();
        walk(&mut doc, &mut |at, text| {
            if text.contains(was) && !places.contains(&at.said) {
                places.push(at.said.clone());
            }
            None
        });
        if !places.is_empty() {
            let (name, places) = (&taken[*i].name, places.join("; "));
            notes.push(format!("Quité «{name}», pero lo mismo sigue escrito en otro sitio: {places}. Repásalo."));
        }
    }
    let (mut r, mut memory) = read(doc)?;
    for c in r.controls.iter_mut().filter(|c| hidden.contains(&c.id)) {
        (c.kind, c.default) = (ControlKind::Secret, String::new());
    }
    if let Some(m) = &mut memory {
        for v in m.presets.iter_mut().map(|p| &mut p.setup.values).chain([&mut m.last.values]) {
            v.retain(|k, _| !hidden.contains(k));
        }
    }
    let r = vaulted(r)?;
    r.check()?;
    let mut head = Map::new();
    head.insert("$schema".into(), SCHEMA_URL.into());
    if let Value::Object(mut m) = document(&r, memory.as_ref()) {
        head.append(&mut m);
    }
    let day = if backup { chrono::Local::now().format("-respaldo-%Y-%m-%d").to_string() } else { String::new() };
    Ok(Export {
        file: format!("{}{day}.maestro.json", slug(&r.name)),
        text: serde_json::to_string_pretty(&Value::Object(head)).map_err(|e| e.to_string())? + "\n",
        taken,
        notes,
    })
}

/// Sin lo que no usa: al cambiar un paso o una opción de tipo quedan restos, y ahí también puede haber algo tuyo.
fn lean(mut r: Routine) -> Routine {
    if r.repo.is_some() {
        r.folder = None;
    }
    for c in &mut r.controls {
        if c.kind != ControlKind::Choice {
            c.options.clear();
        }
        let fits = match c.kind {
            ControlKind::Secret => false,
            ControlKind::Switch => ["true", "false"].contains(&&*c.default),
            ControlKind::Choice => c.options.iter().any(|o| o.value == c.default),
            _ => true,
        };
        if !fits {
            c.default.clear();
        }
    }
    for s in r.steps.iter_mut().chain(&mut r.finally) {
        let old = std::mem::take(s);
        let base = Step { label: old.label, kind: old.kind, when: old.when, optional: old.optional, ..Step::default() };
        *s = match old.kind {
            Kind::Copy => Step { from: old.from, to: old.to, ..base },
            Kind::Open => Step { target: old.target, ..base },
            Kind::Run | Kind::Serve => Step {
                cmd: old.cmd,
                script: old.script,
                dir: old.dir,
                env: old.env,
                inputs: if old.kind == Kind::Run { old.inputs } else { Vec::new() },
                outputs: if old.kind == Kind::Run { old.outputs } else { Vec::new() },
                ready: if old.kind == Kind::Serve { old.ready } else { String::new() },
                limit: old.limit,
                retries: old.retries,
                ..base
            },
        };
    }
    r
}

/// Un secreto que falta en un campo con marcadores pasa a ser una opción secreta: así nunca se escribe en la rutina.
fn vaulted(r: Routine) -> Result<Routine, String> {
    let mut taken: Vec<String> = r.controls.iter().map(|c| c.id.clone()).chain(BUILT_IN.map(String::from)).collect();
    let mut new: Vec<(String, String)> = Vec::new();
    let mut doc = document(&r, None);
    walk(&mut doc, &mut |at, text| {
        if at.spot != Spot::Marks {
            return None;
        }
        Some(rewrite(text, &scan(text, at.spot, ""), |h, _| {
            let What::Gap(Gap::Secret, name) = &h.what else { return None };
            if let Some((id, _)) = new.iter().find(|(_, n)| n == name) {
                return Some(format!("{{{id}}}"));
            }
            let base = slug(name).replace('-', "_");
            // Un marcador empieza por letra.
            let base =
                if base.starts_with(|c: char| c.is_ascii_lowercase()) { base } else { format!("secreto_{base}") };
            let id = (1..)
                .map(|n| if n == 1 { base.clone() } else { format!("{base}_{n}") })
                .find(|i| !taken.contains(i))?;
            taken.push(id.clone());
            new.push((id.clone(), name.clone()));
            Some(format!("{{{id}}}"))
        }))
    });
    let (mut out, _) = read(doc)?;
    out.id = r.id;
    out.controls.extend(new.into_iter().map(|(id, label)| super::Control {
        id,
        label,
        kind: ControlKind::Secret,
        ..Default::default()
    }));
    Ok(out)
}

// --- Recibir ---

/// Algo que hay que decidir para que funcione en este equipo.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Need {
    /// Con qué se contesta en `settle`.
    pub key: String,
    pub kind: Gap,
    pub name: String,
    pub places: Vec<String>,
    /// Lo que decía, si es una ruta que aquí no existe.
    pub was: String,
    /// Sin esto no se puede ejecutar.
    pub required: bool,
}

/// Una que ya tienes y se le parece.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Twin {
    pub id: String,
    pub name: String,
    /// No cambia nada que importe.
    pub same: bool,
    /// Cómo se llamará la nueva si se guardan las dos.
    pub free: String,
}

/// Una rutina que se está revisando. Nada de esto se ha guardado ni ejecutado.
#[derive(Debug, Serialize)]
pub struct Arrival {
    pub routine: Routine,
    /// Si es un respaldo, lo que se recordaba de ella.
    pub memory: Option<Memory>,
    pub needs: Vec<Need>,
    pub twin: Option<Twin>,
    /// Programas que usa y no están en este equipo.
    pub missing: Vec<String>,
    pub notes: Vec<String>,
    /// Por qué no se puede guardar tal como está.
    pub problem: Option<String>,
}

/// Mira una rutina que llegó como texto.
pub fn arrive(text: &str) -> Result<Arrival, String> {
    let (mut r, memory) = open(unwrap(text))?;
    // Al abrirla, Git la buscaría en ese otro equipo. Se vuelve a elegir.
    let far =
        |p: &Option<std::path::PathBuf>| p.as_ref().map(|p| p.to_string_lossy().into_owned()).filter(|p| remote(p));
    if let Some(p) = far(&r.repo) {
        r.repo = Some(Gap::Folder.write(&last(&p)).into());
    }
    if let Some(p) = far(&r.folder) {
        r.folder = Some(Gap::Folder.write(&last(&p)).into());
    }
    let r = vaulted(r)?;
    let mut notes = Vec::new();
    // Caracteres que no se ven y cambian el orden de lo que se lee: así se disfraza una orden.
    let odd =
        |c: char| matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}');
    walk(&mut document(&r, None), &mut |at, text| {
        if text.contains(odd) {
            notes.push(format!("Lleva caracteres invisibles que pueden disfrazar lo que hace. {}.", at.said));
        }
        None
    });
    let twin = twin(&r);
    Ok(look(r, memory, twin, notes))
}

/// Mira qué le falta a una que ya está guardada.
pub fn adapt(id: &str) -> Result<Arrival, String> {
    Ok(look(get(id)?, Some(memory(id)), None, Vec::new()))
}

/// Rellena lo que le faltaba a una guardada, también en lo que se recuerda de ella.
pub fn adapted(id: &str, answers: &BTreeMap<String, String>) -> Result<(), String> {
    let old = memory(id);
    let (r, new) = settle(get(id)?, Some(old.clone()), answers)?;
    save(r)?;
    // Los permisos son de esta misma rutina en este equipo: siguen valiendo.
    super::remember(id, |m| *m = Memory { trusted: old.trusted, ..new.unwrap_or_default() }).map(drop)
}

fn look(r: Routine, memory: Option<Memory>, twin: Option<Twin>, notes: Vec<String>) -> Arrival {
    let mut missing: Vec<String> = Vec::new();
    for name in r.steps.iter().chain(&r.finally).filter_map(|s| steps::needs(s.cmd.first()?)) {
        if steps::locate(name, None).is_none() && !missing.iter().any(|m| m == name) {
            missing.push(name.into());
        }
    }
    Arrival { needs: needs(&r, memory.as_ref()), problem: r.check().err(), routine: r, memory, twin, missing, notes }
}

/// Lo que pega una persona o contesta una IA suele venir con algo alrededor.
fn unwrap(text: &str) -> &str {
    let t = text.trim_start_matches('\u{feff}').trim();
    if t.starts_with('{') {
        return t;
    }
    t.find('{').zip(t.rfind('}')).filter(|(a, b)| a < b).map_or(t, |(a, b)| &t[a..=b])
}

/// Con qué se contesta un hallazgo, si es de los que hay que contestar.
fn key(at: &Place, h: &Hit, was: &str) -> Option<String> {
    match &h.what {
        // Una contraseña contestada aquí acabaría escrita en el archivo.
        What::Gap(Gap::Secret, _) => None,
        What::Gap(..) => Some(was.into()),
        What::Path => Some(at.choice.as_ref().map_or_else(|| norm(was), |(id, _)| format!("@{id}"))),
        _ => None,
    }
}

fn needs(r: &Routine, memory: Option<&Memory>) -> Vec<Need> {
    let mut out: Vec<Need> = Vec::new();
    let mut add =
        |key: String, kind, name: String, was: &str, required, at: &str| match out.iter_mut().find(|n| n.key == key) {
            Some(n) if n.places.iter().any(|p| p == at) => {}
            Some(n) => n.places.push(at.into()),
            None => out.push(Need { key, kind, name, places: vec![at.into()], was: was.into(), required }),
        };
    let label = |id: &str| r.controls.iter().find(|c| c.id == id).map_or(id.to_string(), |c| c.label.clone());
    for c in r.controls.iter().filter(|c| c.default.is_empty()) {
        let kind = match c.kind {
            ControlKind::File => Gap::File,
            ControlKind::Folder => Gap::Folder,
            ControlKind::Text if c.personal => Gap::Text,
            _ => continue,
        };
        add(format!("@{}", c.id), kind, c.label.clone(), "", false, &format!("Opción «{}»", c.label));
    }
    walk(&mut document(r, memory), &mut |at, text| {
        for h in scan(text, at.spot, "") {
            let was = &text[h.at.clone()];
            let key = key(at, &h, was).unwrap_or_else(|| was.into());
            match &h.what {
                What::Gap(kind, name) => add(key, *kind, name.clone(), "", true, &at.said),
                // Las de otro equipo no se comprueban: se dice que hay que mirarlas.
                What::Path if remote(was) || !there(&norm_case(was), at.made) => {
                    let kind =
                        if at.folder { Gap::Folder } else { at.choice.as_ref().map_or_else(|| gap_for(was), |c| c.1) };
                    let name = at.choice.as_ref().map_or_else(|| last(was), |(id, _)| label(id));
                    add(key, kind, name, was, false, &at.said);
                }
                _ => {}
            }
        }
        None
    });
    out
}

fn there(path: &str, made: bool) -> bool {
    let p = Path::new(path);
    p.exists() || (made && p.parent().is_some_and(Path::is_dir))
}

/// El primer hueco que queda en una rutina. Con él dentro, una orden no diría lo que su autor quiso.
pub(super) fn gap(r: &Routine) -> Option<String> {
    GAP.captures(&document(r, None).to_string()).map(|c| c[2].trim().to_string())
}

/// Pone cada respuesta donde faltaba. Lo que no se contesta se queda como está.
pub fn settle(
    r: Routine,
    memory: Option<Memory>,
    answers: &BTreeMap<String, String>,
) -> Result<(Routine, Option<Memory>), String> {
    let clean = |v: &String| v.trim().trim_matches('"').trim().to_string();
    let answers: BTreeMap<&String, String> =
        answers.iter().map(|(k, v)| (k, clean(v))).filter(|(_, v)| !v.is_empty()).collect();
    let id = r.id.clone();
    let mut doc = document(&r, memory.as_ref());
    let mut wrong = None;
    walk(&mut doc, &mut |at, text| {
        Some(rewrite(text, &scan(text, at.spot, ""), |h, was| {
            let v = answers.get(&key(at, h, was)?)?;
            Some(match at.spot {
                Spot::Marks => v.replace('{', "{{").replace('}', "}}"),
                Spot::Script => {
                    // Ahí dentro es código: una barra invertida o una comilla cambiarían lo que dice.
                    let v = if matches!(h.what, What::Path | What::Gap(Gap::File | Gap::Folder, _)) {
                        v.replace('\\', "/")
                    } else {
                        v.clone()
                    };
                    if v.contains(['"', '\'', '`', '$', '\\', '\n']) {
                        wrong = Some(format!(
                            "«{v}» lleva comillas u otros signos que romperían un script. Escríbelo a mano al editar la rutina."
                        ));
                        return None;
                    }
                    v
                }
                _ => v.clone(),
            })
        }))
    });
    if let Some(e) = wrong {
        return Err(e);
    }
    let (mut r, memory) = read(doc)?;
    r.id = id;
    // Una opción que llegó sin valor no tiene nada que reemplazar.
    for c in r.controls.iter_mut().filter(|c| c.default.is_empty()) {
        if let Some(v) = answers.get(&format!("@{}", c.id)) {
            c.default = v.clone();
        }
    }
    Ok((r, memory))
}

/// La que ya tienes con el mismo nombre o el mismo contenido.
fn twin(r: &Routine) -> Option<Twin> {
    // Se compara sin lo de cada equipo: una tuya que compartiste y vuelve sigue siendo la misma.
    let bare = |r: &Routine| {
        let packed = pack(Routine { id: String::new(), ..r.clone() }, None, &[]);
        packed.map(|e| e.text).unwrap_or_else(|_| text(r))
    };
    let mine: Vec<Routine> = all().into_iter().filter_map(|s| s.routine).collect();
    let ours = bare(r);
    let like = |m: &&Routine| plain(m.name.trim()) == plain(r.name.trim());
    let same = mine.iter().find(|m| text(m) == text(r)).or_else(|| mine.iter().find(|m| bare(m) == ours));
    let found = same.or_else(|| mine.iter().find(like))?;
    Some(Twin { id: found.id.clone(), name: found.name.clone(), same: same.is_some(), free: free(&r.name, &mine) })
}

fn free(name: &str, mine: &[Routine]) -> String {
    let name = name.trim();
    let taken = |n: &str| mine.iter().any(|m| plain(&m.name) == plain(n));
    let names = (1..).map(|n| if n == 1 { name.to_string() } else { format!("{name} ({n})") });
    names.into_iter().find(|n| !taken(n)).unwrap_or_default()
}

/// Guarda una que llegó, ya revisada. Con `replace`, en lugar de una tuya, que va a la Papelera.
pub fn receive(
    r: Routine,
    memory: Option<Memory>,
    answers: &BTreeMap<String, String>,
    replace: Option<&str>,
) -> Result<String, String> {
    let (mut r, memory) = settle(r, memory, answers)?;
    // Ni el identificador ni los permisos llegan de fuera, los mande quien los mande.
    r.id.clear();
    let memory = memory.map(|m| Memory { trusted: Vec::new(), ..m });
    r.check()?;
    let as_text = |m: &Memory| serde_json::to_string_pretty(m).map_err(|e| e.to_string());
    match replace {
        None => {
            r.name = free(&r.name, &all().into_iter().filter_map(|s| s.routine).collect::<Vec<_>>());
            let id = save(r)?;
            store::write(&memory_file(&id), &as_text(&memory.unwrap_or_default())?).inspect_err(|_| {
                // A medias no: al volver a intentarlo habría dos.
                let _ = fs::remove_file(store::home().join(file(&id)));
            })?;
            Ok(id)
        }
        Some(id) => {
            let path = get_file(id)?;
            if !run::ours(true) {
                return Err(run::OTHER.into());
            }
            if active().iter().any(|v| v.routine == id) {
                return Err("La que quieres reemplazar está en marcha. Detenla antes.".into());
            }
            if history().iter().any(|v| v.routine == id && v.can_clean) {
                return Err("La que quieres reemplazar dejó algo por recoger. Ábrela, recógelo o descártalo, y vuelve a intentarlo.".into());
            }
            r.name = r.name.trim().into();
            let new = as_text(&memory.unwrap_or(Memory { trusted: Vec::new(), ..super::memory(id) }))?;
            swap(id, &path, &r, &new)?;
            Ok(id.into())
        }
    }
}

/// Pone `r` en el lugar de otra y manda la anterior a la Papelera. O cambia todo, o la de antes se queda como estaba,
/// con su memoria y sus contraseñas. En ningún momento la nueva convive con los permisos o las contraseñas de la otra.
fn swap(id: &str, path: &Path, r: &Routine, new: &str) -> Result<(), String> {
    let (name, remembered) = (file(id), memory_file(id));
    let aside = |what: &str| format!("{name}.{what}");
    let clear = || {
        for what in ["nueva", "previa"] {
            let _ = fs::remove_file(store::home().join(aside(what)));
        }
    };
    // Las dos quedan ya en el disco: después basta con cambiarles el nombre, que no falla por falta de sitio.
    let old = fs::read_to_string(path).map_err(|e| format!("No pude leer la que quieres reemplazar: {e}"))?;
    store::write(&aside("previa"), &old)
        .and_then(|()| store::write(&aside("nueva"), &text(r)))
        .inspect_err(|_| clear())?;
    let memory = store::read(&remembered);
    // También las que quedaran con el nombre de una opción de la nueva.
    let mut ids: Vec<String> = get(id).map(|r| r.secret_ids()).unwrap_or_default();
    ids.extend(r.secret_ids());
    ids.sort();
    ids.dedup();
    if let Err(e) = trash::delete(path) {
        clear();
        return Err(format!("No pude enviar la anterior a la Papelera, así que no cambié nada: {e}"));
    }
    let put = |what: &str| fs::rename(store::home().join(aside(what)), path).map_err(|e| e.to_string());
    let mut taken = Vec::new();
    let done = store::write(&remembered, new).and_then(|()| take_secrets(id, &ids)).and_then(|secrets| {
        taken = secrets;
        put("nueva")
    });
    let Err(e) = done else {
        clear();
        return Ok(());
    };
    let mut lost: Vec<&str> = Vec::new();
    if put("previa").is_err() {
        lost.push("la rutina, que está en la Papelera");
    }
    let back = if store::read(&remembered) == memory {
        Ok(())
    } else if memory.is_empty() {
        let _ = fs::remove_file(store::home().join(&remembered));
        Ok(())
    } else {
        store::write(&remembered, &memory)
    };
    if back.is_err() {
        lost.push("lo que recordaba de ella");
    }
    if !give_secrets(id, &taken) {
        lost.push("alguna de sus contraseñas, que tendrás que escribir otra vez");
    }
    // La previa solo sigue ahí si no pudo volver a su sitio: esa no se borra.
    let _ = fs::remove_file(store::home().join(aside("nueva")));
    Err(match lost[..] {
        [] => format!("No pude reemplazarla y dejé la anterior como estaba. {e}"),
        _ => format!("No pude reemplazarla. {e} Tampoco pude devolver {}.", lost.join(", ni ")),
    })
}

// --- Ayuda para escribirlas ---

/// La referencia del formato, para leerla aquí. Los enlaces de la wiki solo funcionan en la wiki.
pub fn guide() -> String {
    static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[\[([^|\]]+)\|([^\]]+)\]\]").expect("regex fija"));
    LINK.replace_all(GUIDE, "[$1](https://github.com/ErvingMiranda/Maestro-Toolbox/wiki/$2)").into()
}

/// Todo lo que necesita saber una IA para escribir una.
pub fn for_ai() -> String {
    format!(
        "Quiero que escribas una rutina de Maestro: un archivo JSON con pasos que mi equipo ejecutará con un botón. \
         Abajo tienes la referencia completa del formato. Usa solo los campos que describe. Donde no sepas una ruta, \
         un correo o un dato mío, escribe un hueco como {{falta:carpeta:mi proyecto}}. No escribas nunca contraseñas: \
         usa una opción de tipo secret. Responde solo con el JSON.\n\n\
         Mi equipo usa {}. Lo que quiero que haga la rutina es:\n\n(escríbelo aquí)\n\n---\n\n{}",
        match env::consts::OS {
            "windows" => "Windows",
            "macos" => "macOS",
            _ => "Linux",
        },
        guide()
    )
}

/// Comprueba una rutina sin guardarla ni ejecutarla, y cuenta qué falta.
pub fn validate(text: &str) -> Result<String, String> {
    let a = arrive(text)?;
    if let Some(e) = a.problem {
        return Err(e);
    }
    let many = |n: usize, one: &str, more: &str| format!("{n} {}", if n == 1 { one } else { more });
    let r = &a.routine;
    let mut out = format!(
        "«{}» es válida: {} y {}.",
        r.name,
        many(r.steps.len() + r.finally.len(), "paso", "pasos"),
        many(r.controls.len(), "opción", "opciones")
    );
    for n in a.needs {
        let why = if n.required {
            "Falta elegir"
        } else if n.was.is_empty() {
            "Se puede elegir"
        } else {
            "No existe en este equipo"
        };
        out += &format!("\n- {why}: {} ({})", if n.was.is_empty() { &n.name } else { &n.was }, n.places.join("; "));
    }
    for m in a.missing {
        out += &format!("\n- No está instalado: {m}");
    }
    for n in a.notes {
        out += &format!("\n- {n}");
    }
    Ok(out)
}

// --- Pruebas ---

#[cfg(test)]
fn sample(home: &str) -> Routine {
    let text = json!({
        "name": "Cuaderno",
        "about": "Escríbeme a ana.solis@correo.com.ni",
        "repo": format!("{home}\\Proyectos\\cuaderno"),
        "ports": {"web": 5000},
        "controls": [
            {"id": "datos_mios", "label": "Mis datos", "kind": "folder", "default": format!("{home}\\Documents\\Mis datos"), "personal": true},
            {"id": "clave", "label": "Clave", "kind": "secret"},
            {"id": "modo", "label": "Modo", "kind": "choice", "default": "a", "options": [{"value": "a", "label": "A"}]}
        ],
        "steps": [
            {"label": "Preparar", "cmd": ["python"], "env": {
                "TIPO": format!("{}/bin/typst.exe", home.replace('\\', "/")),
                "API_KEY": "k3Yf9-Zq81LmmB",
                "MODO": "{modo}",
                "PROPIA": "{clave}",
                "SECRET_DE_PRUEBA": "ficticio"
             },
             "script": format!("ruta = r'{home}\\notas viejas\\x.db'\notra = \"{}\"\ntoken = leer()\nclave = 'p4ssW0rd-real'\n", home.replace('\\', "\\\\") + "\\\\Mis cosas")},
            {"label": "Subir", "cmd": ["git", "push", "https://ana:s3cr3ta99@example.com/x.git", "--token", "abcd1234efgh", "ghp_0123456789abcdefghij0123456789abcdef"]},
            {"label": "Copiar", "kind": "copy", "from": "{datos_mios}/x.db", "to": format!("{home}\\Copias\\{{ahora}}"),
             "cmd": [format!("{home}\\resto.exe")]},
            {"label": "Abrir", "kind": "open", "target": "C:\\Program Files\\App\\app.exe"}
        ],
        "finally": [{"label": "Recoger", "cmd": ["python", "-c", "print('/home/ana/x')"]}]
    });
    parse(&text.to_string()).unwrap()
}

#[test]
fn una_plantilla_no_cuenta_nada_tuyo_y_vuelve_a_servir() {
    let home = r"C:\Users\anasolis";
    let mine = Routine { id: "cuaderno".into(), ..sample(home) };
    mine.check().unwrap();
    let e = pack(mine.clone(), None, &[]).unwrap();
    for leak in [
        "anasolis",
        "ana.solis",
        "/home/ana",
        "s3cr3ta99",
        "p4ssW0rd",
        "k3Yf9",
        "ficticio",
        "abcd1234efgh",
        "ghp_",
        "Mis datos\\",
        "resto.exe",
    ] {
        assert!(!e.text.contains(leak), "se escapa «{leak}»:\n{}", e.text);
    }
    for stays in [
        "{modo}",
        "Program Files",
        "token = leer()",
        "{ahora}",
        "\"maestro\": 1",
        "\"$schema\"",
        "{falta:carpeta:cuaderno}",
    ] {
        assert!(e.text.contains(stays), "falta «{stays}»:\n{}", e.text);
    }
    assert!(!e.taken.iter().any(|t| t.was.contains("k3Yf9") || t.was.contains("s3cr3ta99")), "{:#?}", e.taken);

    // Al otro lado: hay que elegir lo que falta, y las contraseñas son opciones secretas sin valor.
    let a = arrive(&e.text).unwrap();
    assert_eq!((a.routine.id.as_str(), a.memory.is_some(), a.problem.clone()), ("", false, None));
    let secrets: Vec<_> = a.routine.controls.iter().filter(|c| c.kind == ControlKind::Secret).collect();
    assert!(secrets.len() >= 4 && secrets.iter().all(|c| c.default.is_empty()), "{secrets:#?}");
    assert!(gap(&a.routine).is_some());
    let there = store::test_home().join("en otro equipo {ñ}");
    let there = there.to_string_lossy().into_owned();
    let answers: BTreeMap<String, String> = a
        .needs
        .iter()
        .filter(|n| n.kind != Gap::Secret && n.kind != Gap::Text)
        .map(|n| (n.key.clone(), format!("\"{there}\"")))
        .collect();
    let (r, _) = settle(a.routine, None, &answers).unwrap();
    r.check().unwrap();
    assert_eq!(r.repo.as_deref(), Some(Path::new(&there)));
    assert_eq!(r.controls[0].default, there);
    // En una orden las llaves de la carpeta no son un marcador, y en un script las barras no son escapes.
    let doubled = there.replace('{', "{{").replace('}', "}}");
    assert_eq!(r.steps[2].to, format!("{doubled}\\{{ahora}}"));
    assert!(r.steps[0].script.contains(&there.replace('\\', "/")), "{}", r.steps[0].script);
}

#[test]
fn un_respaldo_conserva_lo_tuyo_menos_los_secretos_y_los_permisos() {
    let mut m = Memory { favorite: true, trusted: vec!["abc".into()], ..Memory::default() };
    m.last.values = BTreeMap::from([("clave".into(), "se-colo-aqui".into()), ("modo".into(), "a".into())]);
    m.presets.push(super::Preset { name: "La de siempre".into(), setup: m.last.clone() });
    let e = pack(sample(r"C:\Users\anasolis"), Some(m), &[]).unwrap();
    for gone in ["s3cr3ta99", "p4ssW0rd", "k3Yf9", "abcd1234efgh", "ghp_", "se-colo-aqui", "trusted"] {
        assert!(!e.text.contains(gone), "se escapa «{gone}»:\n{}", e.text);
    }
    assert!(
        e.text.contains(r"C:\\Users\\anasolis\\Proyectos\\cuaderno") && e.text.contains("ana.solis@"),
        "{}",
        e.text
    );
    let a = arrive(&e.text.replace("\"favorite\": true", "\"favorite\": true, \"trusted\": [\"abc\"]")).unwrap();
    let back = a.memory.unwrap();
    assert_eq!((back.favorite, back.trusted.len(), &*back.presets[0].name), (true, 0, "La de siempre"));
    assert_eq!(back.last.values.get("modo").map(String::as_str), Some("a"));
}

#[test]
fn lo_que_no_era_un_secreto_se_puede_dejar() {
    let r = parse(r#"{"name":"x","steps":[{"label":"a","cmd":["x","--clave=/abierto","token=maestra99","AKIAABCDEFGHIJKLMNOP"]}]}"#).unwrap();
    let e = pack(r.clone(), None, &[]).unwrap();
    let at = e.taken.iter().position(|t| t.can_keep && t.name == "token").unwrap();
    let e = pack(r.clone(), None, &(0..9).collect::<Vec<_>>()).unwrap();
    assert!(e.taken[at].kept && e.text.contains("maestra99") && !e.text.contains("AKIA"), "{}", e.text);
}

#[test]
fn encuentra_rutas_y_no_confunde_direcciones() {
    let found = |t: &str, s| paths(t, s).into_iter().map(|r| t[r].to_string()).collect::<Vec<_>>();
    let marks = |t| found(t, Spot::Marks);
    assert_eq!(marks(r"C:\a b\c"), [r"C:\a b\c"]);
    assert_eq!(marks(r"--in=D:\x\{hoy}.txt"), [r"D:\x"]);
    assert_eq!(marks(r"C:\Copias\Copia {ahora}"), [r"C:\Copias"]);
    assert_eq!(marks(r"D:\Copia {ahora}"), [r"D:\Copia"]);
    assert_eq!(marks(r"C:\uno;D:\dos"), [r"C:\uno", r"D:\dos"]);
    assert_eq!(marks(r"\\equipo\compartida\x"), [r"\\equipo\compartida\x"]);
    assert_eq!(marks("/home/ana/x:/Users/luis/y"), ["/home/ana/x", "/Users/luis/y"]);
    assert_eq!(marks("file:///home/ana/x"), ["/home/ana/x"]);
    // En un argumento, `/srv/x` puede ser cualquier cosa; donde se elige una carpeta, es una ruta.
    assert_eq!((marks("/srv/ana/x").len(), found("/srv/ana/x", Spot::Disk)), (0, vec!["/srv/ana/x".into()]));
    let r = r#"{"name":"a","repo":"/srv/ana/web","controls":[{"id":"c","label":"C","kind":"folder","default":"/opt/ana"}],"steps":[{"label":"a","kind":"open","target":"{c}"}]}"#;
    let mut doc = document(&parse(r).unwrap(), Some(&Memory::default()));
    doc["memory"]["last"]["values"]["c"] = "/data/ana".into();
    let mut seen = Vec::new();
    walk(&mut doc, &mut |at, text| {
        seen.extend(scan(text, at.spot, &at.name).into_iter().map(|h| text[h.at].to_string()));
        None
    });
    seen.sort();
    assert_eq!(seen, ["/data/ana", "/opt/ana", "/srv/ana/web"]);
    let none: [&str; 0] = [];
    for t in [
        "https://a.b/home/c",
        "http://localhost:3000/",
        "a:b",
        "frontend/src",
        "{datos}/x",
        ".venv/Scripts/python.exe",
        r"C:\",
    ] {
        assert_eq!(marks(t), none, "{t}");
    }
    let script = |t| found(t, Spot::Script);
    assert_eq!(script("p = r'C:\\mi carpeta\\x' + y"), ["C:\\mi carpeta\\x"]);
    assert_eq!(script("cp /home/ana/x y"), ["/home/ana/x"]);
    assert_eq!(script(r"cd C:\uno; dir"), [r"C:\uno"]);
}

#[test]
fn recibir_no_hereda_nada_y_explica_lo_que_no_entiende() {
    store::test_home();
    // Lo que llega sin versión sigue valiendo; lo que viene del futuro lo dice.
    let base = r#"{"name":"Llegada","steps":[{"label":"a","kind":"open","target":"https://a.b"}]}"#;
    let with = |extra: &str| base.replacen('{', &format!("{{{extra},"), 1);
    arrive(base).unwrap();
    arrive(&format!("Aquí la tienes:\n```json\n{base}\n```\nSuerte")).unwrap();
    let e = arrive(&with(r#""maestro":7,"nuevo":{}"#)).unwrap_err();
    assert!(e.contains("formato 7") && e.contains("Actualízalo"), "{e}");
    assert!(arrive(&with(r#""maestro":"uno""#)).unwrap_err().contains("formato"));
    let e = arrive(&base.replace("target", "destino")).unwrap_err();
    assert!(e.contains("«destino»") && e.contains("línea 1") && !e.contains("expected"), "{e}");
    let e = arrive(&base.replace("\"open\"", "\"abrir\"")).unwrap_err();
    assert!(e.contains("«abrir» no es una opción") && e.contains("serve"), "{e}");
    assert!(arrive("{\"name\":").unwrap_err().contains("no está bien escrito"));
    assert!(arrive(&with(r#""ports":[1]"#)).unwrap_err().contains("donde iba"));
    // Otro equipo de la red: no se mira, se vuelve a elegir.
    let a = arrive(&with(r#""repo":"\\\\malo\\x\\proyecto""#)).unwrap();
    assert!(a.needs.iter().any(|n| n.required && n.kind == Gap::Folder), "{a:#?}");
    assert!(arrive(&base.replace("https://a.b", "\u{202e}https://a.b")).unwrap().notes[0].contains("invisibles"));

    let none = BTreeMap::new();
    let trusting = Memory { trusted: vec!["abc".into()], favorite: true, ..Memory::default() };
    let a = arrive(base).unwrap();
    let id =
        receive(Routine { id: "../otra".into(), ..a.routine.clone() }, Some(trusting.clone()), &none, None).unwrap();
    assert_eq!((id.as_str(), memory(&id).trusted.len(), memory(&id).favorite), ("llegada", 0, true));
    // La misma otra vez: se nota, y si se quiere, se guarda con otro nombre.
    let twin = arrive(base).unwrap().twin.unwrap();
    assert_eq!((&*twin.id, twin.same, &*twin.free), ("llegada", true, "Llegada (2)"));
    let twin = arrive(&base.replace("https://a.b", "https://a.b/c")).unwrap().twin.unwrap();
    assert!(!twin.same);
    let two = receive(a.routine.clone(), None, &none, None).unwrap();
    assert_eq!((&*two, &*get(&two).unwrap().name), ("llegada-2", "Llegada (2)"));

    // Con un hueco se guarda, pero no se ejecuta; al rellenarlo, sí.
    let a = arrive(EXAMPLE).unwrap();
    assert!(a.problem.is_none() && a.needs.len() == 1, "{a:#?}");
    let id = receive(a.routine, None, &none, None).unwrap();
    let e = super::start(&id, super::Setup::default()).unwrap_err();
    assert!(e.contains("El proyecto de la web"), "{e}");
    let a = adapt(&id).unwrap();
    let answers = BTreeMap::from([(a.needs[0].key.clone(), store::test_home().to_string_lossy().into_owned())]);
    let (r, _) = settle(a.routine, None, &answers).unwrap();
    assert_eq!((r.id.as_str(), gap(&r)), (&*id, None));
}

#[test]
fn adaptar_una_guardada_cambia_tambien_lo_que_recuerda() {
    store::test_home();
    let r = parse(r#"{"name":"Por adaptar","controls":[{"id":"c","label":"C","kind":"folder"}],"steps":[{"label":"a","kind":"open","target":"{falta:carpeta:apuntes}/x {c}"}]}"#).unwrap();
    let id = save(r).unwrap();
    let old = store::test_home().join("ya no existe").to_string_lossy().into_owned();
    super::remember(&id, |m| {
        m.trusted = vec!["abc".into()];
        m.last.values.insert("c".into(), old.clone());
    })
    .unwrap();
    let needs = adapt(&id).unwrap().needs;
    assert_eq!(needs.len(), 3, "{needs:#?}");
    let here = store::test_home().to_string_lossy().into_owned();
    adapted(&id, &needs.iter().map(|n| (n.key.clone(), here.clone())).collect()).unwrap();
    let m = memory(&id);
    assert_eq!((m.last.values.get("c"), m.trusted.len()), (Some(&here), 1));
    assert!(get(&id).unwrap().steps[0].target.starts_with(&here) && adapt(&id).unwrap().needs.is_empty());
}

#[test]
fn reemplazar_olvida_permisos_y_contrasenas() {
    store::test_home();
    let r = parse(r#"{"name":"Reemplazable","controls":[{"id":"c","label":"C","kind":"secret"}],"steps":[{"label":"a","kind":"open","target":"https://a.b"}]}"#).unwrap();
    let id = save(r.clone()).unwrap();
    super::set_secret(&id, "c", Some("hola")).unwrap();
    super::remember(&id, |m| (m.trusted, m.favorite) = (vec!["abc".into()], true)).unwrap();
    let new = Routine { about: "otra".into(), ..r };
    assert_eq!(receive(new, None, &BTreeMap::new(), Some(&id)).unwrap(), id);
    let m = memory(&id);
    assert_eq!((m.trusted.len(), m.favorite, super::secrets(&id).len()), (0, true, 0));
    assert_eq!(get(&id).unwrap().about, "otra");
}

/// Si cambia un campo, la referencia, el esquema y lo que se entiende cambian a la vez.
#[test]
fn la_referencia_y_el_esquema_dicen_lo_mismo_que_el_programa() {
    fn fields<T: serde::de::DeserializeOwned>() -> Vec<String> {
        let e = serde_json::from_str::<T>(r#"{"¿?":0}"#).err().unwrap().to_string();
        let listed = e.split("expected").nth(1).unwrap().split(" at line").next().unwrap();
        listed.split('`').skip(1).step_by(2).map(String::from).collect()
    }
    let schema: Value = serde_json::from_str(SCHEMA).unwrap();
    let sorted = |mut l: Vec<String>| {
        l.sort();
        l
    };
    let listed = |v: &Value| sorted(v["properties"].as_object().unwrap().keys().cloned().collect());
    let of = |name: &str| schema["definitions"][name].clone();
    let own: Vec<String> = fields::<Routine>().into_iter().filter(|f| f != "id").collect();
    let pairs = [
        (sorted(own), listed(&schema)),
        (sorted(fields::<super::Control>()), listed(&of("opcion"))),
        (sorted(fields::<Step>()), listed(&of("paso"))),
        (sorted(fields::<super::Choice>()), listed(&of("opcion")["properties"]["options"]["items"])),
        (sorted(fields::<super::When>()), listed(&of("paso")["properties"]["when"]["items"])),
    ];
    for (real, written) in pairs {
        assert_eq!(real, written);
        for f in real {
            assert!(
                GUIDE.contains(&format!("`{f}`")) || GUIDE.contains(&format!("\"{f}\"")),
                "la referencia no nombra «{f}»"
            );
        }
    }
    for kind in ["switch", "choice", "text", "file", "folder", "secret", "run", "serve", "copy", "open"] {
        assert!(SCHEMA.contains(&format!("\"{kind}\"")) && GUIDE.contains(&format!("`{kind}`")), "falta «{kind}»");
    }
    for name in BUILT_IN {
        assert!(SCHEMA.contains(&format!("\"{name}\"")) && GUIDE.contains(&format!("`{{{name}}}`")), "falta «{name}»");
    }
    for (_, word) in Gap::ALL {
        assert!(GUIDE.contains(&format!("`{{falta:{word}:")), "falta el hueco «{word}»");
    }
    // Cada rutina entera de la referencia se puede importar tal cual.
    let whole = |b: &&str| b.contains("\"steps\"");
    let blocks: Vec<&str> =
        GUIDE.split("```json").skip(1).filter_map(|b| b.split("```").next()).filter(whole).collect();
    assert_eq!(blocks.len(), 4);
    for b in blocks.into_iter().chain([EXAMPLE]) {
        let a = arrive(b).unwrap();
        assert_eq!(a.problem, None, "{b}");
    }
    assert!(for_ai().contains("## Pasos") && !for_ai().contains("[["));
}

#[test]
fn lo_que_se_llama_como_una_contrasena_sale_sea_como_sea() {
    let r = parse(
        r#"{"name":"Datos inventados","controls":[
            {"id":"usuario","label":"Usuario","kind":"text","default":"ana"},
            {"id":"c1","label":"Contraseña vieja","kind":"text","default":"7741"},
            {"id":"antes","label":"Antes era un texto","default":"resto-7743"},
            {"id":"usar_token","label":"Usar token","kind":"switch","default":"true"},
            {"id":"clave","label":"Clave","kind":"secret"}],
        "steps":[{"label":"Prueba","cmd":["programa","--password","9x","--token=a/b c$d","-e","DB_PASS=q w","--pin=0000",
            "login --clave='u v' --secret=\"$OTRA\" --api-key=zz",
            "https://ana:demo@example.com/?api_key=r","Authorization: Basic YTpi","{clave}"],
        "env":{"DB_PASSWORD":"8153","API_TOKEN":"a/bC17q","PGPASSWORD":"test","JWT":"C:\\x\\y","MIXTA_CLAVE":"{usuario}-m3",
            "AUTH_TOKEN":"Bearer {clave}","SOLA_CLAVE":"{clave}","TOKEN_FILE":"/run/token","CON_LLAVES_CLAVE":"h{{i"}}]}"#,
    )
    .unwrap();
    let mut m = Memory::default();
    m.last.values = BTreeMap::from([
        ("c1".into(), "7742".into()),
        ("usuario".into(), "ana".into()),
        ("quitada".into(), "7744".into()),
    ]);
    for memory in [None, Some(m)] {
        let backup = memory.is_some();
        let e = pack(r.clone(), memory, &[]).unwrap();
        for gone in [
            "8153",
            "a/bC17q",
            "\"test\"",
            "x\\\\y",
            "-m3",
            "h{{i",
            "\"9x\"",
            "a/b",
            "c$d",
            "q w",
            "0000",
            "u v",
            "=zz",
            ":demo@",
            "api_key=r",
            "YTpi",
            "7741",
            "7742",
            "7743",
            "7744",
        ] {
            assert!(!e.text.contains(gone), "respaldo {backup}: se escapa «{gone}»:\n{}", e.text);
            assert!(!e.taken.iter().any(|t| t.was.contains(gone)), "{:#?}", e.taken);
        }
        for stays in [
            r#""AUTH_TOKEN": "Bearer {clave}""#,
            r#""SOLA_CLAVE": "{clave}""#,
            r#""MIXTA_CLAVE": "{usuario}{"#,
            "$OTRA",
            "/run/token",
            r#""default": "true""#,
            "\"ana\"",
        ] {
            assert!(e.text.contains(stays), "respaldo {backup}: falta «{stays}»:\n{}", e.text);
        }
        // Al volver, cada una se pide como contraseña y no queda ningún hueco que obligue a escribirla en el archivo.
        let a = arrive(&e.text).unwrap();
        assert!(a.problem.is_none() && gap(&a.routine).is_none(), "{:?}", a.problem);
        let secret = |id: &str| a.routine.controls.iter().any(|c| c.id == id && c.kind == ControlKind::Secret);
        assert!(secret("db_password") && secret("api_token") && secret("c1"), "{:#?}", a.routine.controls);
        assert_eq!(a.routine.steps[0].env["DB_PASSWORD"], "{db_password}");
    }
}

#[test]
fn en_un_script_tampoco_vale_que_sea_corta_o_de_ejemplo() {
    let script = "clave = '81'\ntoken = \"una frase larga\"\nexport DB_PASSWORD=demo\nexport API_TOKEN=$OTRO\npedir(\"https://example.com/?key=k4&sig=s5&page=p6\")\nMI_TOKEN: \"${OTRO:-}\"\nB_TOKEN: \"${OTRO:-zeta}\"\n\
                  conectar({'password': 'x9'})\nsecret = None\ntoken = leer()\nprint('clave:', 'hola')\n";
    let step = json!({"label": "a", "cmd": ["python"], "script": script});
    let r = parse(&json!({"name": "x", "steps": [step]}).to_string()).unwrap();
    let e = pack(r, None, &[]).unwrap();
    assert!(e.taken.iter().all(|t| t.by_hand), "{:#?}", e.taken);
    for gone in ["'81'", "una frase", "=demo", "x9", "zeta", "k4", "s5"] {
        assert!(!e.text.contains(gone), "se escapa «{gone}»:\n{}", e.text);
    }
    for stays in ["page=p6\\\")", "API_TOKEN=$OTRO", "${OTRO:-}", "secret = None", "token = leer()"] {
        assert!(e.text.contains(stays), "falta «{stays}»:\n{}", e.text);
    }
}

#[test]
fn lo_personal_se_vuelve_a_pedir_en_una_plantilla() {
    let r = parse(
        r#"{"name":"Personal","controls":[
            {"id":"cliente","label":"Cliente","kind":"text","default":"UsuarioInventado42","personal":true},
            {"id":"archivo","label":"Archivo","kind":"file","default":"mios/x.db","personal":true},
            {"id":"modo","label":"Modo","kind":"text","default":"rápido"}],
        "steps":[{"label":"Paso","cmd":["programa","{cliente}"]}]}"#,
    )
    .unwrap();
    let e = pack(r.clone(), None, &[]).unwrap();
    assert!(!e.text.contains("UsuarioInventado42") && !e.text.contains("mios/x.db"), "{}", e.text);
    assert!(e.text.contains("rápido") && e.taken.len() == 2 && e.notes.is_empty(), "{e:#?}");
    let a = arrive(&e.text).unwrap();
    let n = a.needs.iter().find(|n| n.key == "@cliente").expect("se pide al importar");
    assert_eq!((n.kind, n.required), (Gap::Text, false));
    let (back, _) = settle(a.routine, None, &BTreeMap::from([("@cliente".into(), "Otra".into())])).unwrap();
    assert_eq!(back.controls[0].default, "Otra");

    // Dejarlo se puede, pero avisando. Y si se repite en otro sitio, también se dice.
    let e = pack(r.clone(), None, &[0]).unwrap();
    assert!(e.text.contains("UsuarioInventado42") && e.notes.iter().any(|n| n.contains("Cliente")), "{e:#?}");
    let twice = Routine { about: "Para UsuarioInventado42".into(), ..r.clone() };
    let e = pack(twice, None, &[]).unwrap();
    assert!(e.notes.iter().any(|n| n.contains("sigue escrito") && n.contains("La descripción")), "{:?}", e.notes);
    // Un respaldo es para uno mismo.
    let e = pack(r, Some(Memory::default()), &[]).unwrap();
    assert!(e.text.contains("UsuarioInventado42") && e.taken.is_empty(), "{e:#?}");
}
