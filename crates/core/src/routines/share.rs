//! Una rutina que sale de este equipo o que llega de otro.
//!
//! Lo que solo vale aquí se cambia por un hueco, como `{falta:carpeta:mi-web}`, y quien la recibe lo rellena.
//! Las contraseñas no salen nunca: donde se puede, pasan a ser una opción secreta que cada persona escribe en su equipo.
//! Recibir solo lee: no ejecuta nada, no pregunta a otros equipos y no trae permisos.

use super::{
    BUILT_IN, ControlKind, Memory, REMEMBERING, Routine, active, all, file, get, get_file, give_secrets, history,
    memory, memory_file, parse, run, save, slug, steps, take_secrets, text,
};
use crate::{plain, store};
use regex::Regex;
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    ops::Range,
    path::Path,
    sync::{LazyLock, PoisonError},
};

/// Se sube solo si una rutina de hoy dejara de entenderse. Un campo nuevo no lo necesita.
const FORMAT: u64 = 1;
const SCHEMA_URL: &str =
    "https://raw.githubusercontent.com/ErvingMiranda/Maestro-Toolbox/main/docs/esquemas/rutina-1.json";
/// La referencia del formato. Va dentro del programa para que siempre hable de la versión que tienes.
const GUIDE: &str = include_str!("../../../../wiki/Formato-de-rutinas.md");
pub const EXAMPLE: &str = include_str!("../../../../docs/ejemplos/copia-de-seguridad.maestro.json");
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
    Script(Lang),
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

/// Quién lee un script: cambia lo que es un texto y lo que es una variable.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Lang {
    /// Una consola: `clave=demo` es un texto y `$CLAVE`, una variable.
    Shell,
    /// Un lenguaje donde `$x` no es nada especial y `clave = otra` nombra otra variable.
    Code,
    Other,
}

fn lang(step: &Value) -> Lang {
    let words = step["cmd"].as_array().into_iter().flatten().filter_map(Value::as_str);
    let program = |w: &str| {
        let name = last(w).to_lowercase();
        let name = name.trim_end_matches(".exe").trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
        match name {
            "sh" | "bash" | "zsh" | "dash" | "ksh" | "fish" | "cmd" => Some(Lang::Shell),
            "python" | "pythonw" | "py" | "node" | "deno" | "bun" | "ruby" | "tsx" => Some(Lang::Code),
            _ => None,
        }
    };
    words.filter_map(program).next().unwrap_or(Lang::Other)
}

/// `-u` de `curl`, sola o detrás de otras que no llevan nada: `-sSu`.
const CURL_SHORT: &str = "-[aBfgGiIjJklLMnNOpqRsSvZ0-46#]*[uU]";
const SECRET_WORDS: &str = r"password|passwd|passphrase|contrase(?:ñ|n)a|clave|secret|token|api[_-]?key|access[_-]?key|private[_-]?key|auth[_-]?key|credential|credencial";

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
    IN_URL = r#"://(?:\{[^{}]*\}|[^/\s:@'"{}])*:((?:\{[^{}]*\}|[^/\s@'"])+)@"#;
    IN_QUERY = r#"(?i)[?&]((?:[\w-]*(?:token|api[_-]?key|access[_-]?key|signature|password|secret|clave))|key|sig|auth|pass|pwd)=([^&\s"'`#]+)"#;
    // `$(echo -n "ana:clave" | base64)`, `btoa("ana:clave")`.
    IN_BASIC = concat!(
        r#"(?i)\b(?:echo|printf)\b[^\n|;&]*?[\s"'][\w.@+-]+:([^\s"'|$`/\\][^\s"'|$`]*)["']?\s*\|\s*(?:openssl\s+(?:enc\s+)?-?)?base64"#,
        r#"|\bprintf\s+["']%s:%s(?:\\n)?["']\s+\S+\s+["']?([^\s"'|$`]+)["']?\s*\|"#,
        r#"|\b(?:btoa|b64encode|Buffer\.from|GetBytes)\(\s*[bf]?["'`][\w.@+-]+:([^\s"'`/\\][^\s"'`]*)"#
    );
    BYTES = r"(?i)^Buffer\.from\(";
    BEARER = r"(?i)\b(Bearer|Basic)\s+([A-Za-z0-9._~+/-]{12,}=*)";
    // `"Bearer abc"`, el texto entero: aunque sea corta no es una frase.
    ONLY_BEARER = r#"(?i)["'`]Bearer\s+([^"'`]+)["'`]"#;
    CURL = format!(r#"\b(?i:curl)\b(?:[\\`]\r?\n|[^\n])*?\s(?:{CURL_SHORT}\s*|--(?:proxy-)?user[\s=]+)(?:"[^\s:"/]+:([^"\n]+)|'[^\s:'/]+:([^'\n]+)|[^\s:"'/]+:([^\s"']+))"#);
    CURL_USES = format!("^(?:{CURL_SHORT}|--(?:proxy-)?user(?:=|$))");
    // `mysql -pclave` la lleva pegada; `sshpass -p clave`, no hace falta.
    SHORT = r#"(?:\b(?i:mysql|mariadb|7z)[\w-]*\b(?:[\\`]\r?\n|[^\n;|&])*?\s-p|\b(?i:sshpass(?:\.exe)?)["')]*(?:\s+-v|\s+-P\s*(?:"[^"\n]*"|'[^'\n]*'|\S+)|\s*[\\`]\r?\n)*\s+-p\s*|\b(?i:docker|podman)\s+login\b(?:[\\`]\r?\n|[^\n;|&])*?\s-p\s*)(?:\\"([^"\n]+)\\"|"([^"\n]+)"|'([^'\n]+)'|([^\s"']+))"#;
    // Lo mismo en una lista: `['mysql', '-pclave']`, `['curl', '-u', 'ana:clave']`.
    // Puede seguir en lo que se le suma (`cmd += ['-pclave']`) o en una lista de opciones (`x = ['-pclave']`), no en la lista de otro programa.
    LISTED = concat!(
        r#"\b(?i:mysql|mariadb|7z)[\w-]*(?:\.exe)?["'](?:\s*,\s*\[)?(?:[^;|&\[]|[a-zA-Z0-9_)](?:\[[^\[\]]*\])+|:\s*\[[^\[\]]*\]|(?:\+=?|\*|\.\.\.|(?:extend|concat)\()\s*\[|=\s*\[\s*["']-){0,300}?(?:=\s*\[\s*)?["']-p([^\s"',]+)["']"#,
        // Aquí `-p` va antes del programa que lanza: el de `ssh` es el puerto.
        r#"|\bsshpass(?:\.exe)?["'](?:\s*,\s*\[?\s*["'](?:-v|-P["']\s*,\s*["'][^"'\n]*)["'])*\s*,\s*\[?\s*["']-p(?:["']\s*,\s*["'])?([^"'\n]+)["']"#
    );
    LISTED_LOGIN = r#"\b(?i:docker|podman)["']\s*,\s*\[?\s*["']login["'](?:\s*,\s*\[)?(?:[^;|&\[]|[a-zA-Z0-9_)](?:\[[^\[\]]*\])+|:\s*\[[^\[\]]*\]|(?:\+=?|\*|\.\.\.|(?:extend|concat)\()\s*\[|=\s*\[\s*["']-){0,300}?(?:=\s*\[\s*)?["']-p["']\s*,\s*["']([^"'\n]+)["']"#;
    LISTED_CURL = r#"\bcurl(?:\.exe)?["'](?:\s*,\s*\[)?(?:[^;|&\[]|[a-zA-Z0-9_)](?:\[[^\[\]]*\])+|:\s*\[[^\[\]]*\]|(?:\+=?|\*|\.\.\.|(?:extend|concat)\()\s*\[|=\s*\[\s*["']-){0,300}?(?:=\s*\[\s*)?["'](?:-[A-Za-z]*u|--(?:proxy-)?user=|(?:-[A-Za-z]*u|--(?:proxy-)?user)["']\s*,\s*["'])[^\s:"']+:([^"'\n]+)["']"#;
    // `sqlcmd -P clave`, `redis-cli -a clave` y `plink -pw clave`.
    OTHERS = r#"\b(?:(?i:sqlcmd|bcp|unzip)\b[^\n;|&]*?\s-P\s*|(?i:redis-cli)\b[^\n;|&]*?\s-a\s+|(?i:plink|pscp|psftp)\b[^\n;|&]*?\s-pw\s+)(?:"([^"\n]+)"|'([^'\n]+)'|([^\s"']+))"#;
    SECURE = r#"(?i)\bConvertTo-SecureString\s+(?:-String\s+)?(?:"([^"\n]+)"|'([^'\n]+)'|([^\s"'$(-][^\s"')]*))"#;
    AUTH_PAIR = r#"(?i)\bauth\s*=\s*\(\s*[^,()]+,\s*["']([^"'\n]+)["']"#;
    // Un argumento entero: `--clave=valor` o `CLAVE=valor`.
    EACH = r"(?s)^-{0,2}([\w.-]+)=(.+)$";
    // Tras un valor que es entero de otro sitio, donde empieza otra cosa.
    AFTER = r#"^["']?(?:\{[a-z][a-z0-9_.]*\}|%\w+%|\$\w+)["']?([\s;,&]+[\w. -]{1,40}=)"#;
    SECRET_NAME = format!(r"(?i){SECRET_WORDS}|(?:^|[_.-])(?:pass|pwd?|pat|pin|jwt|psk|auth|creds?)(?:$|[_.-])|authorization|pass$|^(?:pg|db|mysql|redis)pwd$|[_-]key$");
    NAMES = r"[^\W\d][\w-]*";
    // Programas a los que se les suele dar la contraseña en una opción corta, y esa opción, en cualquier orden: a veces
    // las opciones se guardan antes de nombrar el programa. Amplio a propósito: solo avisa.
    KEYED = r"(?i)\b(?:(?:mysql|mariadb|mongo)\w*|7z\w?|rar|zip|unzip|sshpass|sqlcmd|bcp|redis-cli|plink|pscp|psftp|smbclient|ldapsearch|login)\b";
    KEYED_BY = r#"(?i)["'`\s]-(?:hp|[pawu])"#;
    // Lo mismo, pegada en un argumento suelto: `rar a -hpclave`.
    HINTED = r"^-(?:hp|[pP])(.+)$";
    FETCH = r"(?i)\b(?:curl|wget)\b";
    FETCH_BY = format!(r#"["'`\s](?:{CURL_SHORT}|--(?:proxy-)?user)"#);
    // Tras `-p` pegado, un puerto (`docker run --name mysql -p3306:3306`); y delante, un programa donde `-p` es otra cosa.
    PORT = r"^(?:[\d.:-]|\$\w+|\$?\{[^{}]*\}|\[[\da-fA-F:]*\])*:\d[\d-]*(?:/(?:tcp|udp))?$";
    PARENTS = r#"\b(?:mkdir|cp)\b[^;|&]*\s["']?-p$"#;
    // Lo que ahí va pegado son otras opciones, como en `-pv` y `-pm755`.
    TOGETHER = r"^(?:[a-zA-Z]{1,3}|[rRvufa]{4,6}|v?m[0-7]{3,4})$";
    // Opciones que hablan de una contraseña y no la llevan detrás: `--no-password`, `--ask-become-pass`.
    ASKS = r"(?i)^(?:(?:no|ask|skip|prompt|show)[_-]|with-token$)";
    // `docker build --secret id=npm,src=.npmrc` dice dónde está.
    MOUNTED = r"^(?:type|id|src|source)=";
    // `smtp.login("ana", "clave")`, `connect("host", "ana", "clave")` y `echo clave | sudo -S`.
    GIVEN = r#"\.login\(\s*[^)\s]|\.connect\(\s*["'][^"'\n]*["']\s*,\s*["']|\bsudo\s+-S\b|(?i:\bnet(?:\.exe)?\s+use\b[^\n]*/user:)"#;
    // Un argumento con espacios que no es una cabecera, como en `ssh equipo "orden"`.
    ORDER = r"^(?:[^\s:]+|[^\s:]*:\S+)\s";
    BORROWED = r"^\\?\$\w+$";
    // Una orden que la recibe por la entrada: `echo "$X" | docker login --password-stdin`.
    PIPED = r#"(?i)(?:\b(?:echo|printf|write-output)\s+(?:-\w+\s+|["']?%s(?:\\n)?["']?\s+)*(?:"([^"\n]+)"|'([^'\n]+)'|([^\s"'|]+))|(?m:^)\s*(?:"([^"\n]+)"|'([^'\n]+)'|(\$env:\w+)))\s*\|[^\n|]*?\s--(?:password-stdin|with-token|passphrase-fd[ =]0)"#;
    // `aws configure set aws_secret_access_key X`, `npm config set //registro/:_authToken X`, `gh secret set N --body X`.
    STORED = r#"(?i)\b(?:aws\s+configure\s+set\s+(?:--[\w-]+\s+\S+\s+)*(?:[\w.-]+\.)?aws_(?:secret_access_key|session_token)\s+|(?:npm|pnpm|yarn)\s+(?:config\s+)?set\s+["']?[^\s"'=]*(?:_authToken|_password|_auth)["']?[ =]|gh\s+secret\s+set\s(?:[^\n;|&]*?\s)?(?:--body[ =]|-b[ =]?))\s*(?:"([^"\n]+)"|'([^'\n]+)'|([^\s"']+))"#;
    // Se parecen, pero no lo son.
    NOT_SECRET = r"(?i)(?:bypass|compass|(?:primary|foreign|public|sort|partition|cache|unique)[_-]key)$|max[_-]?tokens|tokeni[sz]";
    DRIVE = r"(?:^|[^A-Za-z0-9])([A-Za-z]:(?:\\+|/))";
    NETWORK = r#"(?:^|[\s"'`=(,;])(\\{2,4}[\w.$-]{3,}\\{1,2}[\w$.-]{2,})"#;
    UNIX = r#"(?:^|[\s"'`=:;,(\[]|file://)(/(?:home|Users|root|mnt|media|Volumes|[a-zA-Z]/Users)/)"#;
    MAIL = r"[\w.+-]+@(?:[\w-]+(?:\.[\w-]+)*\.\p{L}[\w-]+|(?:\d{1,3}\.){3}\d{1,3})";
    // `prettier@3.6.2`, `next@15.0.0-canary.uno`: un paquete y su versión.
    VERSION = r"@v?\d+\.\d+(?:\.\d+)?(?:$|[^\d.])";
    LOCAL_NET = r"\b(?:192\.168|10\.\d{1,3}|172\.(?:1[6-9]|2\d|3[01]))\.\d{1,3}\.\d{1,3}\b";
}

/// Lo que en un programa no es ningún valor.
fn nothing(v: &str) -> bool {
    ["true", "false", "null", "none", "undefined", "nil"].contains(&&*v.trim().to_lowercase())
}

/// ¿Ese nombre es el de una contraseña? `TOKEN_FILE=/run/token` dice dónde está, no cuál es.
fn sensitive(name: &str, value: &str) -> bool {
    static WHERE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)[_-](?:file|path|dir|url|uri)$").expect("regex fija"));
    SECRET_NAME.is_match(name)
        && !NOT_SECRET.is_match(name)
        && !name.to_lowercase().ends_with("stdin")
        && !(WHERE.is_match(name) && value.contains(['/', '\\']))
}

/// `--ask-pass sitio.yml`: lo que sigue a esa opción no es ninguna contraseña.
fn bare_flag(name: &str, next: &str) -> bool {
    ASKS.is_match(name) || name == "secret" && MOUNTED.is_match(next)
}

/// Qué parte de un valor viene de otro sitio.
#[derive(Clone, Copy, PartialEq)]
enum From {
    /// Los marcadores de Maestro.
    Marks,
    /// Los marcadores y, después, lo que entienda una consola.
    Both,
    /// Nada: todo está escrito ahí.
    Nowhere,
    /// `$X`, `%X%`, `${X}` y `$(orden)`.
    Shell,
    /// Lo mismo en PowerShell, donde `$datos.clave` es todo una referencia.
    Power,
    /// `${expresión}`, o `{expresión}` en un texto con formato.
    Code,
}

/// Lo escrito a mano en el valor de una contraseña. Lo que viene de otro sitio se queda: `Bearer {clave}` no dice nada.
/// Aquí no se mira cómo es el valor: corto, con barras o de ejemplo, quien le puso ese nombre dijo que era secreto.
fn typed(value: &str, from: From) -> Vec<Range<usize>> {
    const HOLE: &str = r"\{falta:[a-z]+:[^{}\n]{1,80}\}";
    static KINDS: LazyLock<[Regex; 6]> = LazyLock::new(|| {
        let shell = r"\\?\$\{\{?(?:[^{}]|\$\{[^{}]*\})*\}?\}|\$\((?:[^()]|\((?:[^()]|\([^()]*\))*\))*\)|\$[({]|\$(?:env:)?\w+|%\w+%";
        // `${NPM_TOKEN}` no lo cambia Maestro, pero sí `npm`: tampoco dice cuál es.
        let marks = r"\{\{|\}\}|\{[0-9_]*[a-z][a-z0-9_.]*\}|\$\{[A-Z_][A-Z0-9_]*\}";
        [
            format!("{HOLE}|{marks}"),
            format!("{HOLE}|{marks}|{shell}"),
            HOLE.to_string(),
            format!("{HOLE}|{shell}"),
            format!(r"{HOLE}|\$(?:\w+:)?\w+(?:\.\w+|\[[^\]\s]*\])+|{shell}"),
            format!(r"{HOLE}|\\?\$?\{{+[^{{}}]*\}}+|\$?\{{"),
        ]
        .map(|re| Regex::new(&re).expect("regex fija"))
    });
    static SCHEME: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^\s*(?:bearer|basic|token|api-?key|bot|digest)\s+").expect("regex fija"));
    // `${X:-demo}`: si falta la variable vale `demo`, que está escrito ahí.
    static OR_ELSE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\\?\$\{\w+(?::[-=]|-)((?:[^{}]|\{[^{}]*\})+)\}$").expect("regex fija"));
    // Lo mismo en un programa o una orden: `${env.X || "demo"}`, `{getenv("X", "demo")}`, `$(cat x || echo "demo")`.
    static SPARE: LazyLock<Regex> = LazyLock::new(|| {
        let when =
            r#"\|\||\?\??|\?[^?:\n]*:|\bor\b|\belse\b|\bif\b[^{\n]*\{|\bget(?:env)?\(\s*(?:"[^"\n]*"|'[^'\n]*')\s*,"#;
        let text = r#"(?:"([^"\n]+)"|'([^'\n]+)'|`([^`\n]+)`)"#;
        let echo = r#"(?:echo|printf|write-output)\s+(?:-\w+\s+|["']?%s["']?\s+)*"#;
        // `$(echo "demo" | tr -d x | base64)` la escribe de otra forma. `$(echo "ana" | tr -d x | pedir)`, no.
        let same = COMMANDS.join("|");
        Regex::new(&format!(
            r#"(?i)(?:{when})\s*\{{?\s*(?:{echo})?[bru]?{text}|^\$\(\s*{echo}(?:{text}|([^\s"'`$|)]+))\s*(?:\|\s*(?:(?:{same})\b(?:"[^"]*"|'[^']*'|[^|"'])*(?:\|\s*wc\b[^|"']*)?|xargs\s*))*(?:(?:\|\||&&)[^|]*)?\)$"#
        ))
        .expect("regex fija")
    });
    static TO_ERRORS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"^["'`]\s*1?>\s*(?:&2|/dev/stderr)"#).expect("regex fija"));
    // `%1` en un `.bat` y `%s` en Python: el valor entero llega después.
    static LATER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^%(?:~?[a-z]{0,4}\d|s|\(\w+\)s)$").expect("regex fija"));
    let mut parts: Vec<Range<usize>> = Vec::new();
    let mut start = SCHEME.find(value).map_or(0, |m| m.end());
    let mut linked = false;
    for m in KINDS[from as usize].find_iter(value).filter(|m| !["{{", "}}"].contains(&m.as_str())) {
        if m.start() < start {
            continue;
        }
        // Hasta donde se cierra de verdad: `$(cat "a)b")`.
        let end = inset(&value[m.start()..], from == From::Code).map_or(m.end(), |n| m.end().max(m.start() + n));
        if ["$(", "${", "{"].contains(&&value[m.start()..end]) {
            continue;
        }
        parts.push(start..m.start());
        let all = &value[m.start()..end];
        if let Some(c) = OR_ELSE.captures(all) {
            // Y si falta puede valer otra variable.
            let c = c.get(1).unwrap();
            let at = m.start() + c.start();
            parts.extend(typed(c.as_str(), from).into_iter().map(|r| at + r.start..at + r.end));
        } else if from != From::Marks {
            for c in SPARE.captures_iter(all) {
                let v = (1..c.len()).rev().find_map(|i| c.get(i)).unwrap();
                // Un mensaje de error no llega a la variable.
                if TO_ERRORS.is_match(&all[v.end()..]) {
                    continue;
                }
                let filled = v.as_str().contains('$') && (from != From::Code || all[..v.start()].ends_with('`'));
                if !filled && !v.as_str().contains("%s") && !nothing(v.as_str()) {
                    parts.push(m.start() + v.start()..m.start() + v.end());
                }
            }
        }
        (start, linked) = (end, true);
    }
    parts.push(start..value.len());
    parts
        .into_iter()
        .filter_map(|r| {
            let part = value[r.clone()].trim();
            let word = part.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
            let link = linked && ["", "bearer", "basic", "token"].contains(&&*word);
            let at = r.start + value[r].find(part)?;
            (!part.is_empty() && !link && !LATER.is_match(part)).then(|| at..at + part.len())
        })
        .collect()
}

/// El nombre de una contraseña y dónde está su valor.
type Named = (String, Range<usize>);

/// Cada `nombre = valor` escrito en un texto cuyo nombre es el de una contraseña: como opción de un programa, variable,
/// clave de un objeto o cabecera. Da dónde está lo escrito a mano.
fn pairs(text: &str, spot: Spot) -> Vec<Named> {
    static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^\W\d][\w.-]*").expect("regex fija"));
    static SIGN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"^(\\?["'`]?[\])]*)([ \t]*)(={1,3}>?|!==?|:=|:|,|\|\||\?\?|or\b)([ \t]*(?:\r?\n[ \t]*)?)"#)
            .expect("regex fija")
    });
    static TYPED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"^()([ \t]*)\??:[ \t]*[A-Za-z][\w.\[\]| ]*?([ \t]*=)([ \t]*)[bBrRfFuU]{0,2}["'`]"#)
            .expect("regex fija")
    });
    static OPEN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"^([bBrRfFuU]{1,2}|\$)?(\\?(?:"""|'''|["'`]))"#).expect("regex fija"));
    // Donde empieza una línea de asignación, también en un `.env`, un YAML o un Dockerfile.
    static FIRST: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^\s*(?:@|-\s+|(?:export|set|env|arg|local|readonly|declare)\s+)*$").expect("regex fija")
    });
    // `Server=x;User=y;` y detrás la contraseña.
    static CHAIN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"(?:^|["'=;\s])(?:[A-Za-z][\w ]*=[^;"'\n]*;\s*)+$"#).expect("regex fija"));
    static CMD_SET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^\s*@?set\s+$").expect("regex fija"));
    static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d[\d_]*\b").expect("regex fija"));
    static ENDS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(&format!(r"(?i)(?:{SECRET_WORDS}|[_.-](?:pass|pwd|pin))$")).expect("regex fija"));

    // `add_argument("--clave", default="demo")`.
    static DEFAULT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"^["'`]\s*,[^()]{0,300}?\bdefault\s*[=:]\s*[bBrRuU]{0,2}(?:"([^"\n]*)"|'([^'\n]*)')"#)
            .expect("regex fija")
    });
    static SETX: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\bsetx(?:\.exe)?\s+(?:/m\s+)?$").expect("regex fija"));

    let whole = match spot {
        Spot::Script(l) => l,
        _ => Lang::Shell,
    };
    let script = matches!(spot, Spot::Script(_));
    // Un argumento suelto no pasa por ninguna consola: ahí `$x` es un texto.
    let console = script || text.contains([' ', '"', '\'']);
    const BLOCKS: [&str; 3] = ["\"\"\"", "'''", "`"];
    let (mut starts, mut seen, mut outer, mut blocks, mut here) = (0, 0, Vec::new(), [0; 3], false);
    // Lo que se escribe dentro de un archivo: `cat > .env <<EOF`.
    let written = if whole == Lang::Shell && script { heredocs(text) } else { Vec::new() };
    let (mut out, together) = if whole == Lang::Code { unpacked(text) } else { Default::default() };
    // Lo que ya es el valor de una contraseña no se vuelve a mirar por dentro.
    // Lo que hay en `$(…)` sí: `TOKEN=$(entrar --password demo)`.
    let mut covered: Vec<Range<usize>> = Vec::new();
    for m in WORD.find_iter(text) {
        if covered.iter().rev().take(9).any(|r| r.contains(&m.start()))
            || together.iter().any(|r| r.contains(&m.start()))
        {
            continue;
        }
        let name = m.as_str().trim_end_matches(['.', '-']);
        // De `datos.clave` cuenta `clave`; de `token.json`, nada.
        let name = name.rsplit('.').next().unwrap_or(name);
        let (end, before) = (m.start() + m.as_str().trim_end_matches(['.', '-']).len(), &text[..m.start()]);
        let rest = &text[end..];
        if !sensitive(name, "") && !(sensitive(name, rest.lines().next().unwrap_or_default())) {
            continue;
        }
        // En `http://token:80` eso es un equipo y su puerto.
        if before.ends_with("//") || before.ends_with('@') {
            continue;
        }
        let mut found = |at: usize, value: &str, from: From| {
            if sensitive(name, value) {
                let from = match from {
                    From::Nowhere if spot == Spot::Marks => From::Marks,
                    From::Shell if spot == Spot::Marks => From::Both,
                    From::Shell if whole == Lang::Other => From::Power,
                    from => from,
                };
                // En `f('ana', 'MiClave', 'bd')` y en `-hpMiClave x` lo que parece el nombre puede ser la contraseña misma.
                let next = rest.trim_start_matches(['"', '\'', '`', ' ', '\t']);
                let named = next.starts_with([':', '=', '!', '|', '?', '-', ']']) && !before.ends_with(':')
                    || before.ends_with("--")
                    || (before.ends_with('-') || SETX.is_match(before)) && EXACT.is_match(name);
                let shown = if named { name } else { "contraseña" };
                let part = |r: Range<usize>| (shown.to_string(), end + at + r.start..end + at + r.end);
                let parts: Vec<_> = typed(value, from).into_iter().map(part).collect();
                covered.extend(parts.iter().map(|p| p.1.clone()));
                out.extend(parts);
            }
        };
        if before.ends_with("${") {
            // `${CLAVE:-demo}`.
            if let Some(n) = [":-", ":=", "-"].iter().find(|s| rest.starts_with(**s)) {
                let mut deep = 0;
                let ends = |c: char| {
                    deep += i32::from(c == '{') - i32::from(c == '}');
                    deep < 0 || c == '\n'
                };
                let len = rest[n.len()..].find(ends).unwrap_or(rest.len() - n.len());
                found(n.len(), &rest[n.len()..n.len() + len], From::Shell);
            }
            continue;
        }
        // Se sigue donde se quedó: en una línea larguísima, empezar cada vez no acabaría nunca.
        let begins = text[seen..m.start()].rfind('\n').map_or(starts, |i| seen + i + 1);
        if begins > starts {
            let passed = &text[starts..begins];
            for (n, q) in blocks.iter_mut().zip(BLOCKS) {
                *n += passed.matches(q).count();
            }
            // El texto de varias líneas de PowerShell: `@"` al final de una y `"@` al principio de otra.
            for l in passed.lines().filter(|_| whole == Lang::Other) {
                here = l.trim_end().ends_with("@\"") || l.trim_end().ends_with("@'") || here;
                here &= !(l.starts_with("\"@") || l.starts_with("'@"));
            }
            (starts, seen) = (begins, begins);
            outer.clear();
        }
        open_quote(&text[seen..m.start()], whole != Lang::Code, &mut outer);
        seen = m.start();
        let line = &text[starts..m.start()];
        // El texto termina con el nombre: `'clave'`.
        let quote = outer.last().copied().filter(|q| *q != ')');
        let closed = quote.is_some_and(|q| rest.starts_with(q));
        let within = quote.filter(|_| !closed);
        let flag = before.ends_with('-')
            && !(before[..before.len() - 1].ends_with(|c: char| c.is_whitespace() || "'\"`".contains(c))
                && stuck(&format!("-{name}")));
        // Un `.env` o un YAML dentro de un script, en un texto que empezó en otra línea.
        let inside = here
            || written.iter().any(|r| r.contains(&m.start()))
            || whole != Lang::Shell && blocks.iter().zip(BLOCKS).any(|(n, q)| n % 2 == 1 && !line.contains(q));
        let lang = if inside { Lang::Shell } else { whole };
        let braces = lang == Lang::Code && template(before);
        let caps = !name.contains(|c: char| c.is_lowercase());
        let header = name.contains('-') && !flag || name.eq_ignore_ascii_case("authorization");

        if closed
            && lang != Lang::Shell
            && let Some(v) = DEFAULT.captures(rest).and_then(|c| c.get(1).or(c.get(2)))
        {
            found(v.start(), v.as_str(), From::Nowhere);
        }
        // `--clave demo` y `setx CLAVE demo`.
        let flag = flag || (rest.starts_with([' ', '\t']) && SETX.is_match(line));
        if flag && rest.starts_with([' ', '\t']) && (lang == Lang::Shell || within.is_some() || lang == Lang::Other) {
            let from = rest.len() - rest.trim_start_matches([' ', '\t']).len();
            let value = &rest[from..];
            if !bare_flag(name, value) && !value.starts_with(['-', '<', '[', '|', '>', '&', ';', '\n', '\r', '=']) {
                let (at, len) = OPEN.captures(value).filter(|c| within.is_none_or(|q| !c[2].ends_with(q))).map_or_else(
                    || (0, bare(value, within, braces)),
                    |c| {
                        let fills = (&c[2] != "'" || within.is_some()).then_some(braces);
                        (c[0].len(), quoted(&value[c[0].len()..], &c[2], within, true, fills))
                    },
                );
                let literal = at > 0 && value.starts_with('\'') || !console;
                found(from + at, &value[at..at + len], if literal { From::Nowhere } else { From::Shell });
            }
            continue;
        }
        let Some(c) = TYPED.captures(rest).filter(|_| lang != Lang::Shell).or_else(|| SIGN.captures(rest)) else {
            continue;
        };
        let sign = c[3].trim();
        let from = c.get(4).unwrap().end();
        let value = &rest[from..];
        // Está vacía: lo de la línea siguiente cierra el texto.
        let shut = ["\"\"\"", "'''", "`", "\"@", "'@"];
        if inside && c[4].contains('\n') && shut.iter().any(|q| value.starts_with(q)) {
            continue;
        }
        // Unas comillas escapadas, como en `"{\"clave\": \"demo\"}"`, abren otro texto dentro del suyo.
        let opens = |o: &regex::Captures| within.is_none_or(|q| !o[2].ends_with(q) || o[2].starts_with('\\'));
        if let Some(o) = OPEN.captures(value).filter(opens) {
            let (at, mark) = (o[0].len(), &o[2]);
            let prefix = o.get(1).map_or("", |m| m.as_str()).to_lowercase();
            let fills = match lang {
                _ if prefix.contains('f') => Some(true),
                Lang::Code if mark.ends_with('`') => Some(false),
                Lang::Code => within.map(|_| braces),
                _ if mark == "'" && !inside && within.is_none() => None,
                _ => Some(false),
            };
            let body = &value[at..at + quoted(&value[at..], mark, within, lang == Lang::Shell, fills)];
            let after = &value[at + body.len()..];
            // `pedir("token", "Escribe el tuyo")` es una frase. `leer("CLAVE", "mi valor")`, casi seguro que no.
            // Y en `['token', 'otro']` son dos cosas seguidas, no una y su valor.
            // Solo lo es si el nombre es un texto: tras `os.environ["CLAVE"],` o `clave,` empieza otra cosa.
            let named = c[1].contains(['"', '\'', '`']) && !c[1].contains([')', ']']);
            let list = sign == "," && !(named && (flag || in_call(before) || caps && couple(before, body, after)));
            let phrase = sign == "," && !(flag || caps) && body.trim().contains(char::is_whitespace);
            let opened = sign == "," && before.trim_end_matches(['"', '\'']).ends_with("open(");
            // `TOKEN=`orden`` toma lo que escriba la orden.
            let order = mark == "`" && lang != Lang::Code && c[2].is_empty() && c[4].is_empty();
            if order || phrase || list || opened || (sign != "=" && !body.contains(char::is_alphanumeric)) {
                continue;
            }
            if sign == "," && body.starts_with('-') {
                continue;
            }
            let formatted = after.strip_prefix(mark).is_some_and(|a| a.starts_with(".format"));
            let kind = match lang {
                _ if prefix.contains('f') || formatted => From::Code,
                Lang::Code if mark.ends_with('`') => From::Code,
                Lang::Code if !body.contains("${") => From::Nowhere,
                _ if mark.ends_with('\'') && !script => From::Nowhere,
                _ if mark == "'" && !inside && within.is_none() => From::Nowhere,
                _ if console => From::Shell,
                _ => From::Nowhere,
            };
            found(from + at, body, kind);
            continue;
        }
        if !["=", ":", ":=", "=="].contains(&sign) || value.is_empty() || c[4].contains('\n') {
            continue;
        }
        let tight = sign == "=" && c[2].is_empty() && c[4].is_empty();
        let first = FIRST.is_match(line);
        let eol = &value[..value.find(['\n', '\r']).unwrap_or(value.len())];
        // En un programa, sin comillas solo hay números y nombres de otras cosas. `export X=y` es de una consola.
        let code = lang == Lang::Code && within.is_none() && !line.trim_end().ends_with("export");
        let word = if code { "" } else { &value[..bare(value, within, braces)] };
        let opens = value[word.len()..].starts_with('(');
        let call = opens && lang == Lang::Other && within.is_none();
        // En lo demás un paréntesis es una letra más.
        let word = if opens && !word.is_empty() && !call {
            let ends = |c: char| c.is_whitespace() || ";\"'".contains(c);
            &value[..word.len() + value[word.len()..].find(ends).unwrap_or(value.len() - word.len())]
        } else {
            word
        };
        let number = NUMBER.find(value).filter(|_| ENDS.is_match(name)).map(|m| m.as_str());
        let kind = if console { From::Shell } else { From::Nowhere };
        let chain = tight && (within.is_some() || !script) && CHAIN.is_match(line);
        let taken = if let Some(q) = within {
            // Entre comillas dentro de otras, acaba en las de dentro.
            let nearest = before.trim_end_matches('-').chars().next_back().filter(|c| ['"', '\''].contains(c));
            let up = &eol[..upto(eol, braces, |c| c == q || nearest == Some(c))];
            let head = nearest.is_some() || before.trim_end_matches('-').ends_with(q);
            match sign {
                ":" if header => Some(up),
                _ if chain => Some(link(up, word)),
                // Dentro de comillas, `clave: algo` es una frase.
                ":" => number.or((c[4].is_empty() && ENDS.is_match(name)).then_some(word)),
                // `"CLAVE=a&b"` se entrecomilla justo por eso. Solo la corta otra variable.
                _ if tight && head => Some(whole_value(up, word)),
                _ if tight => Some(word),
                _ => None,
            }
        } else if code {
            number
        } else if chain {
            Some(link(eol, word))
        } else if flag && sign == ":" && c[2].is_empty() && c[4].is_empty() {
            Some(word)
        } else if call || before.ends_with('$') && sign == ":" {
            None
        } else if tight && lang == Lang::Shell && CMD_SET.is_match(line) {
            // `set CLAVE=x&& orden` o `set CLAVE=x& orden`; `^&` es una letra más.
            let ends = eol.match_indices(['&', '|']).find(|(i, _)| !eol[..*i].ends_with('^'));
            Some(&eol[..ends.map_or(eol.len(), |(i, _)| i)])
        } else if lang == Lang::Shell && !closed {
            match sign {
                ":" if header || (first && script) => Some(comment(eol)),
                ":" if !script && (c[4].len() + c[2].len() > 0 || ENDS.is_match(name)) => Some(word),
                // En un `.env` el valor es toda la línea.
                "=" if inside && first => Some(whole_value(comment(eol), word)),
                "=" if tight || first || !script => Some(word),
                _ => number,
            }
        } else if caps && !closed && (tight || (first && (sign == ":" || lang == Lang::Other))) {
            let program = eol.trim_end().ends_with([',', ';']) || eol.contains('(');
            if sign == ":" { (!program).then(|| comment(eol)) } else { Some(word) }
        } else {
            number
        };
        let Some(v) = taken.filter(|v| !v.is_empty() && !nothing(v)) else { continue };
        let v = AFTER.captures(v).map_or(v, |c| &v[..c.get(1).unwrap().start()]);
        let kind = if within.is_some() && v.contains('{') && lang != Lang::Shell { From::Code } else { kind };
        found(from, v, kind);
    }
    out
}

/// Lo mismo en `Server=x;Password=y;`, donde solo lo corta el `;`.
fn link<'a>(all: &'a str, word: &'a str) -> &'a str {
    if all.starts_with(['$', '%', '{', '`', '\\']) { word } else { all.split(';').next().unwrap_or(all) }
}

/// `-Password`, `-token`: el nombre de una opción que no puede ser a la vez la contraseña de nadie.
static EXACT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!("(?i)^(?:{SECRET_WORDS}|pass|pwd?|pin)$")).expect("regex fija"));

/// `-pclave`: va pegada, así que eso no es el nombre de una opción como `-password`.
fn stuck(arg: &str) -> bool {
    const LONG: [&str; 9] = ["ass", "wd", "at", "in", "sk", "g", "rivate", "roxy", "ublic"];
    // `-pfxPassword` termina diciendo lo que es: es una opción.
    static ENDS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(&format!("(?i)(?:{SECRET_WORDS}|pass|pwd)$")).expect("regex fija"));
    arg.strip_prefix("-p").is_some_and(|v| !v.is_empty() && !LONG.iter().any(|l| v.starts_with(l)) && !ENDS.is_match(v))
}

/// Lo que un script de consola escribe tal cual: `<<EOF … EOF`.
fn heredocs(text: &str) -> Vec<Range<usize>> {
    static TAG: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"<<-?[ \t]*\\?["']?([A-Za-z_]\w*)["']?[^\n]*\n"#).expect("regex fija"));
    let ends = |from: usize, tag: &str| {
        let mut at = from;
        for l in text[from..].split_inclusive('\n') {
            if l.trim() == tag {
                break;
            }
            at += l.len();
        }
        at
    };
    TAG.captures_iter(text).map(|c| (c.get(0).unwrap().end(), c)).map(|(at, c)| at..ends(at, &c[1])).collect()
}

/// `usuario, clave = "ana", "demo"`: cada valor es de quien está en su sitio. Da también dónde están esas líneas.
/// Con cualquier otra cosa a la derecha, como `linea.split("=")`, no se sabe, y esa línea se lee como las demás.
fn unpacked(text: &str) -> (Vec<Named>, Vec<Range<usize>>) {
    static LINE: LazyLock<Regex> = LazyLock::new(|| {
        let one = r#"(?:[bBrRuU]{0,2}(?:"(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*')|[\w.]+)"#;
        let all = format!(r"{one}(?:[ \t]*,[ \t]*{one})+");
        Regex::new(&format!(
            r"(?m)^[ \t]*(?:(?:const|let|var)\s+)?[\[(]?[ \t]*([\w.]+(?:[ \t]*,[ \t]*[\w.]+)+)[ \t]*[\])]?[ \t]*=[ \t]*[\[(]?[ \t]*({all})[ \t]*[\])]?[ \t]*;?[ \t]*(?:(?:#|//).*)?\r?$"
        ))
        .expect("regex fija")
    });
    static EACH: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#""((?:[^"\\]|\\.)*)"|'((?:[^'\\]|\\.)*)'|[\w.]+"#).expect("regex fija"));
    let (mut out, mut lines) = (Vec::new(), Vec::new());
    for c in LINE.captures_iter(text) {
        let names = c[1].split(',').map(|n| n.trim().rsplit('.').next().unwrap_or_default());
        let right = c.get(2).unwrap();
        // El prefijo de `b"demo"` no es otro valor.
        let values = EACH.captures_iter(right.as_str());
        let values: Vec<_> =
            values.filter(|v| !right.as_str()[v.get(0).unwrap().end()..].starts_with(['"', '\''])).collect();
        if names.clone().count() != values.len() || !names.clone().any(|n| sensitive(n, "")) {
            continue;
        }
        for (name, v) in names.zip(values).filter(|(n, _)| sensitive(n, "")) {
            if let Some(v) = v.get(1).or(v.get(2)).filter(|v| !v.is_empty()) {
                out.push((name.to_string(), right.start() + v.start()..right.start() + v.end()));
            }
        }
        lines.push(c.get(0).unwrap().range());
    }
    (out, lines)
}

/// `("CLAVE", "demo")` y `["CLAVE", "demo"]`: los dos solos, y el segundo no es el nombre de otra variable. También los que
/// siguen a la orden que guarda una: `["setx", "CLAVE", "demo"]`.
fn couple(before: &str, body: &str, after: &str) -> bool {
    static KEEPS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)\b(?:setx(?:\.exe)?|user-secrets["'\s,]+set)["'][^\n]*$|\bsetx\s[^\n]*$"#)
            .expect("regex fija")
    });
    if KEEPS.is_match(before.rsplit('\n').next().unwrap_or_default()) {
        return true;
    }
    let quote = |c: char| "\"'`".contains(c);
    let (before, after) = (before.trim_end_matches(quote).trim_end(), after.trim_start_matches(quote).trim_start());
    // Entre corchetes y con una coma al final, `"PORT",` es otro nombre de una lista escrita uno por línea.
    let (after, list) = after.strip_prefix(',').map_or((after, false), |a| (a, before.ends_with('[')));
    let listed = (list || body.contains('_')) && !body.contains(|c: char| c.is_lowercase());
    before.ends_with(['(', '[']) && after.trim_start().starts_with([')', ']']) && !listed
}

/// ¿Está entre los argumentos de `algo(…`? En `('usuario', 'clave', 'correo')` son nombres seguidos.
fn in_call(before: &str) -> bool {
    let (mut deep, mut chars) = (0, before.chars().rev().take(400));
    while let Some(c) = chars.next() {
        match c {
            ')' | ']' | '}' => deep += 1,
            '(' if deep == 0 => return chars.next().is_some_and(|c| c.is_alphanumeric() || c == '_'),
            '[' | '{' if deep == 0 => return false,
            '(' | '[' | '{' => deep -= 1,
            _ => {}
        }
    }
    false
}

/// El valor de `CLAVE=…` cuando puede llevar espacios o `&`, porque iba entre comillas o es una línea de un `.env`.
/// `word` es lo que tomaría una consola.
fn whole_value<'a>(all: &'a str, word: &'a str) -> &'a str {
    // Donde empieza la siguiente variable de `a=1&b=2` o de `Server=x;Password=y`.
    static NEXT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[&;]\s*\w[\w. -]*=").expect("regex fija"));
    // Detrás viene otra cosa: `TOKEN=x orden --opción`, `password=x host=y`.
    static MORE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s(?:--?\w|[\w.-]+=|&&|\|)|;\s").expect("regex fija"));
    if all.starts_with(['$', '%', '{', '`', '\\']) {
        return word;
    }
    let all = &all[..NEXT.find(all).map_or(all.len(), |m| m.start())];
    if MORE.is_match(all) { all.split_whitespace().next().unwrap_or(all).trim_end_matches(';') } else { all }
}

/// Lo que sigue abierto al final de un trozo de línea: comillas y, en una consola, cada `$(`, que empieza de nuevo.
fn open_quote(line: &str, orders: bool, open: &mut Vec<char>) {
    let (mut chars, mut last) = (line.chars(), ' ');
    while let Some(c) = chars.next() {
        let quote = open.last().copied().filter(|q| *q != ')');
        match c {
            '\\' => {
                chars.next();
            }
            c if open.last() == Some(&c) => {
                open.pop();
            }
            '"' | '\'' | '`' if quote.is_none() => open.push(c),
            '(' if orders && (last == '$' && quote != Some('\'') || open.last() == Some(&')')) => open.push(')'),
            _ => {}
        }
        last = c;
    }
}

/// ¿El último texto abierto aquí se rellena con llaves? `f"…` y `` `… ``.
fn template(before: &str) -> bool {
    before
        .rfind(['"', '\'', '`'])
        .is_some_and(|q| before[q..].starts_with('`') || before[..q].trim_end_matches(['r', 'R']).ends_with(['f', 'F']))
}

/// Cuánto ocupa lo que se rellena solo y empieza aquí, con las comillas que lleve dentro: `$(…)`, `${…}` y, con `braces`,
/// `{…}`. Si no se cierra, no es eso.
fn inset(text: &str, braces: bool) -> Option<usize> {
    let from = match text.as_bytes() {
        [b'$', b'(' | b'{', ..] => 1,
        [b'{', next, ..] if braces && *next != b'{' => 0,
        _ => return None,
    };
    let mut open: Vec<char> = Vec::new();
    // ponytail: hasta 2000 letras, para no recorrer un script entero en cada `$(` sin cerrar.
    let mut chars = text.char_indices().skip(from).take(2000);
    while let Some((i, c)) = chars.next() {
        let quote = open.last().copied().filter(|q| "\"'`".contains(*q));
        match c {
            '\\' => {
                chars.next();
            }
            c if open.last() == Some(&c) => {
                open.pop();
                if open.is_empty() {
                    return Some(i + c.len_utf8());
                }
            }
            // Entre comillas solo cuenta otro `$(…)`, y entre las simples, nada.
            '(' | '{' if quote.is_none() || quote != Some('\'') && text[..i].ends_with('$') => {
                open.push(if c == '(' { ')' } else { '}' });
            }
            '"' | '\'' | '`' if quote.is_none() => open.push(c),
            _ => {}
        }
    }
    None
}

/// Hasta dónde llega un texto que acaba en una de esas letras, sin contar las de dentro de `$(…)`.
fn upto(text: &str, braces: bool, ends: impl Fn(char) -> bool) -> usize {
    let mut i = 0;
    while let Some(c) = text[i..].chars().next().filter(|c| !ends(*c)) {
        i += inset(&text[i..], braces).unwrap_or(c.len_utf8());
    }
    i
}

/// Hasta dónde llega un texto ya abierto con `mark`. `fills` dice si dentro se rellena algo, y si basta con unas llaves.
fn quoted(body: &str, mark: &str, within: Option<char>, lines: bool, fills: Option<bool>) -> usize {
    let lines = lines || mark.len() > 2 || mark == "`";
    let mut i = 0;
    while let Some(c) = body[i..].chars().next() {
        if let Some(n) = fills.and_then(|braces| inset(&body[i..], braces)) {
            i += n;
            continue;
        }
        if body[i..].starts_with(mark) {
            // `'it''s'` sigue siendo el mismo.
            if i > 0 && mark.len() == 1 && body[i + 1..].starts_with(mark) {
                i += 2;
                continue;
            }
            return i;
        }
        if within == Some(c) || (c == '\n' && !lines) {
            return i;
        }
        i += c.len_utf8();
        if c == '\\' && !mark.starts_with('\\') {
            i += body[i..].chars().next().map_or(0, char::len_utf8);
        }
    }
    i
}

/// Hasta dónde llega un valor sin comillas, como lo cortaría una consola.
fn bare(value: &str, within: Option<char>, braces: bool) -> usize {
    let (mut open, mut deep, mut last, mut past) = (None, 0, ' ', 0);
    for (i, c) in value.char_indices() {
        if i < past {
            continue;
        }
        let escaped = std::mem::replace(&mut last, c) == '\\';
        if let Some(n) = inset(&value[i..], braces).filter(|_| !escaped && open != Some('\'')) {
            past = i + n;
            continue;
        }
        if within == Some(c) && !escaped {
            return i;
        }
        match (c, open) {
            _ if escaped => {}
            (c, Some(q)) => open = open.filter(|_| c != q),
            ('"' | '\'', None) => open = Some(c),
            ('(', None) if deep > 0 || value[..i].ends_with('$') => deep += 1,
            (')', None) if deep > 0 => deep -= 1,
            (c, None) if deep == 0 && (c.is_whitespace() || ";|&<>()`".contains(c)) => return i,
            _ => {}
        }
    }
    value.len()
}

/// Una línea de YAML sin su comentario.
fn comment(line: &str) -> &str {
    line.split(" #").next().unwrap_or(line).trim_end()
}

/// `curl -u ana:clave`: solo es una contraseña lo que va detrás de los dos puntos.
const CURL_USER: &str = "curl -u";
/// `mysql -pclave`: va pegada a la letra.
const GLUED: &str = "mysql -p";
/// `ssh equipo "orden"`, `bash -c "orden"`: el argumento es una orden entera, que leerá una consola.
const ORDERED: &str = "sh -c";

/// Todo lo que hay en un texto, en orden y sin solaparse. `name` es cómo se llama ese valor: su variable o su argumento.
fn scan(text: &str, spot: Spot, name: &str) -> Vec<Hit> {
    let mut out: Vec<Hit> = Vec::new();
    let mut add = |at: Range<usize>, what: What| {
        let (mut at, mut what) = (at, what);
        if at.is_empty() {
            return;
        }
        // Dos trozos de la misma contraseña son una.
        let crosses = |h: &Hit, at: &Range<usize>| at.end > h.at.start && at.start < h.at.end;
        let mut old: Vec<Hit> = out.extract_if(.., |h| crosses(h, &at)).collect();
        let secret = |w: &What| matches!(w, What::Secret { .. });
        if !old.is_empty() && !(secret(&what) && old.iter().all(|h| secret(&h.what))) {
            out.append(&mut old);
            return;
        }
        for h in old {
            at = at.start.min(h.at.start)..at.end.max(h.at.end);
            if let (What::Secret { sure, .. }, What::Secret { sure: was, name }) = (&what, &h.what) {
                what = What::Secret { sure: *sure || *was, name: name.clone() };
            }
        }
        out.push(Hit { at, what });
    };
    for c in GAP.captures_iter(text) {
        let kind = Gap::ALL.iter().find(|(_, w)| *w == &c[1]).map_or(Gap::Text, |(g, _)| *g);
        add(c.get(0).unwrap().range(), What::Gap(kind, c[2].trim().into()));
    }
    let sure = |at: &Range<usize>| KNOWN.is_match(&text[at.clone()]);
    // Lo que se llama como una contraseña, entero: aquí no hay una consola que le dé otro sentido a `$` o a un espacio.
    let marks = if spot == Spot::Marks { From::Marks } else { From::Nowhere };
    let mut field = |name: &str, value: Range<usize>| {
        for part in typed(&text[value.clone()], marks) {
            let at = value.start + part.start..value.start + part.end;
            add(at.clone(), What::Secret { sure: sure(&at), name: name.into() });
        }
    };
    let mut done = sensitive(name, text);
    let mut more = Vec::new();
    if done {
        field(name, 0..text.len());
    } else if name == CURL_USER {
        let at = text.find(':').map_or(text.len(), |i| i + 1);
        field("contraseña", at..text.len());
    } else if name == GLUED {
        let at = if text.starts_with("--") { text.find('=').map_or(2, |i| i + 1) } else { 2 };
        field("contraseña", at..text.len());
    } else if spot == Spot::Marks && name != ORDERED {
        // `--env=CLAVE=valor` lleva una dentro de otra.
        let mut from = 0;
        while let Some(c) = EACH.captures(&text[from..]).filter(|_| !done) {
            let value = from + c.get(2).unwrap().start();
            done = sensitive(&c[1], &c[2]);
            if done {
                // `Password={clave};Server=casa`: lo que sigue se mira aparte.
                let rest = AFTER.captures(&text[value..]).map(|c| value + c.get(1).unwrap().start());
                field(&c[1], value..rest.unwrap_or(text.len()));
                if let Some(rest) = rest {
                    let inner = scan(&text[rest..], spot, "").into_iter();
                    let inner = inner.filter(|h| matches!(h.what, What::Secret { .. }));
                    more.extend(inner.map(|h| Hit { at: rest + h.at.start..rest + h.at.end, ..h }));
                }
            }
            from = value;
        }
    }
    for h in more {
        add(h.at, h.what);
    }
    if !done && spot != Spot::Prose {
        for (name, at) in pairs(text, spot) {
            add(at.clone(), What::Secret { sure: sure(&at), name });
        }
    }
    let secret = |sure, name: &str| What::Secret { sure, name: name.into() };
    for m in KNOWN.find_iter(text) {
        add(m.range(), secret(true, if name.is_empty() { "token" } else { name }));
    }
    // Lo que hay alrededor ya dice que es una credencial.
    let console = text.contains([' ', '"', '\'']);
    // Con `order`, lo que hay es una orden: aunque esté dentro de un programa, `$CLAVE` la pone la consola.
    let mut group = |re: &Regex, called: Option<&str>, order: bool| {
        for c in re.captures_iter(text) {
            let m = (1..c.len()).rev().find_map(|i| c.get(i)).unwrap();
            // Si lo cortó una comilla de dentro de `$(…)`, sigue hasta donde se cierra.
            let code = spot == Spot::Script(Lang::Code);
            let (mut i, mut end) = (m.start(), m.end());
            let fills = if code { template(&text[..i]) } else { !text[end..].starts_with('\'') };
            while fills && i < end {
                i += inset(&text[i..], code).unwrap_or_else(|| text[i..].chars().next().map_or(1, char::len_utf8));
                end = end.max(i);
            }
            let value = &text[m.start()..end];
            // Una dirección con algo delante, en el mismo texto, es parte de una orden: `"git clone https://…"`.
            let head = text[..m.start()].trim_end_matches(|c: char| !c.is_whitespace() && !"\"'`".contains(c));
            let order = order || c[0].starts_with([':', '?', '&']) && head.ends_with([' ', '\t']);
            // `Buffer.from("sha256:abc")` puede ser cualquier cosa si nadie habla de base64.
            if BYTES.is_match(&c[0]) && !text.to_lowercase().contains("base64") {
                continue;
            }
            let before = text[c.get(0).unwrap().start()..m.start()].trim_end_matches(['"', '\'', '\\']);
            if before.ends_with("-p") && (PORT.is_match(value) || PARENTS.is_match(before) && TOGETHER.is_match(value))
            {
                continue;
            }
            let from = match spot {
                Spot::Script(_) if value.contains('{') && !value.contains("${") && (code || !value.contains("$(")) => {
                    From::Code
                }
                Spot::Script(Lang::Code) if value.contains("${") => From::Code,
                // `run("mysql -p$CLAVE")`: la orden la lee una consola.
                Spot::Script(Lang::Code) if order && BORROWED.is_match(value) => From::Shell,
                Spot::Script(Lang::Code) => From::Nowhere,
                Spot::Script(Lang::Other) => From::Power,
                Spot::Script(_) => From::Shell,
                Spot::Marks if !console => From::Marks,
                Spot::Marks => From::Both,
                _ => From::Nowhere,
            };
            for part in typed(value, from) {
                add(m.start() + part.start..m.start() + part.end, secret(false, called.unwrap_or_else(|| &c[1])));
            }
        }
    };
    group(&IN_URL, Some("contraseña"), false);
    group(&IN_BASIC, Some("contraseña"), false);
    group(&IN_QUERY, None, false);
    group(&BEARER, Some("token"), false);
    if spot != Spot::Prose {
        group(&ONLY_BEARER, Some("token"), false);
        group(&CURL, Some("contraseña"), true);
        group(&AUTH_PAIR, Some("contraseña"), false);
        group(&SHORT, Some("contraseña"), true);
        group(&LISTED, Some("contraseña"), false);
        group(&LISTED_LOGIN, Some("contraseña"), false);
        group(&LISTED_CURL, Some("contraseña"), false);
        group(&OTHERS, Some("contraseña"), true);
        group(&PIPED, Some("contraseña"), true);
        group(&STORED, Some("contraseña"), true);
        group(&SECURE, Some("contraseña"), false);
    }
    for at in paths(text, spot, name == ORDERED) {
        add(at, What::Path);
    }
    for m in MAIL.find_iter(text) {
        let low = m.as_str().to_lowercase();
        let made_up = low.contains("@example.") || low.ends_with(".test") || low.ends_with(".example");
        // `https://x:$TOKEN@casa.com`: eso es una variable, no el nombre de nadie.
        let named = ["$", "$env:"].iter().any(|s| text[..m.start()].ends_with(s));
        if !made_up && !named && !low.starts_with("git@") && !low.contains("noreply") && !VERSION.is_match(&low) {
            add(m.range(), What::Mail);
        }
    }
    out.sort_by_key(|h| h.at.start);
    out
}

/// Las rutas absolutas de un texto. Ante la duda se toma de más: mejor pedir una carpeta que enseñar su nombre.
/// En una orden (`ordered`), un espacio sin comillas separa; en un argumento suelto puede ser del nombre. `cmd /c` admite los
/// dos si empieza por la ruta: ahí separa lo que va detrás de un programa, como en `C:\Mis cosas\web.bat ya`.
fn paths(text: &str, spot: Spot, ordered: bool) -> Vec<Range<usize>> {
    // Lo que no puede ser el resto de un nombre: otra opción, otra orden u otra ruta.
    static NEXT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"^\s(?:[-/&|<>"'$%{]|[A-Za-z]:[\\/]|\\\\|\w+://)"#).expect("regex fija"));
    static FILE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\.(?:bat|cmd|exe|ps1|py|vbs)$").expect("regex fija"));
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
            (Some(q), _) => c == q || (c == '$' && matches!(spot, Spot::Script(_))),
            // `/home/ana/Mis\ cosas`.
            _ if c == ' ' && text[from..from + i].ends_with('\\') && text[from..].starts_with('/') => false,
            (None, Spot::Script(_)) => c.is_whitespace() || "\"'`<>|;,)&$".contains(c),
            (None, Spot::Marks) if ordered && (from > 0 || text.starts_with('/')) => {
                c.is_whitespace() || "\"'`<>|;,)&$".contains(c)
            }
            (None, Spot::Marks) if ordered && c == ' ' && FILE.is_match(&text[..i]) => true,
            (None, Spot::Marks) if (ordered || text[..from].ends_with(' ')) && NEXT.is_match(&text[from + i..]) => true,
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
    /// La opción de texto con la que se compara, en una condición.
    asks: Option<String>,
    /// La opción dice que esto es de quien la usa, y cómo se llama.
    own: Option<String>,
    folder: bool,
    /// Lo crea el propio paso: es normal que aún no exista.
    made: bool,
    /// Un argumento donde ese programa suele llevar la contraseña, como el de `mongodump -p`.
    hinted: bool,
}

impl Place {
    /// Al recibir una rutina solo se buscan rutas y huecos. De cómo se llama el valor importa si es una orden entera.
    fn order(&self) -> &str {
        if self.name == ORDERED { ORDERED } else { "" }
    }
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
        asks: None,
        own: None,
        folder: false,
        made: false,
        hinted: false,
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
                "script" => new(Spot::Script(lang(step)), &format!("{at}: su script"), ""),
                "env" => new(Spot::Marks, &format!("{at}: {}", rest.first()?), rest.first()?),
                "cmd" => {
                    // `--token abc`: el nombre está en el argumento anterior.
                    let n = rest.first()?.parse::<usize>().ok()?;
                    let before = n.checked_sub(1).map(|b| word(&step["cmd"][b])).unwrap_or_default();
                    let flag = before.starts_with('-') && !before.contains(['=', ':']) && !stuck(&before);
                    // `setx CLAVE valor`. Solo ahí: en lo demás, lo que parece un nombre puede ser la contraseña misma.
                    let two = n.checked_sub(2).map(|b| last(&word(&step["cmd"][b])).to_lowercase()).unwrap_or_default();
                    // De `/M`, detrás de la barra.
                    let variable = ["setx", "setx.exe", "m"].contains(&&*two) && SECRET_NAME.is_match(&before);
                    let this = word(&step["cmd"][n]);
                    let program = last(&word(&step["cmd"][0])).to_lowercase();
                    // `docker exec bd mysql …`: el programa no siempre va el primero.
                    let after = |names: &[&str]| {
                        let earlier = step["cmd"].as_array().into_iter().flatten().take(n);
                        earlier.map(|a| last(&word(a)).to_lowercase()).any(|a| names.iter().any(|p| a.starts_with(p)))
                    };
                    let (curl, mysql) = (after(&["curl"]), after(&["mysql", "mariadb", "7z"]));
                    let upper = after(&["sqlcmd", "bcp", "unzip"]);
                    let flag = flag && !(upper && before.len() > 2 && before.starts_with("-P"));
                    let list = || step["cmd"].as_array().into_iter().flatten().take(n).map(word);
                    let exact = |names: &[&str]| {
                        list().map(|a| last(&a).to_lowercase()).any(|a| names.contains(&a.trim_end_matches(".exe")))
                    };
                    let port = this
                        .strip_prefix("-p")
                        .is_some_and(|p| PORT.is_match(p) || TOGETHER.is_match(p) && exact(&["mkdir", "cp"]));
                    let login = ["docker", "podman"].iter().any(|p| program.starts_with(p))
                        && step["cmd"].as_array().is_some_and(|l| l.iter().any(|a| *a == "login"));
                    // Detrás del programa que lanza, `-p` ya es de `ssh`: el puerto.
                    let own = |i: usize| word(&step["cmd"][i]).starts_with('-') || step["cmd"][i - 1] == "-P";
                    let short = program.starts_with("sshpass") && (1..n).all(own) || login;
                    let glued = this.len() > 2 && this.starts_with("-p");
                    let uses = |a: &str| CURL_USES.find(a).map(|m| m.end()).filter(|_| curl);
                    // `ssh equipo "orden"`, y en `bash -ec "orden"` la letra va con otras.
                    // En `wsl ls "/mnt/c/Mis cosas"` ya es un argumento, y el espacio es suyo.
                    let on = |a: &String| last(a).to_lowercase().trim_end_matches(".exe") != "wsl";
                    let wsl: Vec<String> = list().skip_while(on).skip(1).collect();
                    let option = |i: usize| wsl[i].starts_with('-') && !["--", "-e", "--exec"].contains(&&*wsl[i]);
                    let first = (0..wsl.len()).all(|i| wsl[i].starts_with('-') || i > 0 && option(i - 1));
                    let remote = !this.starts_with('-')
                        && (exact(&["ssh", "plink", "concurrently"]) || first && exact(&["wsl"]))
                        && (!flag || ["-t", "-tt", "-T", "-n", "--"].contains(&&*before));
                    let shell = before.ends_with('c')
                        && !before.starts_with("--")
                        && exact(&["bash", "sh", "zsh", "dash", "ash", "ksh", "tcsh", "fish"]);
                    // `aws configure set aws_secret_access_key X`: lo dice la orden, no el argumento anterior.
                    let line = list().chain([this.clone()]).collect::<Vec<_>>().join(" ");
                    let stored = |from: usize| {
                        STORED.captures(&line).and_then(|c| (1..c.len()).find_map(|i| c.get(i))).map(|m| m.start())
                            == Some(line.len() - this.len() + from)
                    };
                    let name = match before.trim_start_matches('-') {
                        "pw" if after(&["plink", "pscp", "psftp"]) => "password",
                        "/c" | "/C" | "/k" | "/K" | "command" | "Command" => ORDERED,
                        // En `nginx -c /etc/nginx.conf` es un archivo.
                        "c" | "lc"
                            if shell
                                || !this.starts_with('/')
                                || exact(&["su", "runuser", "script", "flock", "pwsh", "powershell"]) =>
                        {
                            ORDERED
                        }
                        // En `git` o `tar` es la carpeta.
                        "C" if exact(&["powershell", "pwsh"]) => ORDERED,
                        _ if flag && shell || remote && this.contains(' ') => ORDERED,
                        _ if flag && uses(&before) == Some(before.len()) => CURL_USER,
                        _ if uses(&this).is_some_and(|n| n < this.len()) => CURL_USER,
                        _ if stored(0) => "contraseña",
                        _ if this.starts_with("-b") && stored(2) || this.starts_with("--body=") && stored(7) => GLUED,
                        _ if glued && !port && (mysql || short) => GLUED,
                        "p" if flag && short => "password",
                        _ if upper && this.len() > 2 && this.starts_with("-P") => GLUED,
                        "P" if flag && upper => "password",
                        "a" if flag && after(&["redis-cli"]) => "password",
                        n if flag && bare_flag(n, &this) => "",
                        // `-hpMiClave x`: solo es un nombre si es justo una de esas palabras.
                        n if flag && !before.starts_with("--") && sensitive(n, &this) && !EXACT.is_match(n) => {
                            "contraseña"
                        }
                        n if flag || variable => n,
                        _ => "",
                    };
                    let given = HINTED.captures(&this).and_then(|c| c.get(1)).map(|m| m.as_str());
                    let given = given.or(["-p", "-P", "-a", "-w"].contains(&&*before).then_some(&*this));
                    let hinted = given.is_some_and(|v| !PORT.is_match(v) && !typed(v, From::Marks).is_empty())
                        && list().map(|a| last(&a)).any(|a| a != "login" && KEYED.is_match(&a));
                    // `net use Z: ruta clave /user:ana`: la contraseña va suelta entre lo demás.
                    let hinted = hinted || exact(&["net"]) && GIVEN.is_match(&line);
                    Place { hinted, ..new(Spot::Marks, &at, name) }
                }
                "to" => Place { made: true, ..new(Spot::Marks, &at, "") },
                // Con qué se compara una opción puede ser justo su contraseña.
                "when" if rest.last() == Some(&"is") => {
                    let id = word(&step["when"][rest.first()?.parse::<usize>().ok()?]["control"]);
                    let control = doc["controls"].as_array().and_then(|l| l.iter().find(|c| c["id"] == *id));
                    let label = control.map(|c| word(&c["label"])).unwrap_or_default();
                    let name = match control {
                        Some(c) if c["kind"] == "secret" => "contraseña",
                        Some(c) if is_text(c) => called(&id, &label),
                        _ => "",
                    };
                    let asks = control.is_some_and(is_text).then_some(id.clone());
                    Place { asks, ..new(Spot::Value, &format!("{at}: cuándo se hace"), name) }
                }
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
    let memory = b.memory.map(|mut m| {
        // Un permiso es de la persona y del equipo donde lo dio.
        m.trusted.clear();
        m.keep_only(&r);
        m
    });
    Ok((r, memory))
}

/// Las contraseñas que un archivo trae escritas, en la opción o en lo que se recordaba de ella. Al leerlo se quitan.
fn written(text: &str) -> Vec<String> {
    let doc: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_default();
    let has = |v: &Value| v.as_str().is_some_and(|v| !v.is_empty());
    let mut setups = vec![&doc["memory"]["last"]];
    setups.extend(doc["memory"]["presets"].as_array().into_iter().flatten().map(|p| &p["setup"]));
    let secret = doc["controls"].as_array().into_iter().flatten().filter(|c| c["kind"] == "secret");
    secret
        .filter(|c| {
            has(&c["default"]) || c["id"].as_str().is_some_and(|id| setups.iter().any(|s| has(&s["values"][id])))
        })
        .map(|c| c["label"].as_str().or(c["id"].as_str()).unwrap_or_default().to_string())
        .collect()
}

/// Las opciones de una lista que no dicen cuánto valen. Con más de una no se puede guardar; con una, el paso recibiría
/// un texto vacío, y quien la escribió puede no saberlo.
fn unsaid(text: &str) -> Vec<String> {
    let doc: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_default();
    let lists = doc["controls"].as_array().into_iter().flatten().filter(|c| c["kind"] == "choice");
    let one = |c: &Value| {
        let o = c["options"].as_array()?.iter().find(|o| o.get("value").is_none())?;
        let (list, it) = (c["label"].as_str()?, o["label"].as_str()?);
        Some(format!(
            "En la lista «{list}», a «{it}» le falta su `value`. Si la eliges, los pasos reciben un texto vacío."
        ))
    };
    lists.filter_map(one).collect()
}

/// Los valores iniciales que no sirven y se quitan al leer el archivo: la opción empezaría de otra forma sin decirlo.
fn odd(text: &str) -> Vec<String> {
    let doc: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_default();
    let list = doc["controls"].as_array().into_iter().flatten();
    let one = |c: &Value| {
        let was = c["default"].as_str().filter(|d| !d.is_empty())?;
        let c: super::Control = serde_json::from_str(&c.to_string()).ok()?;
        let now = match c.kind {
            _ if c.admits(was) => return None,
            ControlKind::Switch => "un interruptor solo entiende «true» o «false». Empezará apagada.".to_string(),
            _ => "eso no está en su lista. Empezará con lo primero que haya en ella.".to_string(),
        };
        Some(format!("La opción «{}» dice que empieza en «{was}», y {now}", c.label))
    };
    list.filter_map(one).collect()
}

/// Lo que `parse` quita al leer una rutina escrita a mano, para decirlo: no hace falta que nadie lo descubra después.
pub fn dropped(text: &str) -> Vec<String> {
    let secret = |name| {
        format!(
            "La contraseña «{name}» no se guarda en la rutina, así que la quité. Escríbela en su campo antes de ejecutarla."
        )
    };
    written(text).into_iter().map(secret).chain(odd(text)).chain(unsaid(text)).collect()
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
        VALUE = r"^invalid value: (?:integer|floating point) `(.*?)`";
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
    } else if let Some(c) = VALUE.captures(&raw) {
        format!("{} no vale ahí. Un puerto va de 1 a 65535, y un tiempo es un número entero de segundos.", &c[1])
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

/// Las opciones cuyo valor acaba siendo una contraseña, aunque no se llamen así: `DB_PASSWORD={dato}`. Se escribe algo
/// reconocible en su lugar y se mira si parece una. Primero las seguras; después, todas las que podrían serlo. En medio de
/// una orden o una función solo es seguro si se ve que la escribe de otra forma (`rewrites`).
/// ponytail: sigue el dato hasta la variable de su paso. Si un script lo guarda antes en otra, o lo pone con `%s`, solo se
/// avisa (`hollow`).
fn feeds(r: &Routine, doc: &Value) -> [Vec<String>; 2] {
    let mut out = [Vec::new(), Vec::new()];
    for c in r.controls.iter().filter(|c| matches!(c.kind, ControlKind::Text | ControlKind::Choice)) {
        let marker = Regex::new(&format!(r"\{{\{{|\}}\}}|\{{{}\}}", c.id)).expect("un identificador");
        // `TOKEN_FILE={ruta}` dice dónde está, no cuál es: eso se nota en su valor.
        let values = [&c.default].into_iter().chain(c.options.iter().map(|o| &o.value));
        let like = if values.into_iter().any(|v| v.contains(['/', '\\'])) { HERE[1] } else { HERE[0] };
        let mark = |t: &str| {
            let put = |m: &regex::Captures| if m[0].len() == 2 { m[0].to_string() } else { like.into() };
            marker.replace_all(t, put).into_owned()
        };
        let mut found = [false, false];
        each(&mut doc.clone(), &mut Vec::new(), &mut |path, text| {
            let Some(at) = place(doc, path).filter(|p| !found[0] && matches!(p.spot, Spot::Marks | Spot::Script(_)))
            else {
                return;
            };
            // Con qué nombres le llega a un programa: el que pone Maestro y las variables de su paso.
            let env = doc[&path[0]][path[1].parse::<usize>().unwrap_or_default()]["env"].as_object();
            let own = env.into_iter().flatten().filter(|(_, v)| v.as_str().is_some_and(|v| mark(v) != v));
            let names: Vec<String> = own.map(|(k, _)| k.clone()).chain([run::variable(&c.id)]).collect();
            let (base, low) = (if at.spot == Spot::Marks { mark(text) } else { text.clone() }, text.to_lowercase());
            // Casi ningún campo habla de ella, y preparar lo que sigue cuesta.
            if base == *text && !names.iter().any(|n| low.contains(&n.to_lowercase())) {
                return;
            }
            let names = names.iter().map(|n| regex::escape(n)).collect::<Vec<_>>().join("|");
            let reads = [
                format!(r#"(?i)(?:[\w.]*\benviron(?:\.get)?|[\w.]*\bgetenv|\bENV|[\w.]*\benv(?:\.get)?|\S*GetEnvironmentVariable)\s*[\[(]\s*["'](?:{names})["'][^\])\n]*[\])]|\bprocess\.env\.(?:{names})\b"#),
                format!(r"(?i)\$(?:env:)?(?:{names})\b|\$\{{(?:env:)?(?:{names})\b[^{{}}]*\}}|%(?:{names})%|!(?:{names})!"),
            ]
            .map(|re| Regex::new(&re).expect("nombres de variables"));
            let read = |a: &str, b: &str| not_user(&reads[1].replace_all(&reads[0].replace_all(&base, a), b));
            // Mirarlo cuesta: lo que ya se miró, no otra vez.
            let mut seen = BTreeSet::new();
            let mut hit = |t: &str| {
                if !t.contains(like) || !seen.insert(t.to_string()) {
                    return false;
                }
                let is = |h: &Hit| matches!(h.what, What::Secret { .. }) && t[h.at.clone()].contains(like);
                scan(t, at.spot, &at.name).iter().any(is)
            };
            // Suelta puede hacer falta entre comillas para que se lea como un valor; dentro de un texto, no.
            let quoted = format!("\"{like}\"");
            found[0] |= hit(&read(&quoted, like)) || hit(&read(&quoted, &quoted));
            for doubt in [false, true] {
                if found[0] {
                    break;
                }
                let sure = |t: &str, call: bool| t.contains(like) && (doubt || rewrites(t, like, call));
                let is = |m: Option<regex::Match>, call: bool| m.is_some_and(|m| sure(m.as_str(), call));
                // De dentro afuera: `btoa(`ana:${X}`)` necesita dos vueltas.
                let mut now = read(like, like);
                for n in 0..3 {
                    let new = HOLES.replace_all(&now, |m: &regex::Captures| {
                        let it = is(m.get(1).or(m.get(2)).or(m.get(3)), false) || is(m.get(4), true);
                        // El de al lado no deja ver el de fuera: `btoa(`${otro}:${X}`)`. Sigue siendo algo de otro sitio.
                        let other = m.get(1).is_none() && !m[0].contains(like);
                        if it {
                            like
                        } else if other {
                            "%x%"
                        } else {
                            &m[0]
                        }
                        .to_string()
                    });
                    let new = JOINED.replace_all(&new, |m: &regex::Captures| match (m.get(2), m.get(3)) {
                        (Some(it), _) if sure(addend(it.as_str()), false) => {
                            format!("{like}{}{}", &m[1], &it.as_str()[addend(it.as_str()).len()..])
                        }
                        (_, Some(_)) => format!("{}{like}", &m[4]),
                        _ => m[0].to_string(),
                    });
                    let new = BESIDE.replace_all(&new, "(${1}x${2}");
                    if new == now {
                        break;
                    }
                    now = not_user(&new);
                    found[usize::from(doubt)] |= hit(&now) || n == 0 && hit(&now.replace(like, &quoted));
                }
            }
        });
        for (out, _) in out.iter_mut().zip([found[0], found[0] || found[1]]).filter(|(_, f)| *f) {
            out.push(c.id.clone());
        }
    }
    out
}

/// Lo que va dentro de un texto: entre dos trozos con `+`, `{…}` y `${…}` de un programa, `$(…)` de una consola. Pero no
/// `{ token: … }` ni `{ orden … }`, que llevan los suyos dentro.
static HOLES: LazyLock<Regex> = LazyLock::new(|| {
    let kinds = [
        r#"["'`]\s*\+\s*([^+\n]+?)\s*\+\s*["'`]"#,
        r"\$\{([^{}\n]*)\}",
        r#"\{(\s*(?:sondaDe/?Maestro0[^{}\n]*|[A-Za-z_]\w*(?:[^\s\w{}:=][^{}\n]*)?|[^\w\s{}"'][^{}\n]*)\s*)\}"#,
        r"\$\(((?:[^()\n]|\((?:[^()\n]|\((?:[^()\n]|\([^()\n]*\))*\))*\))*)\)",
    ];
    Regex::new(&kinds.join("|")).expect("regex fija")
});

/// Lo que se escribe en lugar de un dato para ver adónde va: el segundo, si puede ser una ruta.
const HERE: [&str; 2] = ["sondaDeMaestro0", "sondaDe/Maestro0"];
/// En una punta de un texto: `"Bearer " + clave`.
static JOINED: LazyLock<Regex> = LazyLock::new(|| {
    let it = HERE.join("|");
    Regex::new(&format!(r#"(["'`])\s*\+\s*([^+\n;,]*?(?:{it})[^+\n;,]*)|({it})\s*\+\s*(["'`])"#)).expect("regex fija")
});

/// Lo que se suma, sin lo que cierra lo de fuera ni lo que sigue: en `{ token: "Bearer " + X }).json()`, solo `X`.
fn addend(text: &str) -> &str {
    let mut open = 0;
    let end = text.find(|c| {
        open += match c {
            '(' | '[' | '{' => 1,
            ')' | ']' | '}' => -1,
            _ => 0,
        };
        open < 0
    });
    &text[..end.unwrap_or(text.len())]
}

/// Lo que se suma delante de un texto que ya la lleva, dentro de una función: `btoa(otro + ":clave")`.
static BESIDE: LazyLock<Regex> = LazyLock::new(|| {
    let it = HERE.join("|");
    let one = r"[A-Za-z_$][\w.$]*(?:\([^()\n]*\)|\[[^\[\]\n]*\])*";
    Regex::new(&format!(r#"\(\s*{one}\s*\+\s*(["'`])([^"'`\n]*(?:{it}))"#)).expect("regex fija")
});

/// En `usuario:clave`, si las dos vienen de otro sitio, la primera no es la contraseña. Con `X:` o `X:api_token` sí puede.
fn not_user(text: &str) -> String {
    static USER: LazyLock<[Regex; 2]> = LazyLock::new(|| {
        let it = HERE.join("|");
        [
            format!(r#"()(?:{it})([)"'`}}]*(?:\s*\+\s*["'`])?:(?:[$%!{{]|["'`]\s*\+))"#),
            format!(r#"(%s:%s(?:\\n)?["']\s+["']?)(?:{it})(["']?\s+["']?\$)"#),
        ]
        .map(|re| Regex::new(&re).expect("regex fija"))
    });
    USER.iter().fold(text.to_string(), |t, re| re.replace_all(&t, "${1}ana${2}").into_owned())
}

/// Las funciones que solo leen un dato o lo escriben de otra forma, y las palabras que las acompañan.
#[rustfmt::skip]
const FUNCTIONS: [&str; 66] = [
    "quote", "quote_plus", "escape", "encodeuricomponent", "encodeuri", "escapedatastring", "urlencode", "str", "string",
    "btoa", "b64encode", "urlsafe_b64encode", "from", "tostring", "encode", "decode", "strip", "trim", "trimstart",
    "trimend", "replace", "replaceall", "lower", "upper", "tolowercase", "touppercase", "tobase64string", "getbytes",
    "environ", "get", "getenv", "env", "getenvironmentvariable", "process", "os", "buffer", "base64", "urllib", "parse",
    "uri", "convert", "text", "encoding", "utf", "utf8", "ascii", "system", "environment", "safe", "or", "s", "net",
    "webutility", "httputility", "web", "http", "util", "url", "lstrip", "rstrip", "split", "slice", "substring",
    "substr", "removeprefix", "removesuffix",
];
/// Lo mismo con las órdenes de una consola.
const COMMANDS: [&str; 25] = [
    "echo",
    "printf",
    "printenv",
    "base64",
    "tr",
    "sed",
    "awk",
    "jq",
    "cut",
    "head",
    "tail",
    "xxd",
    "od",
    "rev",
    "cat",
    "tee",
    "out-string",
    "openssl",
    "sha256sum",
    "shasum",
    "sha1sum",
    "md5sum",
    "iconv",
    "sort",
    "grep",
];

/// Si lo que rodea a un dato solo lo escribe de otra forma, como `quote(X)` o `$(echo "$X" | base64)`. No si sirve para
/// decidir o para preguntar a otro: en `pedir(X)`, `$(cat "$X")` o `X === 'ana' ? una : otra`, la contraseña es lo que sale.
fn rewrites(text: &str, like: &str, call: bool) -> bool {
    static TEXTS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#""[^"\n]*"|'[^'\n]*'|`[^`\n]*`"#).expect("regex fija"));
    static PICKS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)[=!]=|[<>?]|&&|\b(?:and|in|is|not|if)\b|-[ci]?(?:eq|ne|gt|lt|ge|le|like|match|in|contains|not\w+|and)\b")
            .expect("regex fija")
    });
    static CALLS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"([\w-]+)\s*[(\[]").expect("regex fija"));
    // A una orden se le da así; `cat "$X"` mira dentro de un archivo, y `jq --arg x "$X"`, si no lleva `-n`, también.
    static GIVEN: LazyLock<Regex> = LazyLock::new(|| {
        let null = r"^\s*jq\s[^|]*?(?:-\w*n\w*|--null-input)\s[^|]*--arg\s+\w+";
        Regex::new(&format!(r#"^\s*(?:echo|printf)\b[^|]*¤|(?:<<<|{null})\s*["']?[^"'\s]*¤"#)).expect("regex fija")
    });
    // Solo sirve para encontrar otra cosa: `claves[X]`, `claves.$X`, `(Get-Secret $X).Token`, `${T:-$(./token "$X")}`.
    static FINDS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\[[^\[\]]*¤|[\w\])]\.\s*¤|\(\s*[&.]?\s*[A-Za-z][\w./-]*\s+(?:¤|(?:-?\w|[·$])[^()]*¤)|\$\(")
            .expect("regex fija")
    });
    // Un trozo o una versión de sí mismo: `X.loquesea()[0]`.
    static PART: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"¤(?:\??\.\w+(?:\([^()¤]*\))?|\[[^\[\]¤]*\])").expect("regex fija"));
    // Un programa escrito en la propia línea que solo la escribe de otra forma vale lo que un `sed`.
    static INLINE: LazyLock<Regex> = LazyLock::new(|| {
        let does = r#"(?:python\d?|node|ruby|php)\s+-\w+\s+["'][^\n]*?(?:quote|encode|escape|strip|trim)"#;
        Regex::new(&format!(r"\|\s*(?:perl\s+-[pn]\w*e\b|xargs\s*$|{does})[^|\n]*")).expect("regex fija")
    });
    // Una orden que no empieza por letra: `./token.sh "$X"`, `& "$raiz/token.ps1" $X`, `"$PROGRAMA" "$X"`.
    static RUNS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(?:[.~/\\&]|[¤·$]\S*\s+[¤·$\w])").expect("regex fija"));
    let marked = INLINE.replace_all(&text.replace(like, "¤"), "| sed").into_owned();
    // `X if hay else ""`: lo que queda es `X`.
    let marked = marked.split_once(" if ").filter(|(it, _)| it.contains('¤')).map_or(&*marked, |(it, _)| it);
    let text = |m: &regex::Captures| if m[0].contains('¤') { "¤" } else { "·" };
    let plain = TEXTS.replace_all(marked, text).replace("??", "").replace("?.", ".").replace("||", " ");
    let known = |w: &str, all: &[&str]| all.contains(&&*w.to_lowercase());
    let mut parts = plain.split('|');
    let first = parts.next().unwrap_or_default().trim();
    let order = |p: &str| {
        let name = p.split_whitespace().next().unwrap_or_default();
        known(name, &COMMANDS) || name.to_lowercase().starts_with("convertto-")
    };
    if call && !(parts.all(order) && !plain.contains([';', '&'])) {
        return false;
    }
    if call && first.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return order(first) && GIVEN.is_match(marked);
    }
    let mut first = first.to_string();
    while let Some(m) = PART.find(&first).map(|m| m.range()) {
        first.replace_range(m, "¤");
    }
    // Leer un dato ya se ha cambiado antes por la marca: lo que quede busca otro.
    let writes = |w: &str| known(w, &FUNCTIONS) && !known(w, &["get", "env", "environ", "getenv", "process"]);
    !(call && RUNS.is_match(&first) || PICKS.is_match(&first) || FINDS.is_match(&first))
        && CALLS.captures_iter(&first).all(|c| writes(&c[1]))
}

/// Las opciones que son una contraseña aunque no estén marcadas: por cómo se llaman o por dónde acaban.
pub(super) fn secretive(r: &Routine) -> Vec<String> {
    let named = r.controls.iter().filter(|c| {
        matches!(c.kind, ControlKind::Text | ControlKind::Choice) && sensitive(called(&c.id, &c.label), &c.default)
    });
    let texts: Vec<&str> = r.controls.iter().filter(|c| c.kind == ControlKind::Text).map(|c| &*c.id).collect();
    let [fed, unsure] = feeds(r, &document(r, None));
    let mut out: Vec<String> = named.map(|c| c.id.clone()).chain(fed).collect();
    // Ante la duda, a un código de fuera no se le da. Una lista sí: lo que se elige en ella no suele ser un secreto, y sin
    // su valor dejarían de hacerse los pasos que dependen de él.
    out.extend(unsure.into_iter().filter(|id| texts.contains(&&**id)));
    // Si en `postgres://ana:%s@…` no se ve qué contraseña va, ninguna de las que usa ese paso.
    for s in r.steps.iter().chain(&r.finally) {
        for (found, lost) in s.cmd.iter().map(|t| hollow(r, t, true)).chain([hollow(r, &s.script, false)]) {
            out.extend(found);
            out.extend(texts.iter().filter(|id| lost && s.uses(id)).map(|id| id.to_string()));
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Las opciones a la vista que le llegan a un programa con ese nombre. `None` si no es un nombre de Maestro ni del paso.
fn carried(r: &Routine, name: &str, marks: bool) -> Option<Vec<String>> {
    let is = |n: &str| n.eq_ignore_ascii_case(name);
    let mut from: Vec<&str> = Vec::new();
    let ports = r.ports.keys().map(|p| format!("puerto.{p}"));
    let mut known = BUILT_IN.iter().map(|b| b.to_string()).chain(ports).any(|n| is(&run::variable(&n)));
    known |= marks && r.known(name);
    for c in r.controls.iter().filter(|c| marks && c.id == name || is(&run::variable(&c.id))) {
        (known, from) = (true, [from, vec![&*c.id]].concat());
    }
    for (_, v) in r.steps.iter().chain(&r.finally).flat_map(|s| &s.env).filter(|(k, _)| is(k)) {
        known = true;
        from.extend(steps::names(v).unwrap_or_default());
    }
    let shown = r.controls.iter().filter(|c| matches!(c.kind, ControlKind::Text | ControlKind::Choice));
    known.then(|| shown.map(|c| c.id.clone()).filter(|id| from.contains(&id.as_str())).collect())
}

/// Mira si lleva una dirección con usuario cuya contraseña se pone después: qué opciones acaban ahí, y si hay algo que no
/// se sabe de dónde sale. Para saberlo hay que conocer todo lo que interviene, no solo una parte.
/// ponytail: sigue las asignaciones que caben en una línea, no el programa entero.
fn hollow(r: &Routine, text: &str, marks: bool) -> (Vec<String>, bool) {
    static HOLE: LazyLock<Regex> = LazyLock::new(|| {
        let user = r#"(?:\$\([^()\n]*\)|\{[^{}\n]*\}|["']\s*\+[^+\n]+\+\s*["']|[^\s/@:"'{])*"#;
        let kinds = [
            r"%s",
            r"%\((\w+)\)s",
            r"\$?\{([^{}\n]*)\}",
            r"\$\(((?:[^()\n]|\((?:[^()\n]|\([^()\n]*\))*\))*)\)",
            r"\$(?:env:)?(\w+)",
            r"[%!](\w+)[%!]",
            r#"["']\s*\+\s*([^\n]+?)\s*\+\s*[a-zA-Z]?["'`]"#,
        ];
        Regex::new(&format!("://{user}:(?:{})@", kinds.join("|"))).expect("regex fija")
    });
    static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Za-z_]\w*").expect("regex fija"));
    static ASIDE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s(?:#|//).*$").expect("regex fija"));
    static STILL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""[^"\n]*"|'[^'\n]*'"#).expect("regex fija"));
    // Las opciones de una orden y lo que se pone si falta, `${X:-demo}`: tampoco.
    static FLAGS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\s--arg\s+\w+|\s--?[A-Za-z][\w-]*|:[-=][\w./]*\}|(?:'\$\w+\s*\|\s*)?@uri\b").expect("regex fija")
    });
    let regex = |re: String| Regex::new(&re).expect("un nombre");
    let (mut found, mut lost) = (Vec::new(), false);
    // De cada palabra, los valores que recibe y si están todos a la vista.
    let mut known: BTreeMap<&str, (Vec<&str>, bool)> = BTreeMap::new();
    for hole in HOLE.captures_iter(text) {
        let (before, mut unsure) = (found.len(), false);
        let put = hole.iter().skip(1).flatten().next().map_or("", |m| m.as_str());
        // Con cada una, si está en un texto sin nada que se sustituya, como el de `sed "s/@/%40/g"`: ahí no trae ningún dato.
        let mut words: Vec<(&str, bool)> = WORD.find_iter(put).map(|m| (m.as_str(), false)).collect();
        let (mut seen, mut at) = (false, 0);
        while let Some(&(word, still)) = words.get(at) {
            at += 1;
            if let Some(ids) = carried(r, word, marks) {
                (seen, found) = (true, [found, ids].concat());
                continue;
            }
            if still {
                continue;
            }
            // Solo si todas las veces que recibe un valor están a la vista: ni un `read`, ni el argumento de una función.
            let (values, hidden) = known.entry(word).or_insert_with(|| {
                let lit = r#""[^"\n]*"|'[^'\n]*'"#;
                let set = regex(format!(
                    r"(?im)(?:^|;)[ \t]*(?:(?:const|let|var|export|local)[ \t]+)?\$?{word}[ \t]*(?::[ \t]*\w+[ \t]*)?=\s*((?:{lit}|[^=\s])(?:{lit}|[^\n;])*)"
                ));
                let values: Vec<&str> = set.captures_iter(text).filter_map(|c| c.get(1)).map(|m| m.as_str()).collect();
                if values.is_empty() {
                    return (values, !FUNCTIONS.iter().chain(&COMMANDS).any(|f| f.eq_ignore_ascii_case(word)));
                }
                let all = regex(format!(r"(?i)\b{word}\s*(?::\s*\w+\s*)?[^\w\s=!<>.,;:)\]}}]?=[^=]"));
                let other = regex(format!(
                    r"(?im)\b(?:read|def|function|for|foreach|param|lambda)\b[^\n;]*\b{word}\b|\b{word}\b[^\n=]*\)\s*=>"
                ));
                // `conectar(clave=clave)` no le da otro valor.
                let same = regex(format!(r"[(,]\s*{word}\s*=\s*{word}\s*[,)]"));
                let shown = values.len() + same.find_iter(text).count() == all.find_iter(text).count();
                (values, !shown || other.is_match(text))
            });
            unsure |= *hidden;
            for value in values.iter() {
                let value = &value[..ASIDE.find(value).map_or(value.len(), |m| m.start())];
                // Ni lo que hay entre dos textos, como `" | orden "`.
                let texts =
                    STILL.find_iter(value).filter(|m| !m.as_str().contains(['$', '`', '{', '}', '|', '&', '(']));
                let still: Vec<_> = texts.chain(FLAGS.find_iter(value)).map(|m| m.range()).collect();
                for m in WORD.find_iter(value) {
                    let word = (m.as_str(), still.iter().any(|r| r.contains(&m.start())));
                    if !words.contains(&word) {
                        words.push(word);
                    }
                }
            }
        }
        // Lo que sí se conoce ahí puede ser solo a quién o dónde se le pide.
        if unsure || !seen {
            lost = true;
            found.truncate(before);
        }
    }
    (found, lost)
}

fn pack(r: Routine, memory: Option<Memory>, keep: &[usize]) -> Result<Export, String> {
    static ODD: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\{\{|\}\}|\{([0-9_][a-z0-9_.]*)\}").expect("regex fija"));
    let backup = memory.is_some();
    let r = r.lean();
    let memory = memory.map(|mut m| {
        m.trusted.clear();
        m.keep_only(&r);
        m
    });
    let mut doc = document(&r, memory.as_ref());
    // `{9abc}` sin una opción que se llame así es un texto, y se escribe de forma que nadie lo tome por un marcador.
    walk(&mut doc, &mut |at, text| {
        let put = |m: &regex::Captures| match m.get(1) {
            Some(name) if !r.known(name.as_str()) => format!("{{{}}}", &m[0]),
            _ => m[0].to_string(),
        };
        (at.spot == Spot::Marks).then(|| ODD.replace_all(text, put).into_owned())
    });
    let [fed, unsure] = feeds(&r, &doc);
    // De una opción se quitan todos sus valores o ninguno, así que basta con que uno sea sin duda una credencial.
    let mut certain: Vec<String> = Vec::new();
    walk(&mut doc, &mut |at, text| {
        certain.extend(at.typed_in.clone().filter(|_| KNOWN.is_match(text)));
        None
    });
    let mut taken: Vec<Taken> = Vec::new();
    let mut index: BTreeMap<String, usize> = BTreeMap::new();
    // Lo que había de verdad en lo que no se enseña, para ver si se repite en otro sitio. Y las opciones de texto que
    // resultaron ser una contraseña.
    let (mut private, mut hidden) = (Vec::<(usize, String)>::new(), Vec::<String>::new());
    // Los nombres ya dados y por qué número va cada uno: buscarlo desde el dos cada vez no acabaría con miles iguales.
    let (mut used, mut turn) = (BTreeSet::<String>::new(), BTreeMap::<String, usize>::new());
    let (mut stays, mut conditions) = (Vec::<String>::new(), Vec::<String>::new());
    walk(&mut doc, &mut |at, text| {
        let mut hits = scan(text, at.spot, &at.name);
        if let Some(id) = at.typed_in.as_ref().or(at.asks.as_ref()).filter(|id| fed.contains(id)) {
            // Todo su valor es la contraseña, no solo lo que se le parezca.
            let sure = KNOWN.is_match(text);
            let name = r.controls.iter().find(|c| c.id == *id).map(|c| c.label.clone()).unwrap_or_default();
            let parts = typed(text, From::Nowhere).into_iter();
            hits.retain(|h| matches!(h.what, What::Gap(..)));
            hits.extend(parts.map(|at| Hit { at, what: What::Secret { sure, name: name.clone() } }));
            hits.sort_by_key(|h| h.at.start);
        }
        if at.typed_in.as_ref().is_some_and(|id| certain.contains(id)) {
            for h in &mut hits {
                if let What::Secret { sure, .. } = &mut h.what {
                    *sure = true;
                }
            }
        }
        let of = |f: fn(&What) -> bool| hits.iter().any(|h| f(&h.what));
        let known = of(|w| matches!(w, What::Gap(..) | What::Secret { .. }));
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
                What::Secret { sure, name } => {
                    // De una opción, todos sus valores o ninguno: los que tiene y los que se recuerdan.
                    let key =
                        at.typed_in.as_ref().map_or_else(|| format!("secreto {was}"), |id| format!("opción {id}"));
                    (key, Gap::Secret, name.clone(), !sure)
                }
            };
            let n = *index.entry(key).or_insert_with(|| {
                // Un nombre sale de lo que hay alrededor. Pase lo que pase, nunca puede llevar una contraseña ya quitada.
                let leaks = |w: &str| {
                    if w.chars().count() < 3 {
                        name == *w
                    } else {
                        // También si es solo un trozo, con la letra de su opción pegada o sin ella.
                        name.contains(w) || w.contains(name.trim_start_matches(['p', 'P']))
                    }
                };
                let name = if kind == Gap::Secret && (leaks(was) || private.iter().any(|(_, w)| leaks(w))) {
                    "contraseña".to_string()
                } else {
                    name.clone()
                };
                let mut name: String = name.chars().filter(|c| !"{}\n\r".contains(*c)).take(60).collect();
                if name.trim().is_empty() {
                    name = "dato".into();
                }
                let base = name.clone();
                let turn = turn.entry(base.clone()).or_insert(1);
                while !used.insert(name.clone()) {
                    *turn += 1;
                    name = format!("{base} {turn}");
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
            t.by_hand |= t.kind == Gap::Secret && matches!(at.spot, Spot::Script(_));
            if let Some(id) = at.asks.as_ref().filter(|_| t.kind == Gap::Secret && !t.kept) {
                let name = r.controls.iter().find(|c| c.id == *id).map_or(id, |c| &c.label);
                conditions.push(format!("Un paso solo se hace según cuánto valga «{name}», y ese valor se quita: hasta que alguien elija otra condición en el editor, la rutina no se podrá ejecutar. {}.", at.said));
            }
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
    let mut notes = conditions;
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
    for c in r.controls.iter().filter(|c| c.kind == ControlKind::Text && !c.default.is_empty()) {
        if unsure.contains(&c.id) && !hidden.contains(&c.id) {
            notes.push(format!(
                "«{}» se usa donde va una contraseña, y su valor se queda en el archivo. Si lo es, cámbiala a contraseña.",
                c.label
            ));
        }
    }
    for c in r.controls.iter().filter(|c| c.kind == ControlKind::Choice) {
        let why = if SECRET_NAME.is_match(&c.id) || SECRET_NAME.is_match(&c.label) {
            "se llama como una contraseña"
        } else if fed.contains(&c.id) {
            "se usa como contraseña"
        } else {
            continue;
        };
        notes.push(format!(
            "«{}» {why}, y lo que se puede elegir en ella se queda en el archivo. Si lo es, cámbiala a contraseña.",
            c.label
        ));
    }
    for (i, was) in private.iter().filter(|(_, was)| was.chars().count() > 3) {
        let mut places: Vec<String> = Vec::new();
        // Suelto, no dentro de otra palabra.
        let edge = |c: Option<char>| !c.is_some_and(char::is_alphanumeric);
        walk(&mut doc, &mut |at, text| {
            let again = text
                .match_indices(was.as_str())
                .any(|(i, w)| edge(text[..i].chars().next_back()) && edge(text[i + w.len()..].chars().next()));
            if again && !places.contains(&at.said) {
                places.push(at.said.clone());
            }
            None
        });
        if !places.is_empty() {
            let (name, places) = (&taken[*i].name, places.join("; "));
            notes.push(format!("Quité «{name}», pero lo mismo sigue escrito en otro sitio: {places}. Repásalo."));
        }
    }
    // En un programa una contraseña se puede escribir de mil maneras. Que nadie piense que se vieron todas.
    let mut seen: Vec<String> = Vec::new();
    walk(&mut doc, &mut |at, text| {
        let order = match &*at.name {
            ORDERED => at.spot == Spot::Marks,
            _ => matches!(at.spot, Spot::Script(_)) || at.spot == Spot::Marks && ORDER.is_match(text),
        };
        let named =
            || NAMES.find_iter(text).any(|m| SECRET_NAME.is_match(m.as_str()) && !NOT_SECRET.is_match(m.as_str()));
        let keyed = || {
            KEYED.is_match(text) && KEYED_BY.is_match(text)
                || FETCH.is_match(text) && FETCH_BY.is_match(text)
                || GIVEN.is_match(text)
        };
        let open = match at.spot {
            Spot::Marks => hollow(&r, text, true) != (Vec::new(), false),
            Spot::Script(_) => hollow(&r, text, false) != (Vec::new(), false),
            _ => false,
        };
        if (open || at.hinted || order && (named() || keyed())) && !seen.contains(&at.said) {
            seen.push(at.said.clone());
        }
        None
    });
    if !seen.is_empty() {
        notes.push(format!(
            "Aquí se usan contraseñas. Quité las que reconocí, pero dale un vistazo: {}.",
            seen.join("; ")
        ));
    }
    let (mut r, mut memory) = read(doc)?;
    // Una contraseña no llega sola a los programas, como el resto de las opciones.
    for id in &hidden {
        let var = run::variable(id);
        if r.steps.iter().chain(&r.finally).any(|s| s.reads(id)) {
            notes.push(format!("«{id}» pasará a ser una contraseña, y esas no llegan solas a los programas. Donde uno lee {var}, añade a ese paso la variable {var} con el valor {{{id}}}."));
        }
    }
    for c in r.controls.iter_mut().filter(|c| hidden.contains(&c.id)) {
        (c.kind, c.default) = (ControlKind::Secret, String::new());
    }
    if let Some(m) = &mut memory {
        m.keep_only(&r);
    }
    let r = vaulted(r)?;
    r.check()?;
    if let Err(e) = r.clashes() {
        notes.push(format!("Quien la reciba tendrá que corregirla antes de guardarla. {e}"));
    }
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
            // Así siempre es un marcador, y nunca un texto entre llaves.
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
    /// Su descripción y la carpeta donde trabaja: con varias que se llaman igual, lo que las distingue.
    pub about: String,
    pub place: String,
    /// No cambia nada que importe.
    pub same: bool,
}

/// Una rutina que se está revisando. Nada de esto se ha guardado ni ejecutado.
#[derive(Debug, Serialize)]
pub struct Arrival {
    pub routine: Routine,
    /// Si es un respaldo, lo que se recordaba de ella.
    pub memory: Option<Memory>,
    pub needs: Vec<Need>,
    /// La que es igual o, si no hay, todas las que se llaman como ella: cuál se reemplaza lo decide la persona.
    pub twins: Vec<Twin>,
    /// Cómo se llamará si se guarda como otra más.
    pub free: String,
    /// Programas que usa y no están en este equipo.
    pub missing: Vec<String>,
    pub notes: Vec<String>,
    /// Por qué no se puede guardar tal como está.
    pub problem: Option<String>,
}

/// Mira una rutina que llegó como texto.
pub fn arrive(text: &str) -> Result<Arrival, String> {
    let (mut r, memory) = open(unwrap(text))?;
    let mut notes: Vec<String> = written(unwrap(text))
        .iter()
        .map(|name| {
            format!("Traía escrita la contraseña «{name}» y la quité. Se pide aparte y se guarda en el almacén de tu sistema. Si era de verdad, cámbiala: estaba a la vista en el archivo.")
        })
        .chain(odd(unwrap(text)))
        .chain(unsaid(unwrap(text)))
        .collect();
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
    // Caracteres que no se ven y cambian el orden de lo que se lee: así se disfraza una orden.
    let odd =
        |c: char| matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}');
    walk(&mut document(&r, None), &mut |at, text| {
        if text.contains(odd) {
            notes.push(format!("Lleva caracteres invisibles que pueden disfrazar lo que hace. {}.", at.said));
        }
        None
    });
    let mine: Vec<Routine> = all().into_iter().filter_map(|s| s.routine).collect();
    let (twins, free) = (twins(&r, &mine), free(&r.name, &mine));
    Ok(Arrival { twins, free, ..look(r, memory, notes) })
}

/// Mira qué le falta a una que ya está guardada.
pub fn adapt(id: &str) -> Result<Arrival, String> {
    Ok(look(get(id)?, Some(memory(id)), Vec::new()))
}

/// Rellena lo que le faltaba a una guardada, también en lo que se recuerda de ella.
pub fn adapted(id: &str, answers: &BTreeMap<String, String>) -> Result<(), String> {
    let old = memory(id);
    let (r, new) = settle(get(id)?, Some(old.clone()), answers)?;
    save(r)?;
    // Los permisos son de esta misma rutina en este equipo: siguen valiendo.
    super::remember(id, |m| *m = Memory { trusted: old.trusted, ..new.unwrap_or_default() }).map(drop)
}

fn look(r: Routine, memory: Option<Memory>, notes: Vec<String>) -> Arrival {
    let mut missing: Vec<String> = Vec::new();
    for name in r.steps.iter().chain(&r.finally).filter_map(|s| steps::needs(s.cmd.first()?)) {
        if steps::locate(name, None).is_none() && !missing.iter().any(|m| m == name) {
            missing.push(name.into());
        }
    }
    let problem = r.check().and_then(|()| r.clashes()).err();
    let (needs, twins, free) = (needs(&r, memory.as_ref()), Vec::new(), String::new());
    Arrival { routine: r, memory, needs, twins, free, missing, notes, problem }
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
        for h in scan(text, at.spot, at.order()) {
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
    let before = memory.map(|m| m.last.values).unwrap_or_default();
    let mut wrong = None;
    walk(&mut doc, &mut |at, text| {
        Some(rewrite(text, &scan(text, at.spot, at.order()), |h, was| {
            let v = answers.get(&key(at, h, was)?)?;
            Some(match at.spot {
                Spot::Marks => v.replace('{', "{{").replace('}', "}}"),
                Spot::Script(_) => {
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
    let (mut r, mut memory) = read(doc)?;
    r.id = id;
    for c in &mut r.controls {
        let Some(v) = answers.get(&format!("@{}", c.id)) else { continue };
        // Una opción que llegó sin valor no tiene nada que reemplazar.
        if c.default.is_empty() {
            c.default = v.clone();
        }
        // Y lo último elegido manda sobre el valor inicial: si no, lo contestado no serviría de nada.
        if let Some(last) = memory.as_mut().and_then(|m| m.last.values.get_mut(&c.id))
            && before.get(&c.id) == Some(&*last)
        {
            *last = v.clone();
        }
    }
    let r = r.lean();
    Ok((r, memory))
}

/// La que ya tienes con el mismo contenido o, si no hay ninguna, todas las que se llaman igual.
fn twins(r: &Routine, mine: &[Routine]) -> Vec<Twin> {
    // Se compara sin lo de cada equipo: una tuya que compartiste y vuelve sigue siendo la misma.
    let bare = |r: &Routine| {
        let packed = pack(Routine { id: String::new(), ..r.clone() }, None, &[]);
        packed.map(|e| e.text).unwrap_or_else(|_| text(r))
    };
    let one = |m: &Routine, same| Twin {
        id: m.id.clone(),
        name: m.name.clone(),
        about: m.about.clone(),
        place: m.repo.as_ref().or(m.folder.as_ref()).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
        same,
    };
    let (whole, ours) = (text(r), bare(r));
    let like = |m: &&Routine| plain(m.name.trim()) == plain(r.name.trim());
    // Entre varias iguales, mejor la que además se llama así.
    let same = |same: &dyn Fn(&Routine) -> bool| {
        mine.iter().filter(like).find(|m| same(m)).or_else(|| mine.iter().find(|m| same(m)))
    };
    let near = |m: &Routine| m.steps.len() == r.steps.len() && m.finally.len() == r.finally.len();
    match same(&|m| text(m) == whole).or_else(|| same(&|m| near(m) && bare(m) == ours)) {
        Some(m) => vec![one(m, true)],
        None => mine.iter().filter(like).map(|m| one(m, false)).collect(),
    }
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
    receive_renamed(r, memory, answers, replace, &BTreeMap::new())
}

/// Como `receive`, si antes de guardarla alguna opción cambió de identificador en el editor.
pub fn receive_renamed(
    r: Routine,
    memory: Option<Memory>,
    answers: &BTreeMap<String, String>,
    replace: Option<&str>,
    renamed: &BTreeMap<String, String>,
) -> Result<String, String> {
    let now = |mut m: Memory| {
        m.rename(renamed);
        m
    };
    let (mut r, memory) = settle(r, memory.map(now), answers)?;
    // Ni el identificador ni los permisos llegan de fuera, los mande quien los mande.
    r.id.clear();
    let memory = memory.map(|m| Memory { trusted: Vec::new(), ..m });
    r.check()?;
    r.clashes()?;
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
            let old = parse(&fs::read_to_string(&path).unwrap_or_default());
            // Los nombres de antes son los de la que llega. En la mía, uno que no tenía no es de ninguna opción.
            let had = |was: &String| old.as_ref().is_ok_and(|o| o.controls.iter().any(|c| c.id == *was));
            let renamed: BTreeMap<String, String> =
                renamed.iter().filter(|(was, _)| had(was)).map(|(was, now)| (was.clone(), now.clone())).collect();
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
            let mut new = memory.unwrap_or_else(|| {
                let mut m = Memory { trusted: Vec::new(), ..super::memory(id) };
                m.rename(&renamed);
                m
            });
            // Lo que se recuerda de la anterior puede ser de una opción que en la nueva es una contraseña.
            new.keep_only(&r);
            // Y lo que quedó en su historial, también.
            let hidden = old.map(|o| super::veiled(&o, &r, &renamed)).unwrap_or_default();
            if !hidden.is_empty() {
                run::revise(id, &BTreeMap::new(), &hidden)?;
            }
            swap(id, &path, &r, &as_text(&new)?)?;
            if !renamed.is_empty() {
                let _ = run::revise(id, &renamed, &BTreeSet::new());
            }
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
    super::keep_unread(id)?;
    store::write(&aside("previa"), &old)
        .and_then(|()| store::write(&aside("nueva"), &text(r)))
        .inspect_err(|_| clear())?;
    // Un cambio en lo que se recuerda no puede colarse a mitad, con los permisos de la anterior.
    let _turn = REMEMBERING.lock().unwrap_or_else(PoisonError::into_inner);
    let memory = store::read(&remembered);
    // También las que quedaran con el nombre de una opción de la nueva.
    let mut ids = super::credentials(path);
    ids.extend(r.secret_ids());
    ids.sort();
    ids.dedup();
    if let Err(e) = trash::delete(path) {
        // Por si protestó después de moverla.
        if !path.exists() && fs::rename(store::home().join(aside("previa")), path).is_err() {
            let _ = fs::remove_file(store::home().join(aside("nueva")));
            return Err(format!(
                "La Papelera falló a mitad y no pude devolver la anterior a su sitio. Está en {}: {e}",
                aside("previa")
            ));
        }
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
/// Se escribe en una terminal, y ahí un carácter de control de un archivo ajeno podría borrar o tapar lo demás.
pub fn validate(text: &str) -> Result<String, String> {
    let plain = |s: String| s.replace(|c: char| c.is_control() && c != '\n', "\u{fffd}");
    checked(text).map(plain).map_err(plain)
}

fn checked(text: &str) -> Result<String, String> {
    let a = arrive(text)?;
    if let Some(e) = a.problem {
        return Err(e);
    }
    if let [name, ..] = &written(unwrap(text))[..] {
        return Err(format!(
            "La contraseña «{name}» está escrita en el archivo. Déjala vacía: cada persona escribe la suya al ejecutar y se guarda en el almacén de su sistema."
        ));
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
    let found = |t: &str, s| paths(t, s, false).into_iter().map(|r| t[r].to_string()).collect::<Vec<_>>();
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
    let script = |t| found(t, Spot::Script(Lang::Other));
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
    let of = |text: &str| arrive(text).unwrap().twins.into_iter().map(|t| (t.id, t.same)).collect::<Vec<_>>();
    assert_eq!((of(base), &*arrive(base).unwrap().free), (vec![("llegada".into(), true)], "Llegada (2)"));
    let changed = base.replace("https://a.b", "https://a.b/c");
    assert_eq!(of(&changed), [("llegada".into(), false)]);
    let two = receive(a.routine.clone(), None, &none, None).unwrap();
    assert_eq!((&*two, &*get(&two).unwrap().name), ("llegada-2", "Llegada (2)"));
    // Con dos que se llaman igual no se elige por nadie: se ofrecen las dos. Si una es la misma, solo esa.
    save(Routine { about: "la segunda".into(), name: "Llegada".into(), ..get(&two).unwrap() }).unwrap();
    let mut both = of(&changed);
    both.sort();
    assert_eq!(both, [("llegada".into(), false), ("llegada-2".into(), false)]);
    assert_eq!(of(base), [("llegada".into(), true)]);
    let about = arrive(&changed).unwrap().twins.into_iter().find(|t| t.id == two).unwrap().about;
    assert_eq!(about, "la segunda");

    // Con un hueco se guarda, pero no se ejecuta; al rellenarlo, sí.
    let gapped = r#"{"name":"Con hueco","repo":"{falta:carpeta:El proyecto de la web}","steps":[{"label":"a","kind":"open","target":"https://a.b"}]}"#;
    let a = arrive(gapped).unwrap();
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
        (sorted(fields::<super::Step>()), listed(&of("paso"))),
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
            "https://ana:demo@example.com/?api_key=r","Authorization: Basic YTpi","{clave}","%MAESTRO_C1%"],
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
            // Es media contraseña: `MIXTA_CLAVE={usuario}-m3`.
            "\"ana\"",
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
        ] {
            assert!(e.text.contains(stays), "respaldo {backup}: falta «{stays}»:\n{}", e.text);
        }
        assert!(e.notes.iter().any(|n| n.contains("MAESTRO_C1")), "{:?}", e.notes);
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
            {"id":"comun","label":"Datos comunes","kind":"folder","default":"C:\\ProgramData\\ClienteX","personal":true},
            {"id":"modo","label":"Modo","kind":"text","default":"rápido"}],
        "steps":[{"label":"Paso","cmd":["programa","{cliente}"]}]}"#,
    )
    .unwrap();
    let e = pack(r.clone(), None, &[]).unwrap();
    assert!(!e.text.contains("UsuarioInventado42") && !e.text.contains("mios/x.db"), "{}", e.text);
    assert!(!e.text.contains("ClienteX"), "{}", e.text);
    assert!(e.text.contains("rápido") && e.taken.len() == 3 && e.notes.is_empty(), "{e:#?}");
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

/// Cada caso: quién lo lee, lo escrito y cómo queda, con `█` en lugar de lo quitado.
#[test]
fn la_contrasena_de_un_argumento_corto_tambien_sale() {
    for cmd in [
        r#"["curl","-u","ana:zeta9","x"]"#,
        r#"["curl","--user=ana:zeta9","x"]"#,
        r#"["curl","-uana:zeta9","x"]"#,
        r#"["mysql","-u","root","-pzeta9","bd"]"#,
        r#"["sshpass","-p","zeta9","ssh"]"#,
        r#"["docker","login","-u","ana","-p","zeta9"]"#,
        r#"["7z","a","-pzeta9","x.7z"]"#,
        r#"["sshpass","-v","-p","zeta9","ssh","h"]"#,
        r#"["sshpass","-P","Clave:","-p","zeta9","ssh","-p","2222","h"]"#,
        r#"["x","-pfxPassword","zeta9","y"]"#,
        r#"["x","-personal-access-token","zeta9","y"]"#,
        r#"["sqlcmd","-S","h","-P","zeta9"]"#,
        r#"["unzip","-Pzeta9","x.zip"]"#,
        r#"["redis-cli","-a","zeta9","ping"]"#,
        r#"["plink","-pw","zeta9","h"]"#,
        r#"["docker","exec","bd","mysql","-uroot","-pzeta9"]"#,
        r#"["cmd","/c","curl","-u","ana:zeta9","x"]"#,
        r#"["prog","Server=h;User=sa;Password=ab|c zeta9;"]"#,
        r#"["prog","--conn=Server=h;Password=a&zeta9"]"#,
    ] {
        let r = parse(&format!(r#"{{"name":"x","steps":[{{"label":"a","cmd":{cmd}}}]}}"#)).unwrap();
        for memory in [None, Some(Memory::default())] {
            let e = pack(r.clone(), memory, &[]).unwrap();
            assert!(!e.text.contains("zeta9") && e.taken.len() == 1, "{}", e.text);
        }
    }
    for cmd in [
        r#"["docker","run","-p","8080:80","img"]"#,
        r#"["gh","auth","login","-p","ssh"]"#,
        r#"["sshpass","-e","ssh","-p","2222","h"]"#,
        r#"["mysql",":","€:","-p",""]"#,
        r#"["docker","run","--name","mysql","-p3306:3306","img"]"#,
    ] {
        let r = parse(&format!(r#"{{"name":"x","steps":[{{"label":"a","cmd":{cmd}}}]}}"#)).unwrap();
        assert!(pack(r, None, &[]).unwrap().taken.is_empty(), "{cmd}");
    }
    // El valor no puede acabar siendo el nombre de otra opción, ni lo que sigue tomarse por una contraseña.
    for value in ["9981", "ZETA-9", "Zeta9", "$X"] {
        for cmd in [r#""docker","run","-e","DB_PASSWORD=VALOR","postgres""#, r#""env","API_KEY=VALOR","postgres""#] {
            let r = r#"{"name":"x","steps":[{"label":"a","cmd":[CMD]}]}"#.replace("CMD", &cmd.replace("VALOR", value));
            for memory in [None, Some(Memory::default())] {
                let e = pack(parse(&r).unwrap(), memory, &[]).unwrap();
                assert!(e.text.contains("\"postgres\"") && !e.text.contains(value), "{}", e.text);
                assert!(e.taken.iter().all(|t| !t.name.contains(value)), "{:?}", e.taken);
            }
        }
    }
    // Una contraseña que se llama como una contraseña.
    for value in ["MiClave2024", "CLAVE2024", "password1", "ptoken-9", "zeta9"] {
        for step in [
            r#""cmd":["mysqldump","-uroot","-pVALOR","sigue"]"#,
            r#""cmd":["sshpass","-pVALOR","sigue"]"#,
            r#""cmd":["curl","-uana:VALOR","sigue"]"#,
            r#""cmd":["x","-Password:VALOR","sigue"]"#,
            r#""cmd":["docker","login","-u","ana","-p","VALOR","sigue"]"#,
            r#""cmd":["x","--password","VALOR","sigue"]"#,
            r#""cmd":["setx","DB_PASSWORD","VALOR"],"label":"sigue""#,
            r#""cmd":["bash"],"script":"mysqldump -uroot -pVALOR sigue > x.sql""#,
            r#""cmd":["bash"],"script":"tool --password VALOR sigue""#,
            r#""cmd":["python"],"script":"os.system('mysqldump -uroot -pVALOR sigue')""#,
            r#""cmd":["powershell"],"script":"Conectar -Password:VALOR sigue""#,
            r#""cmd":["python"],"script":"run(['mysqldump', '-uroot', '-pVALOR', 'sigue'])""#,
        ] {
            let label = if step.contains("label") { "" } else { r#""label":"a","# };
            let r = format!(r#"{{"name":"x","steps":[{{{label}{}}}]}}"#, step.replace("VALOR", value));
            for memory in [None, Some(Memory::default())] {
                let e = pack(parse(&r).unwrap(), memory, &[]).unwrap();
                let all = format!("{} {:?} {:?}", e.text, e.taken, e.notes).to_lowercase();
                assert!(all.contains("sigue") && !all.contains(&value.to_lowercase()), "{all}");
            }
        }
    }
    // Lo que no se llega a reconocer en un script, al menos avisa.
    for script in [
        "rar a -hpzeta9 x.rar",
        "f(['mysqldump', '--tables', ['a','b'][0], '-pzeta9'])",
        "g(`curl`, x, `-uana:zeta9`)",
        "a = ['-uroot', '-pzeta9']\\nrun(['mysqldump'] + a)",
        "c = ['docker']\\nc += ['login', '-p', 'zeta9']",
        "s.login('ana', 'zeta9')",
    ] {
        let r = format!(r#"{{"name":"x","steps":[{{"label":"a","cmd":["python"],"script":"{script}"}}]}}"#);
        let e = pack(parse(&r).unwrap(), None, &[]).unwrap();
        assert!(!e.text.contains("zeta9") || e.notes.iter().any(|n| n.contains("dale un vistazo")), "{script}");
    }
    // Una lista de opciones larga.
    let long = format!("run(['mysqldump', {}'-pzeta9', 'bd'])", "'--skip-lock-tables', ".repeat(11));
    let r = format!(r#"{{"name":"x","steps":[{{"label":"a","cmd":["python"],"script":"{long}"}}]}}"#);
    assert!(!pack(parse(&r).unwrap(), None, &[]).unwrap().text.contains("zeta9"));
    // Lo que no se reconoce sigue en su sitio, pero no se repite como nombre de otra cosa.
    for step in [
        r#""cmd":["python"],"script":"connect('h', 'root', 'mypassword', 'bd')""#,
        r#""cmd":["node"],"script":"spawn('x', [`-hpmypassword`, `bd`])""#,
        r#""cmd":["rar","a","-hpmypassword","x.rar"]"#,
        r#""cmd":["x","ana:mypassword:1000"]"#,
        r#""cmd":["python"],"script":"cifrar('mypassword') == 'abcdef'""#,
    ] {
        let r = format!(r#"{{"name":"x","steps":[{{"label":"a",{step}}}]}}"#);
        let e = pack(parse(&r).unwrap(), None, &[]).unwrap();
        assert_eq!(e.text.matches("mypassword").count(), 1, "{}", e.text);
        assert!(!format!("{:?} {:?}", e.taken, e.notes).contains("mypassword"), "{:?} {:?}", e.taken, e.notes);
    }
    // Una orden entera en un argumento avisa igual que un script.
    for shell in [r#""bash","-c""#, r#""cmd","/c""#, r#""ssh","equipo""#] {
        let r = r#"{"name":"x","steps":[{"label":"a","cmd":[SHELL,"echo hola | docker login --password-stdin"]}]}"#;
        let e = pack(parse(&r.replace("SHELL", shell)).unwrap(), None, &[]).unwrap();
        assert!(e.notes.iter().any(|n| n.contains("dale un vistazo")), "{:?}", e.notes);
    }
}

#[test]
fn unas_comillas_dentro_de_una_orden_no_cortan_el_valor() {
    let (sh, ps, py, js) = ("bash", "powershell", "python", "node");
    // Lo que viene de otro sitio se queda como está: si se cortara, el paso volvería roto hasta en un respaldo.
    for (program, text) in [
        (sh, r#"curl -H "Authorization: Bearer $(gh auth token --user "$QUIEN")" x"#),
        (sh, r#"curl -H "Authorization: Basic $(echo -n "ana:$PASE" | base64)" x"#),
        (sh, r#"curl -H "Authorization: Basic $(printf '%s:%s' ana "$PASE" | base64 -w0)" x"#),
        (sh, r#"curl "https://casa/api?token=$(cat "$HOME/.token")" -H "X-Api-Key: $(jq -r ".clave" c.json)""#),
        (sh, r#"PASSWORD="${CLAVE:-"$OTRA"}" TOKEN="$(gh auth token --user "$QUIEN")" ./subir"#),
        (sh, r#"mysql -p"$(cat "$HOME/.mysql")" bd; curl -u "ana:$(cat "$HOME/clave")" x"#),
        (sh, r#"sshpass -p "$(pass show "casa/ana")" ssh a; docker login -u ana --password "$(cat "$F")""#),
        (sh, r#"curl -d "{\"token\": \"$(cat "$F")\"}" x"#),
        (ps, r#"$h = @{ Authorization = "Bearer $(Get-Content "$HOME\token.txt")" }"#),
        (ps, r#"$env:PGPASSWORD = "$(Get-Secret -Name "bd-$env:QUIEN")""#),
        (py, r#"h = {"Authorization": f"Bearer {os.environ["DATO"]}"}"#),
        (py, r#"ver(f"https://casa/api?token={limpiar(os.environ['DATO'])}")"#),
        (js, r#"const h = { Authorization: `Bearer ${leer("token")}` }"#),
        (js, r#"const h = { Authorization: `Basic ${Buffer.from(`ana:${leer("clave")}`).toString("base64")}` }"#),
        (js, r#"fetch(`https://casa/api?token=${leer("token")}&x=1`)"#),
    ] {
        let s = super::Step { label: "P".into(), cmd: vec![program.into()], script: text.into(), ..Default::default() };
        let id = super::save(Routine { name: "Con comillas".into(), steps: vec![s], ..Routine::default() }).unwrap();
        let e = export(&id, true, &[]).unwrap();
        let doc: Value = serde_json::from_str(&e.text).unwrap();
        assert_eq!(doc["steps"][0]["script"], *text, "{:#?}", e.taken);
    }
    // Y la que está escrita dentro, sale, sin llevarse lo de alrededor.
    let clean = |text: &str, l| rewrite(text, &scan(text, Spot::Script(l), ""), |_, _| Some("█".into()));
    let (sh, ps, code) = (Lang::Shell, Lang::Other, Lang::Code);
    for (lang, text, want) in [
        (sh, r#"PASSWORD="${X:-"demo"}""#, r#"PASSWORD="${X:-█}""#),
        (sh, r#"mysql -p"${X:-"demo"}" bd"#, r#"mysql -p"${X:-█}" bd"#),
        (sh, r#"TOKEN="$(cat "$F")demo""#, r#"TOKEN="$(cat "$F")█""#),
        (sh, r#"TOKEN="$(cat "$F" || echo "demo")""#, r#"TOKEN="$(cat "$F" || echo "█")""#),
        (sh, r#"TOKEN="$(entrar --password "demo" --a "b c")""#, r#"TOKEN="$(entrar --password "█" --a "b c")""#),
        (sh, r#"curl -d "{\"token\": \"demo\"}" x"#, r#"curl -d "{\"token\": \"█\"}" x"#),
        (sh, "x=$(echo -n 'ana:demo' | base64)", "x=$(echo -n 'ana:█' | base64)"),
        (sh, "TOKEN=$(echo ZGVtbw== | base64 -d) ./subir", "TOKEN=$(echo █ | base64 -d) ./subir"),
        (sh, "x=$(printf '%s:%s' ana demo | base64)", "x=$(printf '%s:%s' ana █ | base64)"),
        (
            sh,
            r#"echo "demo" | docker login -u ana --password-stdin"#,
            r#"echo "█" | docker login -u ana --password-stdin"#,
        ),
        (sh, "cat clave.txt | docker login --password-stdin", "cat clave.txt | docker login --password-stdin"),
        (sh, "aws configure set aws_secret_access_key demo", "aws configure set aws_secret_access_key █"),
        (sh, "npm config set //casa/:_authToken demo", "npm config set //casa/:_authToken █"),
        (sh, r#"gh secret set CLAVE_BD -b "demo" -R a/b"#, r#"gh secret set CLAVE_BD -b "█" -R a/b"#),
        (ps, r#""demo" | docker login --password-stdin"#, r#""█" | docker login --password-stdin"#),
        (sh, r#"PASSWORD='a$(b' ; echo "$(date)""#, r#"PASSWORD='█' ; echo "$(date)""#),
        (ps, r#"$b = [Text.Encoding]::ASCII.GetBytes("ana:demo")"#, r#"$b = [Text.Encoding]::ASCII.GetBytes("ana:█")"#),
        (
            code,
            r#"h = {"Authorization": f"Bearer {os.getenv("X", "demo")}"}"#,
            r#"h = {"Authorization": f"Bearer {os.getenv("X", "█")}"}"#,
        ),
        (
            code,
            r#"h = {"Authorization": "Basic " + b64encode(b"ana:demo")}"#,
            r#"h = {"Authorization": "Basic " + b64encode(b"ana:█")}"#,
        ),
        (
            code,
            r#"h = { Authorization: `Bearer ${env.X || "demo"}` }"#,
            r#"h = { Authorization: `Bearer ${env.X || "█"}` }"#,
        ),
        (
            code,
            r#"h = { Authorization: `Basic ${btoa("ana:demo")}` }"#,
            r#"h = { Authorization: `Basic ${btoa("ana:█")}` }"#,
        ),
        // Una llave suelta es una letra más de la contraseña.
        (code, r#"h = { a: "Bearer Mi{Clave99", b: "x", c: "}" }"#, r#"h = { a: "Bearer █", b: "x", c: "}" }"#),
    ] {
        assert_eq!(clean(text, lang), want);
    }
}

#[test]
fn una_contrasena_sale_se_escriba_como_se_escriba() {
    let clean = |text: &str, spot| rewrite(text, &scan(text, spot, ""), |_, _| Some("█".into()));
    let mut wrong = Vec::new();
    let (sh, py, js) = (Spot::Script(Lang::Shell), Spot::Script(Lang::Code), Spot::Script(Lang::Code));
    let (other, arg) = (Spot::Script(Lang::Other), Spot::Marks);
    for (spot, text, want) in [
        // Argumentos.
        (arg, "DB_PASS=demo", "DB_PASS=█"),
        (arg, "DB_PASSWORD=$ecreto", "DB_PASSWORD=█"),
        (arg, "DB_PASSWORD=mi clave larga", "DB_PASSWORD=█"),
        (arg, "DB_PASSWORD=ab&cd,ef", "DB_PASSWORD=█"),
        (arg, "--env=DB_PASS=a b", "--env=DB_PASS=█"),
        (arg, "auth.pass=demo", "auth.pass=█"),
        (arg, "replicas=1,auth.pass=demo", "replicas=1,auth.pass=█"),
        (arg, "--token={clave}", "--token={clave}"),
        (arg, "CLIENT_SECRET={3F25-0C33}", "CLIENT_SECRET=█"),
        (arg, "postgres://{usuario}:demo@localhost/db", "postgres://{usuario}:█@localhost/db"),
        (arg, "postgres://ana:$ecreto@localhost/db", "postgres://ana:█@localhost/db"),
        (arg, "postgres://ana:{clave}@localhost/db", "postgres://ana:{clave}@localhost/db"),
        (arg, "Authorization: ApiKey k3y", "Authorization: ApiKey █"),
        (arg, "Authorization: Raro k3y", "Authorization: █"),
        (arg, "X-Api-Key: k3y", "X-Api-Key: █"),
        (arg, "http://token:80/x", "http://token:80/x"),
        (arg, r#"{"password": "a b", "pin_token": 1234}"#, r#"{"password": "█", "pin_token": █}"#),
        // Una consola.
        (sh, "mysqldump -u root --password=demo bd", "mysqldump -u root --password=█ bd"),
        (sh, "docker run -e DB_PASSWORD=demo img", "docker run -e DB_PASSWORD=█ img"),
        (sh, "curl --token demo x", "curl --token █ x"),
        (sh, "curl -u ana:demo https://x", "curl -u ana:█ https://x"),
        (sh, "tool --password \"de mo\" x", "tool --password \"█\" x"),
        (sh, "cd x && DB_PASSWORD=demo run", "cd x && DB_PASSWORD=█ run"),
        (sh, "db_password=demo", "db_password=█"),
        (sh, "export DB_PASS=demo", "export DB_PASS=█"),
        (sh, "DB_PASSWORD=ab,cd{ef x", "DB_PASSWORD=█ x"),
        (sh, "PASSWORD='$ecreto'", "PASSWORD='█'"),
        (sh, "PASSWORD=\"${OTRA:-demo}\"", "PASSWORD=\"${OTRA:-█}\""),
        (sh, "echo ${API_TOKEN:-demo}", "echo ${API_TOKEN:-█}"),
        (sh, "curl -H \"Authorization: ApiKey k3y\" x", "curl -H \"Authorization: ApiKey █\" x"),
        (sh, "curl -d '{\"password\":\"demo\"}' x", "curl -d '{\"password\":\"█\"}' x"),
        (sh, "set DB_PASSWORD=mi clave larga", "set DB_PASSWORD=█"),
        (sh, "psql postgres://${U}:demo@h/db", "psql postgres://${U}:█@h/db"),
        (sh, "docker run -e \"DB_PASSWORD=ab&de;mo\" img", "docker run -e \"DB_PASSWORD=█\" img"),
        (sh, "curl -d \"token=ab&x=1\" u", "curl -d \"token=█&x=1\" u"),
        (sh, "set \"DB_PASSWORD=ab&demo\"", "set \"DB_PASSWORD=█\""),
        (
            sh,
            "cat > .env <<EOF\nDB_PASSWORD=ab&d(e mo\nX=1\nEOF\nrun",
            "cat > .env <<EOF\nDB_PASSWORD=█\nX=1\nEOF\nrun",
        ),
        (sh, "curl \\\n  -u ana:demo x", "curl \\\n  -u ana:█ x"),
        (sh, "curl -uana:demo x", "curl -uana:█ x"),
        (sh, "curl -u \"ana:de mo\" x", "curl -u \"ana:█\" x"),
        (sh, "mysql -u root -pdemo bd", "mysql -u root -p█ bd"),
        (sh, "sshpass -p demo ssh x", "sshpass -p █ ssh x"),
        (sh, "docker login -u ana -p 'de mo'", "docker login -u ana -p '█'"),
        (sh, "TOKEN=$(curl -d '{\"password\":\"demo\"}' u)", "TOKEN=$(curl -d '{\"password\":\"█\"}' u)"),
        (sh, "TOKEN=\"$(curl -H 'X-Api-Key: demo' x)\"", "TOKEN=\"$(curl -H 'X-Api-Key: █' x)\""),
        (sh, "TOKEN=$(vault login --password demo x)", "TOKEN=$(vault login --password █ x)"),
        (sh, "psql \"password=demo host=h user=u\"", "psql \"password=█ host=h user=u\""),
        (js, "const token = `${pedir('clave', 'demo')}`", "const token = `${pedir('clave', '█')}`"),
        (py, "conectar(\n    host, password=\"demo\", port=5)", "conectar(\n    host, password=\"█\", port=5)"),
        (py, "conectar(\n    host, password=\"demo\", db='x')", "conectar(\n    host, password=\"█\", db='x')"),
        (py, "user, clave = usuario, b\"demo\"  # x", "user, clave = usuario, b\"█\"  # x"),
        (sh, "setx DB_PASSWORD demo", "setx DB_PASSWORD █"),
        (sh, "T=\"${API_TOKEN:-${OTRA:-demo}}\"", "T=\"${API_TOKEN:-${OTRA:-█}}\""),
        (sh, "x \"Server=h;User=sa;Password=ab&de mo;Db=1\"", "x \"Server=h;User=sa;Password=█;Db=1\""),
        (sh, "Firmar -pfxPassword zeta9", "Firmar -pfxPassword █"),
        (py, "run(['curl', '-u', 'ana:zeta9', 'h'])", "run(['curl', '-u', 'ana:█', 'h'])"),
        (py, "run(['docker', 'login', '-p', 'zeta9'])", "run(['docker', 'login', '-p', '█'])"),
        (js, "spawn('docker', ['login', '-p', 'zeta9'])", "spawn('docker', ['login', '-p', '█'])"),
        (
            py,
            "cmd = ['mysqldump', '-uroot']\ncmd += ['-pzeta9', 'bd']",
            "cmd = ['mysqldump', '-uroot']\ncmd += ['-p█', 'bd']",
        ),
        (py, "cmd = ['mysqldump']\ncmd += ['bd', '-pzeta9']", "cmd = ['mysqldump']\ncmd += ['bd', '-p█']"),
        (js, "spawn('7z', ['a', '-pzeta9', 'x.7z'])", "spawn('7z', ['a', '-p█', 'x.7z'])"),
        (js, "spawn('mysql', ['bd', '-uroot', '-pzeta9'])", "spawn('mysql', ['bd', '-uroot', '-p█'])"),
        (
            py,
            "run(['curl', '-d', '{\"a\": [1]}', '-u', 'ana:zeta9'])",
            "run(['curl', '-d', '{\"a\": [1]}', '-u', 'ana:█'])",
        ),
        (js, "spawn('curl', ['https://h.com', '-u', 'ana:zeta9'])", "spawn('curl', ['https://h.com', '-u', 'ana:█'])"),
        (sh, "sshpass -P 'Tu clave:' -p zeta9 ssh h", "sshpass -P 'Tu clave:' -p █ ssh h"),
        (py, "run(['mysqldump', '-h', CFG['h'], '-pzeta9', 'bd'])", "run(['mysqldump', '-h', CFG['h'], '-p█', 'bd'])"),
        (sh, "sshpass -v -p zeta9 ssh h", "sshpass -v -p █ ssh h"),
        (sh, "sshpass -p zeta9 ssh -p 2222 h", "sshpass -p █ ssh -p 2222 h"),
        (js, "spawn('mysqldump', ['-uroot', '-pzeta9', 'bd'])", "spawn('mysqldump', ['-uroot', '-p█', 'bd'])"),
        (arg, "jdbc:sqlserver://h;user=sa;password=ab&demo;", "jdbc:sqlserver://h;user=sa;password=█;"),
        (arg, "Server=h;User=a;Password=ab(demo;", "Server=h;User=a;Password=█;"),
        (other, "$p = ConvertTo-SecureString \"demo\" -AsPlainText", "$p = ConvertTo-SecureString \"█\" -AsPlainText"),
        (other, "Conectar -Password:demo", "Conectar -Password:█"),
        (other, "$x = @\"\ndb_password=de&mo\n\"@\n$y = 1", "$x = @\"\ndb_password=█\n\"@\n$y = 1"),
        (py, "x = '''\nDB_PASSWORD=ab&demo\n'''", "x = '''\nDB_PASSWORD=█\n'''"),
        (py, "user, clave = \"ana\", \"demo\"", "user, clave = \"ana\", \"█\""),
        (
            py,
            "p.add_argument('--password', type=str, default='demo')",
            "p.add_argument('--password', type=str, default='█')",
        ),
        (py, "os.environ.get('API_TOKEN', default='demo')", "os.environ.get('API_TOKEN', default='█')"),
        (py, "cfg.set('db', 'password', 'demo')", "cfg.set('db', 'password', '█')"),
        // Programas.
        (other, "$env:DB_PASS = \"demo\"", "$env:DB_PASS = \"█\""),
        (py, "DB_PASS = 'demo'", "DB_PASS = '█'"),
        (py, "clave = b'demo'", "clave = b'█'"),
        (py, "clave = r\"demo\"", "clave = r\"█\""),
        (py, "clave = 1234", "clave = █"),
        (py, "clave = '''una\ndos'''", "clave = '''█'''"),
        (py, "password: str = \"demo\"", "password: str = \"█\""),
        (py, "password = \"$ecreto\"", "password = \"█\""),
        (py, "password = 'ab\\'cd'", "password = '█'"),
        (py, "{'password': 'una frase larga'}", "{'password': '█'}"),
        (py, "if clave == 'demo':", "if clave == '█':"),
        (py, "os.getenv('API_TOKEN', 'demo')", "os.getenv('API_TOKEN', '█')"),
        (py, "requests.get(u, auth=('ana', 'demo'))", "requests.get(u, auth=('ana', '█'))"),
        (py, "requests.get(u, auth=('ana', '$demo9'))", "requests.get(u, auth=('ana', '█'))"),
        (py, "abrir('postgres://ana:$demo9@localhost/bd')", "abrir('postgres://ana:█@localhost/bd')"),
        (py, "run(['mysql', '-p$demo9'])", "run(['mysql', '-p█'])"),
        (js, "h = 'Basic ' + btoa('ana:$demo9')", "h = 'Basic ' + btoa('ana:█')"),
        (py, "run(['setx', 'DB_PASSWORD', 'DEMO_9'])", "run(['setx', 'DB_PASSWORD', '█'])"),
        (py, "run(['setx', '/M', 'DB_PASSWORD', 'demo'])", "run(['setx', '/M', 'DB_PASSWORD', '█'])"),
        (
            py,
            "run(['dotnet', 'user-secrets', 'set', 'DB_PASSWORD', 'demo'])",
            "run(['dotnet', 'user-secrets', 'set', 'DB_PASSWORD', '█'])",
        ),
        (py, "x = ('DB_PASSWORD', 'demo',)", "x = ('DB_PASSWORD', '█',)"),
        (
            js,
            "new Map([\n  [\n    'API_TOKEN',\n    'zeta9f3a',\n  ],\n])",
            "new Map([\n  [\n    'API_TOKEN',\n    '█',\n  ],\n])",
        ),
        (
            other,
            "Start-Process setx -ArgumentList 'DB_PASSWORD','demo'",
            "Start-Process setx -ArgumentList 'DB_PASSWORD','█'",
        ),
        (sh, "cat > v.yml <<EOF\npassword:\n  \"demo\"\nEOF", "cat > v.yml <<EOF\npassword:\n  \"█\"\nEOF"),
        (py, "x = \"\"\"\npassword:\n  'demo'\n\"\"\"", "x = \"\"\"\npassword:\n  '█'\n\"\"\""),
        (sh, "TOKEN=$(echo \"demo\" | base64 || exit 1)", "TOKEN=$(echo \"█\" | base64 || exit 1)"),
        (sh, "TOKEN=$(echo \"demo\" | sha256sum | xargs)", "TOKEN=$(echo \"█\" | sha256sum | xargs)"),
        (py, "run(['x', '--password', 'demo'])", "run(['x', '--password', '█'])"),
        (py, "run('x --password demo y')", "run('x --password █ y')"),
        (py, "f\"postgres://{user}:demo@h/db\"", "f\"postgres://{user}:█@h/db\""),
        (py, "x = '''\ndb_password=demo\n'''", "x = '''\ndb_password=█\n'''"),
        (js, "const token = `demo`", "const token = `█`"),
        (js, "const t = process.env.API_TOKEN ?? 'demo'", "const t = process.env.API_TOKEN ?? '█'"),
        (js, "h = {Authorization: `Bearer abc12`}", "h = {Authorization: `Bearer █`}"),
        (js, "x = `\n  API_TOKEN: demo\n`", "x = `\n  API_TOKEN: █\n`"),
    ] {
        // Cortado por cualquier sitio y con letras de varios bytes, no se rompe.
        for (i, _) in text.char_indices() {
            clean(&format!("{}ñ🔑{}", &text[..i], &text[i..]), spot);
            clean(&text[..i], spot);
        }
        let got = clean(text, spot);
        if got != want {
            wrong.push(format!("{text}\n  queda {got}\n  y no  {want}"));
        }
    }
    // Lo que toma el valor de otro sitio, o no es ninguno, se queda: tocarlo rompería el programa.
    for (spot, text) in [
        (py, "h = {'Authorization': 'Bearer ' + token}"),
        (py, "h = {'Authorization': f'Bearer {token}'}"),
        (py, "h = {'Authorization': token}"),
        (py, "get(f'https://x/?token={token}')"),
        (js, "fetch(`https://x/?key=${cfg.key}`)"),
        (js, "const token = `${uno}`; const o = {token, clave: otra}"),
        (js, "const API_KEY = process.env.API_KEY"),
        (py, "clave = otra\ntoken = leer()\nsecret = None\nmax_tokens = 4096"),
        (py, "print('clave: ' + x + ' fin')\nprint('token:', x)\nprint('Escribe tu clave: ya')"),
        (py, "clave = input('Contraseña: ')\npedir('token', 'Escribe el tuyo')\nopen('token', 'r')"),
        (py, "p.add_argument('--token', '-t', help='x')"),
        (
            sh,
            "TOKEN=$(cat /run/x) run \"$TOKEN\"\nmysql --password=\"$CLAVE\" bd\ncurl -H \"Authorization: Bearer $TOKEN\" x",
        ),
        (sh, ": \"${API_TOKEN:?falta}\" ${API_TOKEN:-}\nif [ -z \"$TOKEN\" ]; then echo \"uso: --token <token>\"; fi"),
        (other, "$token = Get-Clave\n$h = \"Bearer $token\""),
        (js, "x = `\n  TIENDA_TOKEN: \"\\${OTRA:-}\"\n  B_TOKEN: \"\\${OTRA:?}\"\n`"),
        (py, "run(env=dict(os.environ, PGPASSWORD=clave))\nf(SECRET_KEY=config.key)\nPASSWORD=os.environ[\"X\"]"),
        (py, "x = 'password=%s' % p\nh = 'Bearer %s' % token"),
        (js, "const o = {\n  API_TOKEN: process.env.API_TOKEN\n}"),
        (py, "x = ('TOKEN', 'web', 'api')\nrun('mysql -p$CLAVE bd', shell=True)"),
        (py, "x = \"\"\"\nAPI_TOKEN=\n\"\"\""),
        (other, "Conectar -Password $cfg.Password -Token $tokens[0]"),
        (sh, "API_KEY=$(grep KEY \"$(dirname \"$0\")/.env\" | cut -d= -f2)\nTOKEN=`cat x`"),
        (sh, "TOKEN=\"${GITHUB_TOKEN:-$GH_TOKEN}\"\nTOKEN=\"${GH_TOKEN:-$(gh auth token)}\"\necho ${TOKEN:-${OTRA}}"),
        (sh, "set TOKEN=%1\nset \"TOKEN=%~1\""),
        (py, "clave, _, valor = linea.partition('=')\nver(post(RUTA, datos(token=token)), 'texto')"),
        (py, "clave, valor = linea.split('=', 1)\nuser, password = os.environ['DB_USER'], os.environ['DB_PASSWORD']"),
        (py, "user, clave = os.getenv('U'), cfg['clave']\nfor x in ('user', 'password', 'email'): pass"),
        (sh, "ssh h \"TOKEN=$T docker run -e A=b img\"\nssh h <<EOF\nexport TOKEN=$T && run\nEOF"),
        (sh, "mysql -h db -P3306 bd"),
        (sh, "sshpass -e ssh -p 2222 h"),
        (py, "run(['mysqldump', 'bd'])\nrun(['docker', 'run', '-p8080:80', 'web'])"),
        (py, "run(['sshpass', '-e', 'ssh', '-p', '2222', 'h'])"),
        (
            js,
            "spawnSync('docker', ['login', 'h'])\nspawnSync('ssh', ['-p', '2222', 'h'])\nspawnSync('mkdir', ['-p', 'dist'])",
        ),
        (js, "spawnSync('mysqldump', ['bd'])\nspawnSync('cp', ['-pr', 'a', 'b'])"),
        (py, "run(['mkdir', '-p', 'carpeta']); run(['curl', '-u', usuario])"),
        (sh, "ssh h \"X=1; TOKEN=$T docker run -e A=b img\""),
        (arg, "A=1; DB_PASSWORD=$P run && otro"),
        (js, "exec(`TOKEN=${t} run --a=b`)"),
        (py, "f\"--token={t} --user=x\""),
        (js, "const CLAVE = ['auth', 'sesion']; campos({'token', 'nodo'})"),
        (js, "x=`a`,token=t.idx+`b${c}`;y={token:z,otro:`c`}"),
        (arg, "print('clave:', x)"),
        (py, "run('git clone https://x-access-token:$GH_TOKEN@github.com/a/b', shell=True)"),
        (js, "execSync('git clone https://x-access-token:$GH_TOKEN@github.com/a/b')"),
        (sh, "git clone https://x-access-token:$GH_TOKEN@github.com/a/b"),
        (other, "git clone \"https://x-access-token:$env:GH_TOKEN@github.com/a/b\""),
        (js, "execSync(\"curl https://x/?token=$API_TOKEN\")"),
        (sh, "TOKEN=$(echo \"mi-proyecto\" | xargs gcloud auth print-access-token --project)"),
        (sh, "PASS_LEN=$(echo \"ana\" | wc -w)\nTOKEN=$(echo \"ana\" | wc -c)"),
        (py, "for k in [\n    \"API_TOKEN\",\n    \"PORT\",\n]:\n    ver(k)"),
        (js, "const VARS = [\n  'API_TOKEN',\n  'PORT',\n]"),
    ] {
        let got = clean(text, spot);
        if got != text {
            wrong.push(format!("{text}\n  queda {got}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    for name in ["ENCRYPTION_KEY", "STRIPE_KEY", "SMTPPASS", "DB_CREDS", "MYSQL_PWD", "JWT", "db.password"] {
        assert!(sensitive(name, "x"), "{name}");
    }
    for name in ["PRIMARY_KEY", "BYPASS", "MAX_TOKENS", "COMPASS", "teclado", "monkey"] {
        assert!(!sensitive(name, "x"), "{name}");
    }
}

/// Lo que no es de nadie viaja igual, también en un respaldo. Y de una orden sale solo la contraseña, no la orden.
#[test]
fn compartir_no_estropea_una_orden() {
    let with = |cmd: &Value, backup: bool| {
        let controls = json!([{"id": "clave", "label": "Clave", "kind": "secret"},
            {"id": "base", "label": "Base", "kind": "text", "default": "mibase"}]);
        let r = json!({"name": "x", "controls": controls, "steps": [{"label": "a", "cmd": cmd}]});
        pack(parse(&r.to_string()).unwrap(), backup.then(Memory::default), &[]).unwrap()
    };
    let mut wrong = Vec::new();
    let mut check = |cmd: Value, want: Value, backup: bool| {
        let e = with(&cmd, backup);
        let doc: Value = serde_json::from_str(&e.text).unwrap();
        let (got, base) = (&doc["steps"][0]["cmd"], &doc["controls"][1]["default"]);
        if *got != want || base != "mibase" {
            wrong.push(format!("respaldo {backup}: {cmd}\n  queda {got}\n  y no  {want}\n  base {base}"));
        }
    };
    // Nada que quitar.
    for cmd in [
        json!(["npx", "prettier@3.6.2", "--write", "."]),
        json!(["npm", "i", "react@18.2.0", "@angular/cli@17.0.1", "next@15.0.0-canary.uno"]),
        json!(["go", "install", "golang.org/x/tools/gopls@v0.15.3"]),
        json!(["pip", "install", "git+https://github.com/x/y@v1.2.3"]),
        json!(["ssh", "srv", "PGPASSWORD={clave} pg_dump -h casa {base}"]),
        json!(["wsl", "PGPASSWORD=$CLAVE pg_dump bd"]),
        json!(["concurrently", "TOKEN=$(cat t) npm publish"]),
        json!(["pg_dump", "--no-password", "-h", "localhost", "-d", "mibase"]),
        json!(["ansible-playbook", "--ask-become-pass", "site.yml"]),
        json!(["gh", "auth", "login", "--with-token", "--hostname", "x"]),
        json!(["docker", "build", "--secret", "id=npm,src=.npmrc", "."]),
        json!(["bash", "-c", "pg_dump --no-password mibase"]),
        json!(["bash", "-c", "docker run -d --name mysql -p3306:3306 mysql:8"]),
        json!(["bash", "-c", "docker run --name mi-mariadb -p127.0.0.1:3307:3306 img"]),
        json!(["bash", "-c", "docker compose exec mysql mkdir -pv /x"]),
        json!(["docker", "run", "-d", "--name", "mysql", "-p{base}:3306", "mysql:8"]),
        json!(["bash", "-c", "docker run --name mysql -p$MAESTRO_PUERTO_BD:3306 mysql:8"]),
        json!(["docker", "run", "--name", "mysql", "-p[::1]:3306:3306", "mysql:8"]),
        json!(["npm", "config", "set", "//casa/:_authToken", "${NPM_TOKEN}"]),
        json!(["npm", "config", "set", "//casa/:_authToken=${NPM_TOKEN}"]),
        json!(["docker", "exec", "mysql", "mkdir", "-pm755", "/x"]),
        json!(["bash", "-c", "docker exec mysql mkdir -pm755 /x"]),
    ] {
        check(cmd.clone(), cmd.clone(), true);
        check(cmd.clone(), cmd, false);
    }
    // Solo la contraseña. La orden sigue entera.
    for (cmd, want) in [
        (
            json!(["ssh", "srv", "PGPASSWORD=zeta9 pg_dump bd"]),
            json!(["ssh", "srv", "PGPASSWORD={pgpassword} pg_dump bd"]),
        ),
        (
            json!(["bash", "-ec", "PGPASSWORD=zeta9 pg_dump bd"]),
            json!(["bash", "-ec", "PGPASSWORD={pgpassword} pg_dump bd"]),
        ),
        (
            json!(["ssh", "-t", "h", "PGPASSWORD='ze ta9' pg_dump bd"]),
            json!(["ssh", "-t", "h", "PGPASSWORD='{pgpassword}' pg_dump bd"]),
        ),
        (
            json!(["docker", "run", "-e", "DB_CLAVE=ze ta9", "img"]),
            json!(["docker", "run", "-e", "DB_CLAVE={db_clave}", "img"]),
        ),
        (json!(["setx", "/M", "DB_PASSWORD", "zeta9"]), json!(["setx", "/M", "DB_PASSWORD", "{db_password}"])),
        (json!(["curl", "-sSu", "ana:zeta9", "x"]), json!(["curl", "-sSu", "ana:{contrasena}", "x"])),
        (json!(["curl", "--proxy-user", "ana:zeta9", "x"]), json!(["curl", "--proxy-user", "ana:{contrasena}", "x"])),
        (json!(["bash", "-c", "curl -su ana:zeta9 x"]), json!(["bash", "-c", "curl -su ana:{contrasena} x"])),
        (
            json!(["gh", "secret", "set", "X", "--body", "zeta9"]),
            json!(["gh", "secret", "set", "X", "--body", "{contrasena}"]),
        ),
        (
            json!(["aws", "configure", "set", "aws_secret_access_key", "zeta9"]),
            json!(["aws", "configure", "set", "aws_secret_access_key", "{contrasena}"]),
        ),
        (
            json!(["npm", "config", "set", "//casa/:_authToken", "zeta9"]),
            json!(["npm", "config", "set", "//casa/:_authToken", "{contrasena}"]),
        ),
        (json!(["x", "--pw", "zeta9"]), json!(["x", "--pw", "{pw}"])),
        (json!(["plink", "-pw", "ze ta9", "srv", "ls"]), json!(["plink", "-pw", "{password}", "srv", "ls"])),
        (json!(["wsl", "mysql", "-pze ta9"]), json!(["wsl", "mysql", "-p{contrasena}"])),
        (json!(["wsl", "curl", "-uana:ze ta9", "x"]), json!(["wsl", "curl", "-uana:{contrasena}", "x"])),
        (json!(["ssh", "srv", "x", "--password=ze ta9"]), json!(["ssh", "srv", "x", "--password={password}"])),
        (
            json!(["mysqldump", "-h", "cp", "-uroot", "-pzeta9", "bd"]),
            json!(["mysqldump", "-h", "cp", "-uroot", "-p{contrasena}", "bd"]),
        ),
        (
            json!(["bash", "-c", "mysqldump -h cp.casa -uroot -pzeta9 bd"]),
            json!(["bash", "-c", "mysqldump -h cp.casa -uroot -p{contrasena} bd"]),
        ),
        (
            json!(["gh", "secret", "set", "X", "--body=zeta9"]),
            json!(["gh", "secret", "set", "X", "--body={contrasena}"]),
        ),
        (json!(["gh", "secret", "set", "X", "-bzeta9"]), json!(["gh", "secret", "set", "X", "-b{contrasena}"])),
        (
            json!(["aws", "configure", "set", "--profile", "x", "aws_secret_access_key", "zeta9"]),
            json!(["aws", "configure", "set", "--profile", "x", "aws_secret_access_key", "{contrasena}"]),
        ),
    ] {
        check(cmd.clone(), want.clone(), true);
        check(cmd, want, false);
    }
    // De una ruta dentro de una orden, solo la ruta.
    for (cmd, want) in [
        (
            json!(["bash", "-c", "cd /home/ana/web && npm run build"]),
            json!(["bash", "-c", "cd {falta:carpeta:web} && npm run build"]),
        ),
        (
            json!(["cmd", "/c", r"xcopy C:\datos\a D:\b /E"]),
            json!(["cmd", "/c", "xcopy {falta:carpeta:a} {falta:carpeta:b} /E"]),
        ),
        (
            json!(["powershell", "-Command", r#"Copy-Item "C:\mis datos\a" D:\b -Recurse"#]),
            json!(["powershell", "-Command", r#"Copy-Item "{falta:carpeta:a}" {falta:carpeta:b} -Recurse"#]),
        ),
        (json!(["x", r"--dir=C:\Mis cosas\a b"]), json!(["x", "--dir={falta:carpeta:a b}"])),
        (json!(["git", "-C", r"C:\Mis cosas\web", "pull"]), json!(["git", "-C", "{falta:carpeta:web}", "pull"])),
        (json!(["cmd", "/c", r"C:\Mis cosas\web\build.bat"]), json!(["cmd", "/c", "{falta:archivo:build.bat}"])),
        (
            json!(["cmd", "/c", r"C:\Mis cosas\web\build.bat release"]),
            json!(["cmd", "/c", "{falta:archivo:build.bat} release"]),
        ),
        (
            json!(["ssh", "srv", "/home/ana/bin/desplegar.sh prod"]),
            json!(["ssh", "srv", "{falta:archivo:desplegar.sh} prod"]),
        ),
        (
            json!(["wsl", "/home/ana/venv/bin/python manage.py migrate"]),
            json!(["wsl", "{falta:carpeta:python} manage.py migrate"]),
        ),
        (
            json!(["bash", "-c", "/home/ana/bin/abrir https://casa.com/x"]),
            json!(["bash", "-c", "{falta:carpeta:abrir} https://casa.com/x"]),
        ),
        (json!(["wsl", "ls", "/mnt/c/Mis cosas/web"]), json!(["wsl", "ls", "{falta:carpeta:web}"])),
        (
            json!(["bash", "-c", "\"/home/ana/mis cosas/x.sh\"   && ls"]),
            json!(["bash", "-c", "\"{falta:archivo:x.sh}\"   && ls"]),
        ),
        (json!(["wsl", "ls", "/mnt/c/Users/ana/Boda Laura"]), json!(["wsl", "ls", "{falta:carpeta:Boda Laura}"])),
        (
            json!(["wsl", "-e", "ls", "/mnt/c/Users/ana/Boda Laura"]),
            json!(["wsl", "-e", "ls", "{falta:carpeta:Boda Laura}"]),
        ),
        (
            json!(["wsl", "ssh", "srv", "/home/ana/bin/x.sh prod"]),
            json!(["wsl", "ssh", "srv", "{falta:archivo:x.sh} prod"]),
        ),
        (
            json!(["nginx", "-c", "/Users/ana/Google Drive/Cliente Laura/nginx.conf"]),
            json!(["nginx", "-c", "{falta:archivo:nginx.conf}"]),
        ),
        (json!(["su", "-c", "/home/ana/bin/x.sh prod"]), json!(["su", "-c", "{falta:archivo:x.sh} prod"])),
        (json!(["pwsh", "-c", "/home/ana/bin/x.ps1 prod"]), json!(["pwsh", "-c", "{falta:archivo:x.ps1} prod"])),
        (
            json!(["cmd", "/c", r"C:\Sitios\laura.com copia\deploy.bat"]),
            json!(["cmd", "/c", "{falta:archivo:deploy.bat}"]),
        ),
        (
            json!(["wsl", "-d", "Ubuntu", "--", "/home/ana/venv/bin/python src/manage.py migrate"]),
            json!(["wsl", "-d", "Ubuntu", "--", "{falta:carpeta:python} src/manage.py migrate"]),
        ),
        (
            json!(["cmd", "/c", r"C:\Web 2.0 Laura\deploy.bat ya"]),
            json!(["cmd", "/c", "{falta:archivo:deploy.bat} ya"]),
        ),
    ] {
        check(cmd.clone(), cmd.clone(), true);
        check(cmd, want, false);
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    // Un correo sigue siendo un correo, también con un dominio que empieza por números o en una dirección IP.
    for mail in ["ana@correo.com", "ana@163.com", "ana@203.0.113.5"] {
        assert!(!with(&json!(["x", mail]), false).text.contains(mail), "{mail}");
    }
    // La contraseña que va detrás de la ruta de un programa no se queda dentro de ella ni sale sin más.
    let e = with(&json!(["bash", "-c", "/home/ana/bin/run TOKEN=ze/ta9"]), false).text;
    assert!(e.contains("{falta:carpeta:run} TOKEN=") && !e.contains("ta9"), "{e}");
    // Lo que no se llega a quitar, al menos avisa, aunque la orden vaya en trozos.
    for (cmd, warns) in [
        (json!(["mongodump", "-u", "ana", "-p", "zeta9", "--db", "x"]), true),
        (json!(["zip", "-P", "zeta9", "x.zip", "d"]), true),
        (json!(["rar", "a", "-hpzeta9", "x"]), true),
        (json!(["mongodump", "-u", "ana", "-p", "{clave}"]), false),
        (json!(["docker", "run", "--name", "mongo", "-p", "27017:27017", "mongo"]), false),
    ] {
        let notes = with(&cmd, true).notes;
        assert_eq!(notes.iter().any(|n| n.contains("dale un vistazo")), warns, "{cmd} {notes:?}");
    }
}

/// Miles de contraseñas con el mismo nombre caben en un archivo pequeño, y abrirlo no puede tardar una eternidad.
#[test]
fn un_archivo_con_miles_de_contrasenas_se_abre() {
    let script: String = (0..3000).map(|i| format!("password=\"v{i}\"\n")).collect();
    let r = json!({"name": "x", "steps": [{"label": "a", "cmd": ["python"], "script": script}]});
    let since = std::time::Instant::now();
    let e = pack(parse(&r.to_string()).unwrap(), None, &[]).unwrap();
    assert_eq!((e.taken.len(), &*e.taken[2999].name), (3000, "password 3000"));
    assert!(since.elapsed().as_secs() < 20, "{:?}", since.elapsed());
}

#[test]
fn comprobar_no_deja_que_un_archivo_escriba_en_la_terminal() {
    let r = r#"{"name":"a\u001b[2Jb","steps":[{"label":"c\u001b[1Ad","cmd":["x","{falta:texto:\u0007uno}"]}]}"#;
    let said = format!("{:?}", validate(r));
    assert!(!said.contains("\\u{1b}") && !said.contains("\\u{7}"), "{said}");
}

/// Lo que está al lado de una contraseña no es la contraseña: otra clave, el mensaje de un error o lo que sigue.
#[test]
fn lo_que_rodea_a_una_contrasena_se_queda() {
    let clean = |text: &str, spot| rewrite(text, &scan(text, spot, ""), |_, _| Some("█".into()));
    let (sh, code, other) = (Spot::Script(Lang::Shell), Spot::Script(Lang::Code), Spot::Script(Lang::Other));
    let arg = Spot::Marks;
    let mut wrong = Vec::new();
    for (spot, text) in [
        // Seguidos, no uno y su valor.
        (code, r#"env = {"POSTGRES_PASSWORD": os.environ["DB_PASSWORD"], "POSTGRES_USER": "app"}"#),
        (code, r#"e = {**os.environ, "SECRET_KEY": os.environ["SECRETO"], "DEBUG": "1"}"#),
        (code, r#"run(["docker", "compose", "run", "-e", "DB_PASSWORD", "web"])"#),
        (code, r#"a = Buffer.from(token, "base64"); fs.writeFileSync(ruta, token, "utf8")"#),
        (code, r#"conectar(host, clave, "bd")"#),
        (other, "[Environment]::SetEnvironmentVariable('DB_PASSWORD', $clave, 'Process')"),
        (other, r#"docker @('run','-d','-e',"DB_PASSWORD=$env:DB_PASSWORD",'postgres:16')"#),
        // Vacía al final de un texto de varias líneas.
        (code, "env = \"\"\"\nA=1\nAPI_TOKEN=\n\"\"\"\nopen('.env', 'w').write(env)\nrun(['docker', 'compose', 'up'])"),
        (code, "const e = `\nA=1\nAPI_TOKEN=\n`\nfs.writeFileSync('.env', e)"),
        (code, "y = '''\nA: 1\nAPI_TOKEN:\n'''\nprint('listo')"),
        (other, "$e = @'\nA=1\nAPI_TOKEN=\n'@\ndocker compose up -d\nWrite-Output 'listo'"),
        // Un mensaje de error no llega a la variable, y una consulta tampoco es lo que sale.
        (sh, r#"TOKEN=$(cat token.txt || echo "no hay token" >&2)"#),
        (sh, r#"export PGPASSWORD=$(if [ -f .c ]; then cat .c; else echo "Falta .c" 1>&2; exit 1; fi)"#),
        (sh, r#"TOKEN=$(echo "SELECT token FROM sesiones LIMIT 1" | tr -d "\n" | sqlite3 app.db)"#),
        (sh, r#"TOKEN=$(echo '{"a":1}' | jq -c . | curl -s -d @- http://localhost:3000/login)"#),
        // Lo que sigue en el mismo argumento, vaya la contraseña la primera o no.
        (arg, "image.tag=1.2,auth.password={clave},auth.username={usuario}"),
        (arg, "type=postgres,password={clave},host={servidor}"),
        (arg, "password={clave} db-host={servidor}"),
        (arg, "password='{clave}' host={servidor}"),
        // La variable de un contenedor, en una orden dentro de un programa.
        (code, r#"run(["docker", "exec", "db", "sh", "-c", 'mysqldump -uroot -p"$MYSQL_ROOT_PASSWORD" app'])"#),
        (code, r#"run("docker exec db mysqladmin ping -uroot -p$MYSQL_ROOT_PASSWORD", shell=True)"#),
        (sh, r#"docker compose exec db sh -c "mysql -uroot -p\"\$MYSQL_ROOT_PASSWORD\" -e 'select 1'""#),
        // En `cmd`, un solo `&` también separa.
        (sh, "set PGPASSWORD=%CLAVE%& pg_dump -h localhost app > app.sql"),
        (arg, "set PGPASSWORD={clave}& pg_dump -h {servidor} app > app.sql"),
        // Un nombre y su versión, o un resumen.
        (sh, r#"echo "Subiendo web:latest" && docker save web:latest | base64 > web.b64"#),
        (code, r#"Buffer.from("sha256:abc", "utf8")"#),
    ] {
        let got = clean(text, spot);
        if got != text {
            wrong.push(format!("{text}\n  queda {got}"));
        }
    }
    // Y al lado de todo eso, la que sí está escrita sigue saliendo.
    for (spot, text, want) in [
        (code, r#"e = {"DB_PASSWORD": "demo", "DB_USER": "app"}"#, r#"e = {"DB_PASSWORD": "█", "DB_USER": "app"}"#),
        (code, "x = '''\nA=1\nAPI_TOKEN=demo\n'''", "x = '''\nA=1\nAPI_TOKEN=█\n'''"),
        (sh, r#"TOKEN=$(cat t || echo "demo")"#, r#"TOKEN=$(cat t || echo "█")"#),
        (sh, r#"TOKEN=$(echo "demo" | tr -d "\n" | base64)"#, r#"TOKEN=$(echo "█" | tr -d "\n" | base64)"#),
        (arg, "image.tag=1.2,auth.password=demo", "image.tag=1.2,auth.password=█"),
        (code, r#"run("mysqldump -uroot -pdemo app", shell=True)"#, r#"run("mysqldump -uroot -p█ app", shell=True)"#),
        (sh, r#"sh -c "mysql -uroot -p\"demo\" app""#, r#"sh -c "mysql -uroot -p\"█\" app""#),
        (sh, "set PGPASSWORD=demo& pg_dump app", "set PGPASSWORD=█& pg_dump app"),
        (sh, "set PGPASSWORD=de^&mo& pg_dump app", "set PGPASSWORD=█& pg_dump app"),
        (code, r#"Buffer.from("ana:demo").toString("base64")"#, r#"Buffer.from("ana:█").toString("base64")"#),
    ] {
        let got = clean(text, spot);
        if got != want {
            wrong.push(format!("{text}\n  queda {got}\n  y no  {want}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let e = parse(r#"{"name":"x","ports":{"web":70000},"steps":[]}"#).unwrap_err();
    assert!(e.contains("70000") && !e.contains("expected"), "{e}");
}
