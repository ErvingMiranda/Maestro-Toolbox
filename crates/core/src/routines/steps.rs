//! Lo que hace falta para dar un paso: rellenar los datos, encontrar el programa, copiar y saber si algo ya responde.

use crate::tex::{Tree, is_program, program_dirs};
use std::{
    collections::BTreeMap,
    env,
    fs::{self, File},
    io::{self, Read},
    net::{TcpListener, TcpStream, ToSocketAddrs},
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    thread,
    time::{Duration, Instant},
};

/// Se consulta mientras se espera: si se pone a `true`, hay que dejarlo.
pub(super) type Stop<'a> = Option<&'a AtomicBool>;
/// Lo que se escribe en lugar de un secreto.
pub(super) const HIDDEN: &str = "•••";
pub(super) const STOPPED: &str = "Detenida.";

pub(super) fn stopped(stop: Stop) -> bool {
    stop.is_some_and(|s| s.load(Relaxed))
}

// --- Marcadores ---

/// Una ruta tal cual, para un campo que admite marcadores: ahí `{x}` querría decir otra cosa.
pub(super) fn literal(text: &str) -> String {
    text.replace('{', "{{").replace('}', "}}")
}

/// Un nombre que siempre es un marcador. `{64_x}` solo lo es si hay una opción que se llama así: si no, es un texto.
pub(super) fn surely(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase())
}

/// Los trozos de un texto: literal, o el nombre de un marcador como `{datos}`.
/// Solo cuenta lo que parece un nombre: `{"a":1}`, `{}`, `{3}` y `${HOME}` se quedan como están. `{{` es una llave.
fn pieces(text: &str) -> Result<Vec<(bool, &str)>, String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find(['{', '}']) {
        let (before, at) = rest.split_at(i);
        out.push((false, before));
        if at.starts_with("{{") || at.starts_with("}}") {
            out.push((false, &at[..1]));
            rest = &at[2..];
            continue;
        }
        let body = at[1..].split_once('}').map(|(b, _)| b).filter(|_| at.starts_with('{'));
        let name = body.filter(|b| {
            b.contains(|c: char| c.is_ascii_lowercase())
                && b.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_' || c == b'.')
        });
        match name {
            Some(n) => {
                out.push((true, n));
                rest = &at[n.len() + 2..];
            }
            None => {
                out.push((false, &at[..1]));
                rest = &at[1..];
            }
        }
    }
    out.push((false, rest));
    Ok(out)
}

pub(super) fn names(text: &str) -> Result<Vec<&str>, String> {
    Ok(pieces(text)?.into_iter().filter(|p| p.0).map(|p| p.1).collect())
}

/// Lo que vale cada marcador en una ejecución.
#[derive(Default, Clone)]
pub(super) struct Vars {
    pub map: BTreeMap<String, String>,
    /// Lo que no debe aparecer en ningún registro.
    pub secrets: Vec<String>,
}

impl Vars {
    pub fn fill(&self, text: &str) -> Result<String, String> {
        let mut out = String::new();
        for (is_name, piece) in pieces(text)? {
            match self.map.get(piece).filter(|_| is_name) {
                Some(v) => out += v,
                None if !is_name => out += piece,
                None if surely(piece) => return Err(format!("No sé cuánto vale {{{piece}}}.")),
                None => out += &format!("{{{piece}}}"),
            }
        }
        Ok(out)
    }

    /// Tapa todos los secretos, por cortos que sean y aunque se solapen. Uno de una letra tapará muchas más.
    pub fn hide(&self, text: &str) -> String {
        self.mask(text, false)
    }

    /// Lo mismo. Si a `text` le falta el final, y por eso acaba en «…», también el comienzo de uno que quedó a medias.
    pub fn trimmed(&self, text: &str) -> String {
        text.strip_suffix('…').map_or_else(|| self.hide(text), |t| self.mask(t, true) + "…")
    }

    fn mask(&self, text: &str, cut: bool) -> String {
        // Los espacios que se cuelan al pegarlo no cuentan, y el registro va línea a línea.
        let lines = self.secrets.iter().flat_map(|s| s.lines()).map(str::trim);
        let secrets: Vec<&str> = lines.filter(|s| !s.is_empty()).collect();
        let (mut out, mut until) = (String::new(), 0);
        for (i, c) in text.char_indices() {
            let rest = &text[i..];
            let here = secrets.iter().filter(|s| rest.starts_with(**s) || cut && s.starts_with(rest));
            if let Some(end) = here.map(|s| i + s.len().min(rest.len())).max() {
                if i >= until {
                    out += HIDDEN;
                }
                until = until.max(end);
            }
            if i >= until {
                out.push(c);
            }
        }
        out
    }
}

// --- Programas ---

/// Dónde está un programa. Con una ruta relativa se busca desde `dir`; con un nombre, en el PATH.
pub(super) fn locate(name: &str, dir: Option<&Path>) -> Option<PathBuf> {
    if !name.contains(['/', '\\']) {
        return among(&program_dirs(), name);
    }
    find_at(dir.map_or_else(|| name.into(), |d| d.join(name)))
}

/// En Windows, un programa puede escribirse sin su extensión.
fn find_at(base: PathBuf) -> Option<PathBuf> {
    let tries: &[&str] = if cfg!(windows) && base.extension().is_none() { &[".exe", ".cmd", ".bat"] } else { &[""] };
    tries.iter().map(|e| PathBuf::from(format!("{}{e}", base.display()))).find(|p| is_program(p))
}

fn among(dirs: &[PathBuf], name: &str) -> Option<PathBuf> {
    // El bash de Windows es el de WSL: otro sistema, que no entiende las rutas de este. El que sirve viene con Git.
    let shell = cfg!(windows) && matches!(name, "bash" | "sh");
    let wsl = |d: &Path| {
        let d = d.to_string_lossy().to_lowercase();
        d.contains("system32") || d.contains("windowsapps")
    };
    let look = |name: &str, any: bool| dirs.iter().filter(|d| any || !wsl(d)).find_map(|d| find_at(d.join(name)));
    let git = if shell { among(dirs, "git") } else { None };
    let own = git.and_then(|g| g.ancestors().skip(1).find_map(|a| find_at(a.join("bin").join(name))));
    // El instalador de Windows lo llama `python`, y macOS y muchos Linux, `python3`. El `python3` que Windows trae sin
    // instalar nada solo lleva a la tienda: se prueba el último.
    match name {
        "python" => look(name, true).or_else(|| look("python3", false)),
        "python3" => look(name, false).or_else(|| look("python", false)).or_else(|| look(name, true)),
        _ => own.or_else(|| look(name, !shell)),
    }
}

/// Con qué se interpreta un script: extensión del archivo y argumentos que van delante.
pub(super) fn interpreter(program: &str) -> Option<(&'static str, &'static [&'static str])> {
    // Windows bloquea los scripts sin firmar por defecto. Esto vale solo para este proceso y para el archivo elegido.
    const PS: &[&str] = &["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"];
    match program {
        "powershell" => Some(("ps1", PS)),
        "pwsh" => Some(("ps1", if cfg!(windows) { PS } else { &["-NoProfile", "-NonInteractive", "-File"] })),
        "python" | "python3" | "py" => Some(("py", &["-u"])),
        "node" => Some(("mjs", &[])),
        "bash" | "sh" => Some(("sh", &[])),
        _ => None,
    }
}

/// Un script guardado se reconoce por su extensión, como haría el explorador de archivos.
fn runner(file: &str) -> Option<&'static str> {
    Some(match crate::system::ext(Path::new(file)).as_str() {
        "ps1" if cfg!(windows) => "powershell",
        "ps1" => "pwsh",
        "py" if cfg!(windows) => "python",
        "py" => "python3",
        "js" | "mjs" | "cjs" => "node",
        "sh" => "bash",
        _ => return None,
    })
}

/// El programa que tiene que estar instalado para dar un paso. Los que trae el proyecto se buscan después.
pub(super) fn needs(first: &str) -> Option<&str> {
    // Una ruta suelta dentro del proyecto se busca allí, cuando ya esté preparado. Con un marcador, al rellenarlo.
    runner(first).or_else(|| (!first.contains(['/', '\\', '{'])).then_some(first))
}

/// La orden completa. Cada argumento llega tal cual al programa, sin pasar por una shell.
pub(super) fn command(cmd: &[String], script: Option<&Path>, dir: &Path, external: bool) -> Result<Command, String> {
    let first = cmd.first().map_or("", |c| c.as_str());
    let missing = |name: &str| {
        if name.contains(['/', '\\']) {
            format!("No encuentro «{name}» en {}.", dir.display())
        } else {
            format!("No encuentro «{name}» en este equipo. Instálalo o revisa que esté en el PATH.")
        }
    };
    let file = script.map(Path::to_path_buf).or_else(|| runner(first).map(|_| dir.join(first)));
    let mut out = match &file {
        Some(file) => {
            let with = if script.is_some() { first } else { runner(first).unwrap_or_default() };
            if !file.is_file() {
                return Err(missing(first));
            }
            let mut c = Command::new(locate(with, None).ok_or_else(|| missing(with))?);
            c.args(interpreter(with).map_or(&[][..], |i| i.1)).arg(file);
            c
        }
        None => Command::new(locate(first, Some(dir)).ok_or_else(|| missing(first))?),
    };
    out.args(&cmd[1.min(cmd.len())..]).current_dir(dir).stdin(Stdio::null());
    if external {
        out.env_clear().envs(safe_env());
    }
    // Un programa puede necesitar a otro: `npm` busca `node` por su cuenta. Si se escribió la ruta completa, como con los
    // que instala nvm, el otro suele estar a su lado.
    if cfg!(unix) {
        let mut dirs = program_dirs();
        let own = Path::new(first).parent().filter(|p| p.is_absolute() && !dirs.iter().any(|d| d == p));
        dirs.splice(..0, own.map(Path::to_path_buf));
        if let Ok(path) = env::join_paths(dirs) {
            out.env("PATH", path);
        }
    }
    // Que la salida llegue línea a línea, sin colores y con tildes.
    out.envs([("NO_COLOR", "1"), ("PYTHONUNBUFFERED", "1"), ("PYTHONIOENCODING", "utf-8")]);
    Ok(out)
}

/// Variables que un programa necesita para funcionar. Con código de fuera es lo único que hereda:
/// ahí no llegan los tokens que tengas en tu entorno.
fn safe_env() -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
    const KEEP: [&str; 33] = [
        "PATH",
        "PATHEXT",
        "SYSTEMROOT",
        "SYSTEMDRIVE",
        "WINDIR",
        "COMSPEC",
        "TEMP",
        "TMP",
        "TMPDIR",
        "USERPROFILE",
        "HOMEDRIVE",
        "HOMEPATH",
        "HOME",
        "LOCALAPPDATA",
        "APPDATA",
        "PROGRAMDATA",
        "PROGRAMFILES",
        "PROGRAMFILES(X86)",
        "PROGRAMW6432",
        "COMMONPROGRAMFILES",
        "NUMBER_OF_PROCESSORS",
        "PROCESSOR_ARCHITECTURE",
        "OS",
        "USERNAME",
        "USER",
        "LOGNAME",
        "SHELL",
        "LANG",
        "LC_ALL",
        "JAVA_HOME",
        "DISPLAY",
        "WAYLAND_DISPLAY",
        "XDG_RUNTIME_DIR",
    ];
    env::vars_os().filter(|(k, _)| KEEP.contains(&k.to_string_lossy().to_uppercase().as_str())).collect()
}

pub(super) struct Output {
    pub ok: bool,
    pub stdout: String,
    pub stderr: String,
}

/// Con el equipo suspendido el reloj sigue, y al despertar parecería que todo tardó de más. Entre dos vueltas de quien
/// espera pasa menos de un segundo: si pasó mucho más, no cuenta.
pub(super) fn awake(start: &mut Instant, last: &mut Instant) {
    let gap = last.elapsed();
    if gap > Duration::from_secs(5) {
        *start += gap;
    }
    *last = Instant::now();
}

/// Ejecuta y devuelve lo que dijo. Si se detiene o se pasa de tiempo, no deja nada vivo.
pub(super) fn capture(cmd: &mut Command, limit: Duration, stop: Stop) -> Result<Output, String> {
    let name = crate::file_name(Path::new(cmd.get_program()));
    let mut tree = Tree::spawn(cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()))
        .map_err(|e| format!("No pude iniciar {name}: {e}"))?;
    fn drain(from: Option<impl Read + Send + 'static>) -> thread::JoinHandle<String> {
        thread::spawn(move || {
            let mut v = Vec::new();
            let _ = from.map(|f| f.take(32 << 20).read_to_end(&mut v));
            decode(&v)
        })
    }
    let (out, err) = (drain(tree.child.stdout.take()), drain(tree.child.stderr.take()));
    let mut start = Instant::now();
    let mut last = start;
    let ended = loop {
        awake(&mut start, &mut last);
        match tree.try_wait() {
            Ok(Some(status)) => break Ok(status.success()),
            Ok(None) if stopped(stop) => break Err(STOPPED.to_string()),
            Ok(None) if start.elapsed() > limit => break Err(format!("{name} no respondió en {} s.", limit.as_secs())),
            Ok(None) => thread::sleep(Duration::from_millis(15)),
            Err(e) => break Err(format!("Perdí de vista a {name}: {e}")),
        }
    };
    drop(tree);
    let (stdout, stderr) = (out.join().unwrap_or_default(), err.join().unwrap_or_default());
    ended.map(|ok| Output { ok, stdout, stderr })
}

/// Casi todo escribe en UTF-8. Lo que no, en Windows, usa la página de códigos de la consola.
pub(super) fn decode(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.into(),
        #[cfg(windows)]
        Err(_) => console_text(bytes),
        #[cfg(not(windows))]
        Err(_) => String::from_utf8_lossy(bytes).into_owned(),
    }
}

#[cfg(windows)]
fn console_text(bytes: &[u8]) -> String {
    const CP_OEMCP: u32 = 1;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MultiByteToWideChar(page: u32, flags: u32, from: *const u8, len: i32, to: *mut u16, room: i32) -> i32;
    }
    let mut wide = vec![0u16; bytes.len()];
    let Ok(len) = i32::try_from(bytes.len()) else { return String::from_utf8_lossy(bytes).into_owned() };
    // SAFETY: cada byte da como mucho una unidad UTF-16, así que siempre cabe.
    let n = unsafe { MultiByteToWideChar(CP_OEMCP, 0, bytes.as_ptr(), len, wide.as_mut_ptr(), len) };
    String::from_utf16_lossy(&wide[..n.max(0) as usize])
}

/// Quita los colores y movimientos de cursor que algunos programas escriben igualmente.
pub(super) fn clean_line(line: &str) -> String {
    let mut out = String::new();
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\x1b' => match chars.next() {
                Some('[') => while chars.next().is_some_and(|c| !('@'..='~').contains(&c)) {},
                Some(']') => while chars.next().is_some_and(|c| c != '\x07' && c != '\\') {},
                _ => {}
            },
            '\t' => out.push_str("    "),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out.trim_end().into()
}

// --- Copiar ---

/// Dónde quedaría algo que quizá no existe todavía: la ruta real de lo que ya hay, y el resto detrás.
pub(super) fn future(path: &Path) -> io::Result<PathBuf> {
    let path = std::path::absolute(path)?;
    for there in path.ancestors() {
        let Ok(mut real) = fs::canonicalize(there) else { continue };
        for part in path.strip_prefix(there).unwrap_or(Path::new("")).components() {
            match part {
                Component::ParentDir => drop(real.pop()),
                part => real.push(part),
            }
        }
        return Ok(real);
    }
    Err(io::ErrorKind::NotFound.into())
}

/// Copia sin tocar el original. Fuera de `own`, las carpetas desechables de la ejecución, nunca reemplaza nada.
pub(super) fn copy(from: &Path, to: &Path, own: &[&Path], stop: Stop) -> Result<String, String> {
    let fail = |e: io::Error| {
        if stopped(stop) {
            STOPPED.into()
        } else {
            format!("No pude copiar {} a {}: {e}", from.display(), to.display())
        }
    };
    let source = fs::canonicalize(from).map_err(|_| format!("No encuentro {}.", from.display()))?;
    let (Some(parent), Some(name)) = (to.parent(), to.file_name()) else {
        return Err("El destino de la copia no es válido.".into());
    };
    // Con la ruta real: ni un `..` ni un enlace deben hacer pasar por desechable algo que no lo es.
    let fits = |parent: &Path| {
        let real = parent.join(name);
        let inside = own.iter().any(|o| fs::canonicalize(o).is_ok_and(|o| real.starts_with(o)));
        if parent.starts_with(&source) {
            return Err("El destino está dentro de lo que se copia.".into());
        }
        if real.exists() && !(inside && source.is_file() && real.is_file()) {
            return Err(format!(
                "{} ya existe y no voy a reemplazarlo. Cambia el destino; con {{ahora}} será distinto cada vez.",
                to.display()
            ));
        }
        Ok((real, inside))
    };
    // Antes de crear nada, para que una copia que no se hace no deje carpetas. Y otra vez con lo que se creó de verdad.
    fits(&future(parent).map_err(fail)?)?;
    fs::create_dir_all(parent).map_err(fail)?;
    let parent = fs::canonicalize(parent).map_err(fail)?;
    let (real, inside) = fits(&parent)?;
    // Se copia con otro nombre y se renombra al final: a medias nunca parece terminada.
    let folder = source.is_dir();
    let tmp = reserve(&parent, &crate::file_name(to), folder).map_err(fail)?;
    let mut links = Vec::new();
    let done = if folder { copy_dir(&source, &tmp, stop, &mut links) } else { copy_file(&source, &tmp) };
    let done = done.and_then(|n| {
        // Renombrar un archivo reemplazaría a otro que hubiera aparecido mientras tanto. Si se puede crear, no lo hay.
        let claimed = !folder && !inside;
        if claimed {
            File::create_new(&real)?;
        }
        fs::rename(&tmp, &real).map(|_| n).inspect_err(|_| drop(claimed.then(|| fs::remove_file(&real))))
    });
    if done.is_err() {
        // Lo creó esta copia y nadie más: se puede borrar entero.
        let _ = if folder { fs::remove_dir_all(&tmp) } else { fs::remove_file(&tmp) };
    }
    let n = done.map_err(fail)?;
    let done = if n == 1 { "1 archivo".into() } else { format!("{n} archivos") };
    Ok(match &links[..] {
        [] => done,
        [one] => format!("{done}. No copié el enlace «{one}», que lleva a otro sitio."),
        [one, rest @ ..] => {
            format!("{done}. No copié {} enlaces, que llevan a otro sitio: «{one}» y {} más.", links.len(), rest.len())
        }
    })
}

/// Crea dónde copiar mientras tanto, con un nombre que no tenga nadie: ni otra copia a la vez, ni los restos de una que
/// se cortó, ni algo tuyo que se llame parecido.
fn reserve(parent: &Path, name: &str, folder: bool) -> io::Result<PathBuf> {
    let mut n = 1;
    loop {
        let tmp = parent.join(format!(".{name}.maestro-parcial-{n}"));
        match if folder { fs::create_dir(&tmp) } else { File::create_new(&tmp).map(drop) } {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => n += 1,
            done => return done.map(|_| tmp),
        }
    }
}

/// Si alguien escribe en el original mientras se copia, se repite: media escritura no sirve.
fn copy_file(from: &Path, to: &Path) -> io::Result<u64> {
    let mark = || fs::metadata(from).and_then(|m| Ok((m.len(), m.modified()?)));
    for _ in 0..5 {
        let before = mark()?;
        fs::copy(from, to)?;
        if mark()? == before {
            // Una copia de algo protegido contra escritura también sirve para trabajar.
            if let Ok(m) = fs::metadata(to) {
                let mut p = m.permissions();
                #[cfg(windows)]
                #[allow(clippy::permissions_set_readonly_false)]
                p.set_readonly(false);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    p.set_mode(p.mode() | 0o200);
                }
                let _ = fs::set_permissions(to, p);
            }
            return Ok(1);
        }
        thread::sleep(Duration::from_millis(200));
    }
    Err(io::Error::other("otro programa no deja de escribir en el original"))
}

fn copy_dir(from: &Path, to: &Path, stop: Stop, links: &mut Vec<String>) -> io::Result<u64> {
    fs::create_dir_all(to)?;
    let mut n = 0;
    for e in fs::read_dir(from)? {
        if stopped(stop) {
            return Err(io::Error::other(STOPPED));
        }
        let e = e?;
        let kind = e.file_type()?;
        if kind.is_dir() {
            n += copy_dir(&e.path(), &to.join(e.file_name()), stop, links)?;
        } else if kind.is_file() {
            n += copy_file(&e.path(), &to.join(e.file_name()))?;
        } else if kind.is_symlink() {
            // Podría llevar a cualquier sitio, o a sí mismo. No se sigue, y se dice.
            links.push(e.file_name().to_string_lossy().into_owned());
        }
    }
    Ok(n)
}

// --- Puertos ---

fn free(port: u16) -> bool {
    // Alguien puede escuchar solo en IPv4, solo en IPv6 o en todas las direcciones.
    let taken = |a: &str| {
        a.to_socket_addrs()
            .is_ok_and(|mut a| a.any(|a| TcpStream::connect_timeout(&a, Duration::from_millis(150)).is_ok()))
    };
    TcpListener::bind(("127.0.0.1", port)).is_ok()
        && TcpListener::bind(("0.0.0.0", port)).is_ok()
        && !taken(&format!("[::1]:{port}"))
}

/// El preferido si está libre y nadie más lo tiene pedido; si no, otro cualquiera.
pub(super) fn port(prefer: u16, used: &[u16]) -> Result<u16, String> {
    if prefer != 0 && !used.contains(&prefer) && free(prefer) {
        return Ok(prefer);
    }
    for _ in 0..50 {
        let any = TcpListener::bind(("127.0.0.1", 0)).and_then(|l| l.local_addr()).map(|a| a.port());
        let p = any.map_err(|e| format!("No encuentro un puerto libre: {e}"))?;
        if !used.contains(&p) && free(p) {
            return Ok(p);
        }
    }
    Err("No encuentro un puerto libre.".into())
}

/// ¿Acepta la conexión? Windows tarda dos segundos en rendirse si el puerto está cerrado; esto, no.
fn listens(at: &str) -> bool {
    let limit = Duration::from_millis(300);
    at.to_socket_addrs().is_ok_and(|mut a| a.any(|a| TcpStream::connect_timeout(&a, limit).is_ok()))
}

/// `dice:Servidor listo`: en lugar de contestar en una dirección, lo escribe. Es para lo que no tiene una fija.
pub(super) fn says(ready: &str) -> Option<&str> {
    ready.trim().strip_prefix("dice:").map(str::trim)
}

/// ¿Ya responde? Una dirección web tiene que contestar algo que no sea un error suyo; `equipo:puerto`, aceptar la conexión.
pub(super) fn responds(ready: &str, limit: Duration) -> bool {
    if let Some((scheme, rest)) = ready.split_once("://") {
        let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
        let full = if host.contains(':') {
            host.into()
        } else {
            format!("{host}:{}", if scheme == "https" { 443 } else { 80 })
        };
        if !listens(&full) {
            return false;
        }
        let agent = ureq::Agent::new_with_config(
            ureq::Agent::config_builder()
                .timeout_global(Some(limit))
                .http_status_as_error(false)
                .max_redirects(0)
                // Es este equipo: un proxy de la red no sabría llegar.
                .proxy(None)
                .build(),
        );
        return agent.get(ready).call().is_ok_and(|r| r.status().as_u16() < 500);
    }
    listens(ready)
}

#[test]
fn rellena_solo_los_marcadores() {
    let v = Vars {
        map: [("datos", "C:\\d d"), ("puerto.web", "5173")].map(|(k, v)| (k.into(), v.into())).into(),
        secrets: vec!["clave-larga".into(), "9z".into()],
    };
    assert_eq!(v.fill("{datos}/x --port={puerto.web}").unwrap(), "C:\\d d/x --port=5173");
    // Nada de esto es un marcador, y lo que lleva dentro un valor tampoco se vuelve a leer.
    for same in [r#"{"a":1}"#, "find {} ;", "${HOME}", "a } b {", ""] {
        assert_eq!(v.fill(same).unwrap(), same);
    }
    assert_eq!(v.fill("awk '{{print}}'").unwrap(), "awk '{print}'");
    assert!(v.fill("{pueto.web}").is_err());
    assert_eq!(names("{a}{{b}}{c.d}").unwrap(), ["a", "c.d"]);
    // El que empieza por un número solo cuenta si hay una opción que se llama así.
    let n = Vars { map: [("64_x".into(), "sí".into())].into(), secrets: Vec::new() };
    assert_eq!(n.fill(r"{64_x} {65_x} {{64_x}} \d{3}").unwrap(), r"sí {65_x} {64_x} \d{3}");
    assert_eq!(v.fill(&literal("C:/{datos}/{{x}}")).unwrap(), "C:/{datos}/{{x}}");
    assert_eq!(v.hide("x clave-larga 9z 9"), "x ••• ••• 9");
    // Uno dentro de otro, dos que se pisan, uno que se repite y uno igual que lo que lo tapa: no asoma ningún trozo.
    let hide = |secrets: &[&str], text: &str| {
        Vars { secrets: secrets.iter().map(|s| s.to_string()).collect(), ..Vars::default() }.hide(text)
    };
    assert_eq!(hide(&["ñ", "", " "], "año y dueño"), "a•••o y due•••o");
    assert_eq!(hide(&["abc", "abcdef", "efg"], "-abcdefg-"), "-•••-");
    assert_eq!(hide(&["aa"], "aaa b"), "••• b");
    assert_eq!(hide(&["•"], "a•b"), "a•••b");
    assert_eq!(hide(&["uno\ndos"], "dos y uno"), "••• y •••");
    let pasted = Vars { secrets: vec![" pegada-con-espacio \n".into()], ..Vars::default() };
    assert_eq!(pasted.hide("clave=pegada-con-espacio"), "clave=•••");
    assert_eq!(clean_line("\x1b[32mlisto\x1b[0m\r"), "listo");
}

#[test]
fn copia_sin_reemplazar_nada_ajeno() {
    let dir = env::temp_dir().join(format!("maestro-copiar-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let (from, own) = (dir.join("original"), dir.join("propia"));
    fs::create_dir_all(from.join("sub")).unwrap();
    fs::create_dir_all(&own).unwrap();
    fs::write(from.join("sub/a.txt"), "uno").unwrap();
    fs::write(from.join("b.txt"), "dos").unwrap();
    assert_eq!(copy(&from, &dir.join("copia"), &[&own], None).unwrap(), "2 archivos");
    assert_eq!(fs::read_to_string(dir.join("copia/sub/a.txt")).unwrap(), "uno");
    // Ni una carpeta que existe, ni un archivo que existe, ni dentro de sí misma.
    assert!(copy(&from, &dir.join("copia"), &[&own], None).unwrap_err().contains("ya existe"));
    fs::write(dir.join("mio.txt"), "mío").unwrap();
    assert!(copy(&from.join("b.txt"), &dir.join("mio.txt"), &[&own], None).is_err());
    assert_eq!(fs::read_to_string(dir.join("mio.txt")).unwrap(), "mío");
    assert!(copy(&from, &from.join("sub/otra"), &[&own], None).unwrap_err().contains("dentro"));
    // Y si no se copia, no queda ni una carpeta de más: ni dentro del original ni donde ya había algo.
    for to in [from.join("nueva/otra"), dir.join("nueva/../original/nueva/otra")] {
        assert!(copy(&from, &to, &[&own], None).unwrap_err().contains("dentro"));
    }
    assert!(copy(&from, &dir.join("otra/../copia"), &[&own], None).unwrap_err().contains("ya existe"));
    assert!(!from.join("nueva").exists() && !dir.join("nueva").exists() && !dir.join("otra").exists());
    // En la carpeta desechable sí: es de esta ejecución.
    copy(&from.join("b.txt"), &own.join("x.txt"), &[&own], None).unwrap();
    copy(&from.join("sub/a.txt"), &own.join("x.txt"), &[&own], None).unwrap();
    assert_eq!(fs::read_to_string(own.join("x.txt")).unwrap(), "uno");
    // Pero salir de ella con «..» no convierte en desechable lo que hay fuera.
    assert!(copy(&from.join("b.txt"), &own.join("../mio.txt"), &[&own], None).unwrap_err().contains("ya existe"));
    assert_eq!(fs::read_to_string(dir.join("mio.txt")).unwrap(), "mío");
    // Lo copiado de algo protegido se puede cambiar.
    let mut locked = fs::metadata(from.join("b.txt")).unwrap().permissions();
    locked.set_readonly(true);
    fs::set_permissions(from.join("b.txt"), locked.clone()).unwrap();
    copy(&from.join("b.txt"), &own.join("y.txt"), &[&own], None).unwrap();
    fs::write(own.join("y.txt"), "cambiado").unwrap();
    #[allow(clippy::permissions_set_readonly_false)]
    locked.set_readonly(false);
    fs::set_permissions(from.join("b.txt"), locked).unwrap();
    let halted = AtomicBool::new(true);
    assert_eq!(copy(&from, &dir.join("nueva"), &[&own], Some(&halted)).unwrap_err(), STOPPED);
    assert!(!dir.join("nueva").exists());
    let partial = || {
        let names = fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap());
        names.filter(|n| n.contains("parcial")).collect::<Vec<_>>()
    };
    assert_eq!(partial(), [""; 0]);
    fs::remove_dir_all(&dir).unwrap();
}

/// Un enlace a otra carpeta. En Windows, una unión, que no pide permisos de administrador.
#[cfg(test)]
fn link(to: &Path, at: &Path) {
    #[cfg(windows)]
    {
        let done = Command::new("cmd").args(["/c", "mklink", "/J"]).arg(at).arg(to).output().unwrap();
        assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(to, at).unwrap();
}

#[test]
fn una_copia_dice_que_enlaces_no_siguio() {
    let dir = crate::store::test_home().join("copiar-enlaces");
    let _ = fs::remove_dir_all(&dir);
    let (from, other) = (dir.join("origen"), dir.join("otro disco"));
    fs::create_dir_all(from.join("sub")).unwrap();
    fs::create_dir_all(&other).unwrap();
    fs::write(from.join("a.txt"), "a").unwrap();
    fs::write(other.join("b.txt"), "b").unwrap();
    link(&other, &from.join("Tesis"));
    let said = copy(&from, &dir.join("una"), &[], None).unwrap();
    assert_eq!(said, "1 archivo. No copié el enlace «Tesis», que lleva a otro sitio.");
    link(&other, &from.join("sub").join("Fotos"));
    let said = copy(&from, &dir.join("dos"), &[], None).unwrap();
    assert!(said.contains("2 enlaces") && !dir.join("dos/Tesis").exists(), "{said}");
    assert!(other.join("b.txt").exists());
}

#[test]
fn una_copia_solo_toca_su_propio_temporal() {
    let dir = env::temp_dir().join(format!("maestro-parcial-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let from = dir.join("original");
    fs::create_dir_all(&from).unwrap();
    fs::write(from.join("hoy.txt"), "nuevo").unwrap();
    // Los restos de una copia que se cortó, y archivos con el nombre que se usaría.
    let old = [".copia.maestro-parcial", ".copia.maestro-parcial-1"].map(|n| dir.join(n));
    for o in &old {
        fs::create_dir(o).unwrap();
        fs::write(o.join("ayer.txt"), "antiguo").unwrap();
    }
    fs::write(dir.join(".hoy.txt.maestro-parcial-1"), "mío").unwrap();
    let intact = || {
        old.iter().all(|o| fs::read_to_string(o.join("ayer.txt")).unwrap() == "antiguo" && !o.join("hoy.txt").exists())
            && fs::read_to_string(dir.join(".hoy.txt.maestro-parcial-1")).unwrap() == "mío"
            // Ni quedan los suyos.
            && fs::read_dir(&dir).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().contains("parcial")).count() == 3
    };
    let halted = AtomicBool::new(true);
    assert_eq!(copy(&from, &dir.join("copia"), &[], Some(&halted)).unwrap_err(), STOPPED);
    assert!(intact());
    assert_eq!(copy(&from, &dir.join("copia"), &[], None).unwrap(), "1 archivo");
    assert!(dir.join("copia/hoy.txt").exists() && !dir.join("copia/ayer.txt").exists());
    copy(&from.join("hoy.txt"), &dir.join("hoy.txt"), &[], None).unwrap();
    assert!(intact());
    // Muchas a la vez al mismo sitio: gana una, entera, y las demás lo dicen.
    let won: usize = thread::scope(|s| {
        let all: Vec<_> = (0..8)
            .map(|n| {
                let source = dir.join(format!("de-{n}.txt"));
                fs::write(&source, format!("{n}").repeat(50_000)).unwrap();
                let to = dir.join("una.txt");
                s.spawn(move || copy(&source, &to, &[], None).is_ok())
            })
            .collect();
        all.into_iter().map(|t| usize::from(t.join().unwrap())).sum()
    });
    let text = fs::read_to_string(dir.join("una.txt")).unwrap();
    assert!(won == 1 && text.len() == 50_000 && text.chars().all(|c| text.starts_with(c)), "{won} {}", text.len());
    assert!(intact());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn un_puerto_ocupado_se_cambia_por_otro() {
    let busy = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let p = busy.local_addr().unwrap().port();
    let other = port(p, &[]).unwrap();
    assert!(other != p && other != 0);
    let second = Duration::from_secs(1);
    assert!(responds(&format!("127.0.0.1:{p}"), second) && !responds(&format!("http://127.0.0.1:{other}/"), second));
    assert_ne!(port(other, &[other]).unwrap(), other);
}

#[test]
fn el_tiempo_con_el_equipo_suspendido_no_cuenta() {
    let ago = |s| Instant::now().checked_sub(Duration::from_secs(s)).unwrap();
    // Doce segundos trabajando y ocho suspendido.
    let (mut start, mut last) = (ago(20), ago(8));
    awake(&mut start, &mut last);
    assert_eq!((start.elapsed().as_secs(), last.elapsed().as_secs()), (12, 0));
    // Una vuelta lenta sí.
    let (mut start, mut last) = (ago(20), ago(2));
    awake(&mut start, &mut last);
    assert_eq!(start.elapsed().as_secs(), 20);
}

#[test]
fn python_se_encuentra_se_llame_como_se_llame() {
    let dir = crate::store::test_home().join("buscar-python");
    let _ = fs::remove_dir_all(&dir);
    let add = |folder: &str, name: &str| {
        let p = dir.join(folder).join(format!("{name}{}", env::consts::EXE_SUFFIX));
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, "").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&p, fs::Permissions::from_mode(0o700)).unwrap();
        }
        p
    };
    let (three, plain) = (add("mac", "python3"), add("win", "python"));
    let find = |folders: &[&str], name: &str| among(&folders.iter().map(|f| dir.join(f)).collect::<Vec<_>>(), name);
    assert_eq!(find(&["mac"], "python"), Some(three.clone()));
    assert_eq!(find(&["win"], "python3"), Some(plain.clone()));
    // Con los dos, el que se pide.
    assert_eq!(find(&["win", "mac"], "python3"), Some(three));
    assert_eq!(find(&["mac"], "node"), None);
    // El de adorno, solo si no hay otro: puede ser uno instalado desde la tienda.
    let store = add("WindowsApps", "python3");
    assert_eq!(find(&["WindowsApps", "win"], "python3"), Some(plain));
    assert_eq!(find(&["WindowsApps"], "python3"), Some(store));
}

/// Como `npm` instalado con nvm: por su ruta completa se encuentra, y él busca a su vecino en el PATH.
#[cfg(unix)]
#[test]
fn un_programa_con_su_ruta_encuentra_al_que_tiene_al_lado() {
    use std::os::unix::fs::PermissionsExt;
    let dir = crate::store::test_home().join("vecinos");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    for (name, text) in [("gestor", "#!/bin/sh\nmaestro-vecino\n"), ("maestro-vecino", "#!/bin/sh\necho aquí\n")] {
        fs::write(dir.join(name), text).unwrap();
        fs::set_permissions(dir.join(name), fs::Permissions::from_mode(0o700)).unwrap();
    }
    let cmd = [dir.join("gestor").to_string_lossy().into_owned()];
    let out = command(&cmd, None, &dir, false).unwrap().output().unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "aquí");
}
