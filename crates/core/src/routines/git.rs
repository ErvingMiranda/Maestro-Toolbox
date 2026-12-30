//! Las versiones de un proyecto: ramas, Pull Requests y commits.
//!
//! Tus repositorios solo se leen. Lo que hay que descargar o preparar va a un almacén de Git propio
//! de Maestro, y de ahí salen sus copias de trabajo. Así nada de esto aparece en tus worktrees, no
//! mueve tus ramas y no compite por los bloqueos de Git con quien esté trabajando.

use super::steps::{STOPPED, Stop, capture, locate, stopped};
use crate::file_name;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeSet, HashMap},
    env,
    ffi::OsStr,
    fs::{self, File, TryLockError},
    io,
    path::{Path, PathBuf},
    process::Command,
    sync::OnceLock,
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// Descargar puede tardar; leer, no.
const NETWORK: Duration = Duration::from_secs(180);
const LOCAL: Duration = Duration::from_secs(60);
const FRESH: &str = "maestro-actualizado";
/// Donde se publica lo de fuera. Git lo enseña al fallar.
const NOWHERE: &str = "Maestro no publica código de fuera";
/// Va delante de las direcciones de publicar, en el almacén. Quién la quita, o no, lo decide `gate`.
const ALIAS: &str = "maestro-publica:";
const TRUNKS: [&str; 3] = ["develop", "main", "master"];

/// De dónde sale lo que se va a ejecutar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "from", rename_all = "lowercase")]
pub enum Source {
    Remote {
        name: String,
    },
    Local {
        name: String,
        /// Incluye lo que haya sin confirmar en la carpeta donde está abierta.
        #[serde(default)]
        dirty: bool,
    },
    Pull {
        number: u64,
    },
    Commit {
        sha: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Tip {
    pub sha: String,
    pub subject: String,
    pub author: String,
    /// Segundos Unix.
    pub when: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Branch {
    pub name: String,
    pub local: Option<Tip>,
    pub remote: Option<Tip>,
    /// La que está abierta en la carpeta de la rutina.
    pub current: bool,
    /// La carpeta donde está abierta, si está en alguna.
    pub worktree: Option<PathBuf>,
    /// Commits que la local tiene y la remota no, y al revés.
    pub ahead: u32,
    pub behind: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct Overview {
    pub name: String,
    /// `dueño/proyecto`, si está en GitHub.
    pub slug: Option<String>,
    pub remote: bool,
    pub changes: usize,
    pub stashes: usize,
    /// Una operación a medias, como una fusión.
    pub pending: Option<&'static str>,
    /// Cuándo se consultó el remoto por última vez.
    pub fetched: Option<i64>,
    pub main: Option<String>,
    pub branches: Vec<Branch>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pull {
    pub number: u64,
    pub title: String,
    pub author: String,
    pub branch: String,
    pub draft: bool,
    /// Viene de una copia del repositorio que controla otra persona.
    pub external: bool,
    pub updated: String,
    pub url: String,
}

/// La rama del servidor que se eligió, siempre en el mismo sitio.
const CHOSEN: &str = "refs/maestro/remota";
/// Los ajustes con los que nació el almacén. Todos los demás salen de ellos.
const BASE: &str = "maestro-config";
/// Con qué ajustes se escribió una copia.
const HOW: &str = "maestro-ajustes";

/// Ajustes de Git, con su valor.
pub(super) type Settings = Vec<(String, String)>;

/// Una versión concreta, lista para ejecutarse y para decir cuál es.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Version {
    pub label: String,
    /// «Remota», «Local», «Pull Request» o «Commit».
    pub kind: String,
    pub sha: String,
    pub subject: String,
    pub author: String,
    pub when: i64,
    pub url: Option<String>,
    /// Archivos sin confirmar que se incluyeron.
    pub changes: usize,
    pub external: bool,
    /// Solo en código de fuera: lo que cambia y se ejecuta al instalar o arrancar.
    pub touched: Vec<String>,
}

/// Lo que conviene saber y no impide seguir.
pub(super) type Notes = Vec<String>;

/// El almacén de Maestro es uno por proyecto y Git no admite dos escrituras a la vez en el mismo.
/// Cada uno tiene su turno, también entre ventanas, y preparar un proyecto grande no hace esperar a los demás.
/// Si Maestro se cierra de golpe, el sistema lo suelta.
fn turn(mirror: &Path, stop: Stop) -> Result<File, String> {
    let at = mirror.with_extension("turno");
    let fail = |e: io::Error| format!("No pude preparar {}: {e}", at.display());
    at.parent().map_or(Ok(()), fs::create_dir_all).map_err(fail)?;
    let file = File::options().create(true).write(true).truncate(false).open(&at).map_err(fail)?;
    loop {
        match file.try_lock() {
            Ok(()) => break,
            Err(TryLockError::WouldBlock) if stopped(stop) => return Err(STOPPED.into()),
            Err(TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(50)),
            Err(TryLockError::Error(e)) => return Err(fail(e)),
        }
    }
    unlock(mirror);
    Ok(file)
}

/// Detener a Git a mitad deja puestos sus bloqueos, y sin quitarlos no vuelve a funcionar.
/// Solo se llama con el turno tomado: ninguno puede ser de alguien que siga trabajando.
fn unlock(dir: &Path) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let (path, name) = (e.path(), e.file_name());
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            // Los objetos no llevan bloqueos, y cada copia de trabajo mira los suyos en `place`.
            if name != "objects" && name != "worktrees" {
                unlock(&path);
            }
        } else if path.extension().is_some_and(|x| x == "lock") {
            let _ = fs::remove_file(path);
        }
    }
}

/// Quita los enlaces que dejó una ejecución, sin entrar en ellos. Para Git, una unión de Windows es una carpeta
/// más: al cambiar de versión escribiría y borraría en la carpeta tuya a la que apunta.
fn cut_links(dir: &Path, keep: &[PathBuf]) -> io::Result<()> {
    // Como rutas, no como textos: `web/node_modules/` y `web\node_modules` son la misma.
    let low = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    let same = |a: &Path, b: &Path| low(a) == low(b);
    for e in fs::read_dir(dir)? {
        let e = e?;
        let (path, kind) = (e.path(), e.file_type()?);
        if kind.is_symlink() {
            fs::remove_dir(&path).or_else(|_| fs::remove_file(&path))?;
        } else if kind.is_dir() && !keep.iter().any(|k| same(k, &path)) {
            cut_links(&path, keep)?;
        }
    }
    Ok(())
}

pub(super) struct Repo {
    path: PathBuf,
    /// Donde Git guarda los objetos, aunque `path` sea un worktree.
    common: PathBuf,
    pub mirror: PathBuf,
    /// Los ajustes de tu repositorio que cambian lo que se descarga o cómo se escribe. Los lee `learn`.
    mine: OnceLock<Settings>,
}

fn git(dir: &Path) -> Result<Command, String> {
    let exe = locate("git", None).ok_or("No encuentro Git. Instálalo desde https://git-scm.com y vuelve a probar.")?;
    let mut c = Command::new(exe);
    // Ni pide contraseñas, ni escribe el índice al consultar, ni ejecuta los ganchos de nadie. Lo demás evita que
    // tus ajustes cambien lo que Maestro lee o le hagan escribir en tu repositorio.
    c.arg("--no-optional-locks").args(["-c", "core.fsmonitor=false", "-c", "core.longpaths=true"]);
    c.args(["-c", "core.hooksPath=/dev/null", "-c", "gc.auto=0"]);
    c.args(["-c", "advice.detachedHead=false", "-c", "core.quotePath=false"]);
    c.args(["-c", "core.splitIndex=false", "-c", "log.showSignature=false"]);
    // En un disco externo Git no sabe de quién es cada carpeta. Las de Maestro son de Maestro.
    if dir.starts_with(super::envs::root()) {
        c.args(["-c", "safe.directory=*", "-c", "safe.bareRepository=all"]);
    }
    c.arg("-C").arg(dir);
    c.env("GIT_TERMINAL_PROMPT", "0").env("GCM_INTERACTIVE", "never").env("LC_ALL", "C");
    for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_OBJECT_DIRECTORY", "GIT_COMMON_DIR"] {
        c.env_remove(name);
    }
    Ok(c)
}

/// La raíz del proyecto al que pertenece un archivo o una carpeta, esté lo dentro que esté.
pub(super) fn root(path: &Path) -> Option<PathBuf> {
    let from = if path.is_dir() { path } else { path.parent()? };
    let root = from.ancestors().find(|a| a.join(".git").exists())?;
    if root != path {
        // Hay quien guarda sus ajustes en un Git que abarca toda su carpeta personal: lo que hay dentro no es ese proyecto.
        let home = env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
        if home.is_some_and(|h| h.starts_with(root)) {
            return None;
        }
        // Lo que Git ignora no está en ninguna versión, así que tampoco estaría en la copia.
        let inside = path.strip_prefix(root).ok()?;
        if git(root).and_then(|mut c| ask(c.args(["check-ignore", "-q", "--"]).arg(inside), LOCAL, None)).is_ok() {
            return None;
        }
    }
    Some(root.into())
}

/// Que sea el proyecto y no una carpeta suya: la copia es de todo, y los pasos trabajarían en otro sitio sin saberlo.
pub(super) fn whole(path: &Path) -> Result<(), String> {
    match root(path).filter(|top| path.is_dir() && top != path) {
        Some(top) => Err(format!(
            "{} está dentro del proyecto {}. Elige esa otra como proyecto y escribe «{}» como carpeta de los pasos que trabajen ahí.",
            path.display(),
            top.display(),
            path.strip_prefix(&top).unwrap_or(path).display()
        )),
        None => Ok(()),
    }
}

fn ask(cmd: &mut Command, limit: Duration, stop: Stop) -> Result<String, String> {
    let out = capture(cmd, limit, stop)?;
    if out.ok { Ok(out.stdout) } else { Err(explain(&out.stderr)) }
}

/// Lo que dice Git de algo que se hace en este equipo, en palabras y con qué hacer.
fn explain(text: &str) -> String {
    let has = |w: &[&str]| w.iter().any(|w| text.contains(w));
    if has(&["dubious ownership"]) {
        return "Git no se fía de esa carpeta porque figura a nombre de otro usuario, algo normal en discos externos. Si es tuya, ejecuta en una terminal la orden «git config --global --add safe.directory» con su ruta.".into();
    }
    if has(&["not a git repository"]) {
        return "Esa carpeta no es un repositorio de Git.".into();
    }
    if has(&["failed to remove", "unable to unlink", "unable to create file", "cannot unlink"]) {
        return "Hay algo abierto en la copia de trabajo: un archivo, un editor o una terminal en esa carpeta. Ciérralo y vuelve a intentarlo.".into();
    }
    if has(&["does not have a commit checked out"]) {
        let inner = text.split('\'').nth(1).unwrap_or_default().trim_end_matches('/');
        return format!(
            "La carpeta «{inner}» tiene su propio repositorio de Git, todavía sin ningún commit, y no se puede incluir. Confirma algo en ella, quítale su carpeta «.git» o ejecuta la rama sin los cambios sin confirmar."
        );
    }
    if has(&["git-lfs", "filter lfs"]) {
        return "No pude descargar los archivos que este proyecto guarda con Git LFS. Comprueba la conexión y que «git lfs pull» funcione en tu carpeta.".into();
    }
    let last = text.lines().rfind(|l| l.starts_with("fatal:") || l.starts_with("error:"));
    let line = last.or_else(|| text.lines().rfind(|l| !l.trim().is_empty())).unwrap_or("no dio ninguna explicación");
    format!("Git dice: {}", hide_login(line.trim_start_matches("fatal: ").trim_start_matches("error: ")))
}

/// Lo mismo cuando habla con el servidor. Aparte: aquí «Permission denied» es que no te reconoce, y en una carpeta, que
/// hay algo abierto.
fn online(text: &str) -> String {
    let has = |w: &[&str]| w.iter().any(|w| text.contains(w));
    if has(&["Could not resolve host", "Failed to connect", "Connection", "timed out", "unable to connect"]) {
        return "No hay conexión con el servidor del repositorio.".into();
    }
    if has(&["Authentication failed", "could not read Username", "Permission denied", "terminal prompts disabled"]) {
        return "El servidor pide identificarte. Haz «git fetch» una vez en una terminal para que Git recuerde tus credenciales.".into();
    }
    if has(&["Repository not found"]) {
        return "El repositorio remoto no existe o tu cuenta no puede verlo.".into();
    }
    explain(text)
}

/// Da ajustes a una orden, detrás de los que ya llevara. Así no quedan escritos en ningún sitio.
pub(super) fn give(c: &mut Command, all: &[(String, String)], inherits: bool) {
    const COUNT: &str = "GIT_CONFIG_COUNT";
    let own = c.get_envs().find(|(k, _)| *k == COUNT).and_then(|(_, v)| v.map(|v| v.to_string_lossy().into_owned()));
    let known = own.or_else(|| env::var(COUNT).ok().filter(|_| inherits));
    let first: usize = known.and_then(|n| n.trim().parse().ok()).unwrap_or(0);
    for (n, (k, v)) in (first..).zip(all) {
        c.env(format!("GIT_CONFIG_KEY_{n}"), k).env(format!("GIT_CONFIG_VALUE_{n}"), v);
    }
    c.env(COUNT, (first + all.len()).to_string());
}

/// Los ajustes que valen en una carpeta, vengan de donde vengan.
fn settings(dir: &Path) -> Result<Settings, String> {
    let mut c = git(dir)?;
    // Donde no hay repositorio, que no lo busque más arriba.
    if let Some(up) = dir.parent() {
        c.env("GIT_CEILING_DIRECTORIES", up);
    }
    let out = ask(c.args(["config", "--list", "--includes", "-z"]), LOCAL, None)?;
    // Lo que no lleva valor cuenta como puesto.
    let one = |l: &str| l.split_once('\n').map_or((l.into(), "true".into()), |(k, v)| (k.into(), v.into()));
    Ok(out.split_terminator('\0').map(one).collect())
}

/// Lo que dice cómo se escribe un archivo. Vale también para lo de fuera: no lleva nada tuyo.
fn shape(key: &str) -> bool {
    ["core.autocrlf", "core.eol", "core.safecrlf"].contains(&key)
}

/// ¿Puede llevar una credencial? Eso no sale de las órdenes de Maestro.
fn private(key: &str, value: &str) -> bool {
    key.starts_with("credential.") || key.starts_with("http.") || hide_login(value) != value
}

/// ¿Se pueden enlazar los archivos de una carpeta en la otra, en vez de copiarlos? Ni entre discos ni en exFAT.
fn linkable(from: &Path, to: &Path) -> bool {
    #[cfg(windows)]
    let disk = |p: &Path| {
        std::path::absolute(p).ok().and_then(|p| p.components().next().map(|c| c.as_os_str().to_ascii_lowercase()))
    };
    #[cfg(unix)]
    let disk = |p: &Path| fs::metadata(p).ok().map(|m| std::os::unix::fs::MetadataExt::dev(&m));
    let (a, b) = (to.join(".enlace"), to.join(".enlace-2"));
    let done = disk(from) == disk(to) && fs::write(&a, "").and_then(|()| fs::hard_link(&a, &b)).is_ok();
    let _ = (fs::remove_file(a), fs::remove_file(b));
    done
}

/// Una dirección puede llevar dentro usuario y contraseña. En `ssh://git@servidor` el usuario es parte de ella; en una web
/// puede ser un token.
fn hide_login(text: &str) -> String {
    let Some(start) = text.find("://").map(|i| i + 3) else { return text.into() };
    let end = text[start..].find(['/', ' ', '\'']).map_or(text.len(), |i| start + i);
    let plain = |at: usize| text[..start].ends_with("ssh://") && !text[start..start + at].contains(':');
    match text[start..end].rfind('@').filter(|at| !plain(*at)) {
        Some(at) => format!("{}{}", &text[..start], &text[start + at + 1..]),
        None => text.into(),
    }
}

impl Repo {
    pub fn open(path: &Path) -> Result<Self, String> {
        if !path.is_dir() {
            return Err(format!("No encuentro el proyecto en {}. Cambia la ruta al editar la rutina.", path.display()));
        }
        let args = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
        let common = PathBuf::from(ask(git(path)?.args(args), LOCAL, None)?.trim());
        let mirror = super::envs::root().join("git").join(format!("{}.git", super::short(&common)));
        Ok(Self { path: path.into(), common, mirror, mine: OnceLock::new() })
    }

    fn read(&self, args: &[&str]) -> Result<String, String> {
        ask(git(&self.path)?.args(args), LOCAL, None)
    }

    /// En el almacén propio, viendo también lo que solo está en tu repositorio.
    fn both(&self, args: &[&str]) -> Result<String, String> {
        let mut c = git(if self.mirror.is_dir() { &self.mirror } else { &self.path })?;
        ask(c.env("GIT_ALTERNATE_OBJECT_DIRECTORIES", self.common.join("objects")).args(args), LOCAL, None)
    }

    pub fn own(&self, args: &[&str], limit: Duration, stop: Stop) -> Result<String, String> {
        ask(self.ours()?.args(args), limit, stop)
    }

    /// Una orden en el almacén. A una copia parcial puede faltarle algo y tener que descargarlo.
    fn ours(&self) -> Result<Command, String> {
        let mut c = git(&self.mirror)?;
        give(&mut c, self.mine.get().map_or(&[], |m| m), true);
        Ok(c)
    }

    /// `origin`, o el único que haya.
    fn remote_name(&self) -> Option<String> {
        let list = self.read(&["remote"]).ok()?;
        let names: Vec<&str> = list.lines().collect();
        names
            .iter()
            .find(|n| **n == "origin")
            .or(if names.len() == 1 { names.first() } else { None })
            .map(|n| (*n).into())
    }

    fn url(&self) -> Option<String> {
        self.urls(&[]).into_iter().next()
    }

    /// Un remoto puede tener varias direcciones, y otras para publicar.
    fn urls(&self, push: &[&str]) -> Vec<String> {
        let Some(name) = self.remote_name() else { return Vec::new() };
        let out = self.read(&[&["remote", "get-url"], push, &["--all", &name]].concat()).unwrap_or_default();
        out.lines().map(|u| self.absolute(u.trim())).collect()
    }

    /// Una dirección relativa cuenta desde tu carpeta, y Maestro la usa desde la suya.
    fn absolute(&self, url: &str) -> String {
        if url.starts_with('.') { self.path.join(url).to_string_lossy().into_owned() } else { url.into() }
    }

    /// La versión de siempre, cuando nadie eligió otra.
    pub fn usual(&self) -> Result<Source, String> {
        let branches = self.branches()?;
        let name = self.main(&branches).ok_or("Elige qué versión quieres ejecutar.")?;
        let remote = branches.iter().any(|b| b.name == name && b.remote.is_some());
        Ok(if remote { Source::Remote { name } } else { Source::Local { name, dirty: false } })
    }

    /// Lee los ajustes de tu repositorio, sin los que ya valen en todo el equipo: repetida, una cabecera se mandaría dos
    /// veces. No se guardan, sino que se dan a cada orden: pueden llevar credenciales, y el almacén y sus copias los
    /// leen también las versiones de fuera. Devuelve lo que hace falta para seguir una copia parcial.
    fn learn(&self) -> Result<Settings, String> {
        let parent = self.mirror.parent().ok_or("La carpeta de entornos no es válida.")?;
        fs::create_dir_all(parent).map_err(|e| format!("No pude crear {}: {e}", parent.display()))?;
        let mut all = settings(&self.path)?;
        let header = |k: &str| k.starts_with("http.") && k.ends_with(".extraheader") || k == "http.extraheader";
        let headers: Settings = all.iter().filter(|(k, _)| header(k)).cloned().collect();
        for known in settings(parent)? {
            if let Some(i) = all.iter().position(|s| *s == known) {
                all.remove(i);
            }
        }
        let remote = self.remote_name().map(|n| format!("remote.{n}.")).unwrap_or_default();
        let part = |k: &str| match k.strip_prefix(&remote)? {
            k @ ("promisor" | "partialclonefilter") => Some(k.to_string()),
            _ => None,
        };
        let part: Settings = all.iter().filter_map(|(k, v)| Some((part(k)?, v.clone()))).collect();
        let taken = |k: &str| {
            let whole = ["credential.", "filter.", "http.", "lfs.", "user."];
            shape(k) || k == "core.sshcommand" || whole.iter().any(|p| k.starts_with(p))
        };
        // Un filtro puede guardar su llave dentro de tu `.git`, y en la copia no la encuentra. Sin él la versión se
        // prepara igual, como hasta ahora, y se dice.
        let must = |k: &str| k.starts_with("filter.") && k.ends_with(".required") && k != "filter.lfs.required";
        let mut mine: Settings = all.into_iter().filter(|(k, _)| taken(k) && !must(k)).collect();
        // Si la dirección lleva dentro cómo entrar, no se guarda: se cambia al usarla.
        mine.extend(self.url().filter(|u| hide_login(u) != *u).map(|u| (format!("url.{u}.insteadof"), hide_login(&u))));
        // El almacén puede tener una cabecera por su cuenta: hay ajustes que solo valen en ciertas carpetas o con ciertos
        // servidores. Vacía, borra las que hubiera. Con varias claves borraría de más.
        if mine.iter().any(|(k, _)| header(k)) && headers.iter().all(|h| h.0 == headers[0].0) {
            mine.retain(|(k, _)| !header(k));
            mine.push((headers[0].0.clone(), String::new()));
            mine.extend(headers);
        }
        let _ = self.mine.set(mine);
        Ok(part)
    }

    /// Lo que también vale para los pasos y para mirar la copia, sin nada que pueda llevar una credencial. Lo de fuera
    /// solo recibe cómo se escriben los archivos, y no publica: quien lo prueba no es quien decide qué se publica.
    pub fn given(&self, external: bool) -> Settings {
        let mine = self.mine.get().into_iter().flatten();
        let fits = |k: &str, v: &str| if external { shape(k) } else { !private(k, v) && !k.starts_with("url.") };
        let mut out: Settings = mine.filter(|(k, v)| fits(k, v)).cloned().collect();
        out.extend(gate(external));
        if external {
            // Tampoco escribiendo la dirección, tal cual o como la tienes tú, pero sin el usuario: puede ser un token, y esto
            // llega a su código. No es una jaula: un programa que se empeñe puede dar un rodeo.
            let written = |what: &str| {
                let key = self.remote_name().map(|n| format!("remote.{n}.{what}")).unwrap_or_default();
                let all = self.read(&["config", "--get-all", &key]).unwrap_or_default();
                all.lines().map(|u| self.absolute(u.trim())).collect::<Vec<_>>()
            };
            let known = [self.urls(&[]), self.urls(&["--push"]), written("url"), written("pushurl")].concat();
            let known: BTreeSet<String> = known.iter().map(|u| hide_login(u).trim_end_matches(".git").into()).collect();
            out.extend(known.into_iter().map(|u| (format!("url.{NOWHERE}.pushinsteadof"), u)));
        }
        out
    }

    /// Prepara el almacén. En el mismo disco comparte los archivos con tu repositorio y apenas ocupa.
    fn prepare(&self, stop: Stop) -> Result<(), String> {
        let part = self.learn()?;
        // Sin HEAD son restos de un borrado a medias, y sin los del primer día no se sabe qué ajustes cambió un paso.
        if !["HEAD", BASE].iter().all(|f| self.mirror.join(f).is_file()) {
            let parent = self.mirror.parent().unwrap_or(&self.mirror);
            let tmp = self.mirror.with_extension("tmp");
            let clear = |p: &Path| {
                super::envs::remove(p).map_err(|e| format!("No pude quitar los restos de {}: {e}", p.display()))
            };
            clear(&tmp)?;
            let mut c = git(parent)?;
            c.args(["clone", "--bare", "--template="]);
            // Una copia parcial no puede dar lo que no tiene: ahí se copia lo que haya.
            if part.is_empty() && !linkable(&self.common, parent) {
                // Sin enlaces, Git copiaría los objetos uno a uno, y en un disco externo cada uno puede ocupar un bloque
                // de 1 MB. Así va todo en un paquete, y lo que llegue después también.
                c.args(["--no-local", "-c", "fetch.unpackLimit=1"]);
            }
            c.arg(&self.common).arg(&tmp);
            ask(&mut c, NETWORK * 3, stop)?;
            clear(&self.mirror)?;
            fs::rename(&tmp, &self.mirror).map_err(|e| format!("No pude preparar el almacén de Maestro: {e}"))?;
        }
        self.adopt(&part, stop)
    }

    /// Deja los ajustes del almacén como el primer día, y su `origin` en el servidor. Recién copiado es tu carpeta, y un
    /// paso que hiciera `git push` escribiría en ella. Cada vez, porque un paso pudo cambiarlos: lo que haga una versión
    /// no puede decidir lo que hace otra.
    fn adopt(&self, part: &[(String, String)], stop: Stop) -> Result<(), String> {
        let (base, config) = (self.mirror.join(BASE), self.mirror.join("config"));
        let fail = |e: io::Error| format!("No pude guardar en {}: {e}", self.mirror.display());
        if !base.is_file() {
            let _ = self.own(&["config", "--remove-section", "remote.origin"], LOCAL, stop);
            // Tus ramas sirven para no volver a descargar lo que ya tienes. Con su nombre, un `git push origin main`
            // publicaría la tuya de hoy, y no la versión que se ejecuta.
            self.fetch(".", &["+refs/heads/*:refs/maestro/tuyas/*"], stop)?;
            self.fetch(".", &["+refs/maestro/ninguna/*:refs/heads/*"], stop)?;
            // Y las del servidor que ya tuvieras, aparte: con un `fetch` a medida, entre ellas puede haber un Pull Request, y
            // lo que está en `origin` se da por propio.
            if let Some(name) = self.remote_name() {
                let refs = format!("+refs/remotes/{name}/*:refs/maestro/remotas/*");
                let _ = self.fetch(&self.common.to_string_lossy(), &[&refs], stop);
            }
            self.own(&["pack-refs", "--all"], LOCAL, stop)?;
            fs::copy(&config, &base).map_err(fail)?;
        }
        let mut text = fs::read_to_string(&base).map_err(fail)?;
        let (urls, push) = (self.urls(&[]), self.urls(&["--push"]));
        if !urls.is_empty() {
            text.push_str("[remote \"origin\"]\n\tfetch = +refs/heads/*:refs/remotes/origin/*\n");
            // Hay quien publica en otro sitio, o en ninguno para no hacerlo por error. Escrito aquí solo vale para este
            // proyecto: un paso puede publicar también otro repositorio, con su propio `origin`. Con otro nombre, porque puede
            // ser la misma de la que se descarga, y así se corta una sin la otra.
            let push = if push == urls { Vec::new() } else { push };
            let push = push.iter().map(|u| format!("{ALIAS}{}", hide_login(u)));
            let all = urls.iter().map(|u| ("url", hide_login(u))).chain(push.map(|u| ("pushurl", u)));
            for (k, v) in all.chain(part.iter().map(|(k, v)| (k.as_str(), v.clone()))) {
                let v = v.replace('\\', "\\\\").replace('"', "\\\"");
                text.push_str(&format!("\t{k} = \"{v}\"\n"));
            }
        }
        if fs::read_to_string(&config).unwrap_or_default() != text {
            let tmp = self.mirror.join("config.nuevo");
            fs::write(&tmp, text).and_then(|()| crate::store::put(&tmp, &config)).map_err(fail)?;
        }
        Ok(())
    }

    fn fetch(&self, from: &str, refs: &[&str], stop: Stop) -> Result<(), String> {
        // La dirección la pone el repositorio: sin `--`, una que empiece por guion sería una orden para Git.
        // Con una copia superficial (`--depth 1`), sin `--update-shallow` Git no trae lo nuevo y dice que todo fue bien.
        // Con las etiquetas: hay programas que calculan su versión con ellas.
        let mut args = vec!["fetch", "--quiet", "--no-write-fetch-head", "--prune", "--update-shallow"];
        args.extend(["--", from]);
        args.extend(refs);
        let out = capture(self.ours()?.args(&args), NETWORK, stop)?;
        // En Windows y macOS no caben dos ramas que solo cambian en mayúsculas. Desde Git 2.51.1 acaba con error, pero
        // trae todo menos una de las dos. La elegida va aparte, y sin ella no vale.
        let clash = out.stderr.contains("case-insensitive filesystem") && !out.stderr.contains(CHOSEN);
        if out.ok || clash { Ok(()) } else { Err(online(&out.stderr)) }
    }

    /// Lo que hay en el servidor. `also` se trae aparte: en Windows, `Login` y `login` acabarían en el mismo archivo.
    fn fetch_remote(&self, also: Option<&str>, stop: Stop) -> Result<(), String> {
        let url = self.url().ok_or("Este repositorio no tiene un remoto llamado «origin».")?;
        let chosen = also.map(|name| format!("+refs/heads/{name}:{CHOSEN}"));
        let refs: Vec<&str> = ["+refs/heads/*:refs/remotes/origin/*"].into_iter().chain(chosen.as_deref()).collect();
        self.fetch(&url, &refs, stop)?;
        // Perder la marca solo hace que la lista parezca más vieja.
        let _ = fs::write(self.mirror.join(FRESH), "");
        Ok(())
    }

    fn fetched(&self) -> Option<i64> {
        let own = fs::metadata(self.mirror.join(FRESH));
        let when = own.or_else(|_| fs::metadata(self.common.join("FETCH_HEAD"))).and_then(|m| m.modified()).ok()?;
        Some(when.duration_since(UNIX_EPOCH).ok()?.as_secs() as i64)
    }

    fn tips(&self, own: bool, refs: &[&str]) -> Result<Vec<(String, Tip, Option<PathBuf>)>, String> {
        let format = "--format=%(refname)%00%(objectname)%00%(committerdate:unix)%00%(authorname)%00%(contents:subject)%00%(worktreepath)%00%(symref)";
        let args: Vec<&str> = ["for-each-ref", format].into_iter().chain(refs.iter().copied()).collect();
        let out = if own { self.own(&args, LOCAL, None)? } else { self.read(&args)? };
        let line = |l: &str| {
            let f: Vec<&str> = l.split('\0').collect();
            let [name, sha, when, author, subject, tree, link] = f[..] else { return None };
            let tip = Tip {
                sha: sha.into(),
                subject: subject.into(),
                author: author.into(),
                when: when.parse().unwrap_or(0),
            };
            link.is_empty().then(|| (name.into(), tip, Some(tree).filter(|t| !t.is_empty()).map(PathBuf::from)))
        };
        Ok(out.lines().filter_map(line).collect())
    }

    /// La rama de la que sale lo demás: la que marca el remoto o, si no, la primera conocida.
    fn main(&self, branches: &[Branch]) -> Option<String> {
        let has = |n: &str| branches.iter().any(|b| b.name == n);
        self.head().filter(|h| has(h)).or_else(|| TRUNKS.iter().find(|n| has(n)).map(|n| (*n).into()))
    }

    fn head(&self) -> Option<String> {
        let r = self.remote_name()?;
        let out = self.read(&["symbolic-ref", "--short", &format!("refs/remotes/{r}/HEAD")]).ok()?;
        out.trim().strip_prefix(&format!("{r}/")).map(String::from)
    }

    /// Hay programas que se comparan con `main` por su nombre. En la copia es la del servidor: si fuera la tuya, un
    /// `git push origin main` la publicaría. La que tiene abierta una copia en marcha no se toca, y una parada la suelta:
    /// Git no deja abrirla en dos sitios.
    fn trunks(&self, stop: Stop) {
        const FAR: &str = "refs/remotes/origin";
        let remote = self.remote_name().filter(|_| self.url().is_some());
        let yours = remote.as_ref().map_or("refs/heads".into(), |r| format!("refs/remotes/{r}"));
        let list = |own: bool, from: &str| -> HashMap<String, String> {
            let args = ["for-each-ref", "--format=%(objectname) %(refname)", from];
            let out = if own { self.own(&args, LOCAL, stop) } else { self.read(&args) }.unwrap_or_default();
            let line = |l: &str| l.split_once(' ').map(|(sha, name)| (name.to_string(), sha.to_string()));
            out.lines().filter_map(line).collect()
        };
        let there = list(false, &yours);
        let mut names: BTreeSet<String> = self.head().into_iter().chain(TRUNKS.map(String::from)).collect();
        // La más nueva de las dos: la que descargó Maestro o la que trajiste tú a tu carpeta.
        let mut here = HashMap::new();
        if remote.is_some() {
            here = list(true, FAR);
            // Si el servidor ya contestó y no la tiene, no se da por suya: puede que la quitaran.
            let asked = self.mirror.join(FRESH).is_file();
            let newer = |n: &&String| match (here.get(&format!("{FAR}/{n}")), there.get(&format!("{yours}/{n}"))) {
                (Some(a), Some(b)) => a != b && self.both(&["merge-base", "--is-ancestor", a, b]).is_ok(),
                (a, b) => a.is_none() && b.is_some() && !asked,
            };
            let refs: Vec<String> = names.iter().filter(newer).map(|n| format!("+{yours}/{n}:{FAR}/{n}")).collect();
            let refs: Vec<&str> = refs.iter().map(String::as_str).collect();
            if !refs.is_empty() && self.fetch(&self.common.to_string_lossy(), &refs, stop).is_ok() {
                here = list(true, FAR);
            }
        }
        let far = |n: &String| here.contains_key(&format!("{FAR}/{n}"));
        names.retain(|n| far(n) || there.contains_key(&format!("{yours}/{n}")));
        let mine = ["for-each-ref", "--format=%(refname)%00%(objectname)%00%(worktreepath)", "refs/heads"];
        let Ok(mine) = self.own(&mine, LOCAL, stop) else { return };
        let used: Vec<_> = super::envs::envs().into_iter().filter(|e| e.busy || e.held).collect();
        for line in mine.lines() {
            let f: Vec<&str> = line.split('\0').collect();
            let [name, sha, tree] = f[..] else { continue };
            if used.iter().any(|e| tree.ends_with(&format!("/{}", e.name))) {
                names.remove(name.trim_start_matches("refs/heads/"));
            } else if !tree.is_empty() {
                let free = ["update-ref", "--no-deref", "HEAD", sha];
                let _ = git(Path::new(tree)).and_then(|mut c| ask(c.args(free), LOCAL, stop));
            }
        }
        // Las que solo tiene tu carpeta también sirven para comparar.
        let (server, folder): (Vec<_>, Vec<_>) = names.into_iter().partition(far);
        for (names, from, at) in [(server, FAR, ".".into()), (folder, &*yours, self.common.to_string_lossy())] {
            let refs: Vec<String> = names.iter().map(|n| format!("+{from}/{n}:refs/heads/{n}")).collect();
            if !refs.is_empty() {
                // Sin ella la versión se ejecuta igual.
                let _ = self.fetch(&at, &refs.iter().map(String::as_str).collect::<Vec<_>>(), stop);
            }
        }
    }

    fn branches(&self) -> Result<Vec<Branch>, String> {
        let current = self.read(&["symbolic-ref", "--quiet", "--short", "HEAD"]).unwrap_or_default();
        let mut map: HashMap<String, Branch> = HashMap::new();
        let new = |name: &str| Branch {
            name: name.into(),
            local: None,
            remote: None,
            current: name == current.trim(),
            worktree: None,
            ahead: 0,
            behind: 0,
        };
        for (name, tip, tree) in self.tips(false, &["refs/heads"])? {
            let Some(name) = name.strip_prefix("refs/heads/") else { continue };
            let b = map.entry(name.into()).or_insert_with(|| new(name));
            (b.local, b.worktree) = (Some(tip), tree);
        }
        // Lo último que descargó Maestro; si aún no descargó nada, lo que sepa tu repositorio.
        let own = self.mirror.join(FRESH).is_file();
        let remote = if own { Some("origin".into()) } else { self.remote_name() };
        if let Some(remote) = remote {
            let prefix = format!("refs/remotes/{remote}/");
            for (name, tip, _) in self.tips(own, &[&prefix])? {
                let Some(name) = name.strip_prefix(&prefix) else { continue };
                map.entry(name.into()).or_insert_with(|| new(name)).remote = Some(tip);
            }
        }
        let mut list: Vec<Branch> = map.into_values().collect();
        for b in &mut list {
            if let (Some(l), Some(r)) = (&b.local, &b.remote)
                && l.sha != r.sha
            {
                (b.ahead, b.behind) = self.distance(&l.sha, &r.sha);
            }
        }
        let when = |b: &Branch| b.local.iter().chain(&b.remote).map(|t| t.when).max().unwrap_or(0);
        list.sort_by(|a, b| when(b).cmp(&when(a)).then_with(|| a.name.cmp(&b.name)));
        Ok(list)
    }

    fn distance(&self, local: &str, remote: &str) -> (u32, u32) {
        let out = self.both(&["rev-list", "--left-right", "--count", &format!("{local}...{remote}")]);
        let n: Vec<u32> = out.unwrap_or_default().split_whitespace().filter_map(|n| n.parse().ok()).collect();
        if let [ahead, behind] = n[..] { (ahead, behind) } else { (0, 0) }
    }

    /// El identificador del contenido de un archivo en una versión, sin tener que extraerla.
    pub fn blob(&self, sha: &str, path: &str) -> String {
        let at = format!("{sha}:{}", path.replace('\\', "/"));
        self.own(&["rev-parse", "--verify", "--quiet", &at], LOCAL, None).unwrap_or_default().trim().into()
    }

    fn describe(&self, sha: &str) -> Result<Tip, String> {
        let out = self.own(&["show", "-s", "--format=%H%x00%ct%x00%an%x00%s", sha], LOCAL, None)?;
        let f: Vec<&str> = out.trim_end().split('\0').collect();
        let [sha, when, author, subject] = f[..] else { return Err("Git no reconoce esa versión.".into()) };
        Ok(Tip { sha: sha.into(), subject: subject.into(), author: author.into(), when: when.parse().unwrap_or(0) })
    }

    /// Un commit con lo que hay sin confirmar en `tree`, escrito en el almacén de Maestro.
    /// Usa un índice temporal: ni el tuyo, ni tus archivos, ni tus ramas cambian.
    fn snapshot(&self, tree: &Path, head: &str, notes: &mut Notes, stop: Stop) -> Result<String, String> {
        static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let index = self.mirror.join(format!("maestro-indice-{}-{n}", std::process::id()));
        let there = |args: &[&str]| -> Result<String, String> {
            let mut c = git(tree)?;
            c.env("GIT_INDEX_FILE", &index).env("GIT_OBJECT_DIRECTORY", self.mirror.join("objects"));
            // Git LFS también guarda lo que añade, y si no se le dice nada, en tu carpeta.
            c.arg("-c").arg(format!("lfs.storage={}", self.mirror.join("lfs").display())).args(args);
            ask(&mut c, NETWORK, stop)
        };
        // Lo que Git ignora no entra con `add --all`, aunque lo añadieras a propósito.
        let mut c = git(tree)?;
        let forced = ask(
            c.args(["diff", "--cached", "--name-only", "--no-renames", "--diff-filter=A", "-z", head]),
            LOCAL,
            stop,
        )?;
        let there_is = |p: &&str| !p.is_empty() && tree.join(p).symlink_metadata().is_ok();
        let forced: Vec<&str> = forced.split('\0').filter(there_is).collect();
        let force = |some: &[&str]| there(&[&["--literal-pathspecs", "add", "--force", "--"], some].concat()).map(drop);
        let id = there(&["read-tree", head])
            .and_then(|_| there(&["add", "--all"]))
            .and_then(|_| forced.chunks(100).try_for_each(force))
            .and_then(|_| there(&["write-tree"]));
        let _ = fs::remove_file(&index);
        let _ = fs::remove_file(index.with_extension("lock"));
        let id = id?;
        let new = self.own(&["diff-tree", "-r", "-z", "--diff-filter=A", head, id.trim()], LOCAL, stop)?;
        let mut new = new.split('\0');
        while let (Some(what), Some(path)) = (new.next(), new.next()) {
            if what.starts_with(":000000 160000") {
                notes.push(format!(
                    "«{path}» tiene su propio repositorio de Git, y en la copia esa carpeta está vacía."
                ));
            }
        }
        let mut c = git(&self.mirror)?;
        c.args(["commit-tree", id.trim(), "-p", head, "-m", "Con los cambios sin confirmar"]);
        for who in ["AUTHOR", "COMMITTER"] {
            c.env(format!("GIT_{who}_NAME"), "Maestro").env(format!("GIT_{who}_EMAIL"), "maestro@localhost");
        }
        Ok(ask(&mut c, LOCAL, stop)?.trim().into())
    }

    /// Lo que un código de fuera cambia y se ejecutaría al instalar o arrancar.
    fn touched(&self, sha: &str) -> Vec<String> {
        const SHOWN: usize = 40;
        let base = self.branches().ok().and_then(|b| self.main(&b));
        let diff = |b: String| {
            self.own(&["diff", "--name-only", &format!("refs/remotes/origin/{b}...{sha}")], LOCAL, None).ok()
        };
        // Callar aquí parecería decir que no cambia nada.
        let Some(out) = base.and_then(diff) else {
            return vec!["No pude compararlo con la rama principal.".into()];
        };
        let mut list: Vec<String> = out.lines().filter(|p| runs(p)).map(String::from).collect();
        let more = list.len().saturating_sub(SHOWN);
        if more > 0 {
            list.truncate(SHOWN);
            list.push(format!("… y {more} más"));
        }
        list
    }

    /// Trae al almacén lo elegido y dice exactamente qué es.
    pub fn resolve(&self, source: &Source, stop: Stop) -> Result<(Version, Notes), String> {
        let _turn = turn(&self.mirror, stop)?;
        self.prepare(stop)?;
        let mut notes = Notes::new();
        let slug = self.url().as_deref().and_then(slug);
        let page = |what: String| slug.as_ref().map(|s| format!("https://github.com/{s}/{what}"));
        let version = |label: String, kind: &str, tip: Tip, url| Version {
            label,
            kind: kind.into(),
            sha: tip.sha,
            subject: tip.subject,
            author: tip.author,
            when: tip.when,
            url,
            changes: 0,
            external: false,
            touched: Vec::new(),
        };
        match source {
            Source::Remote { name } => {
                let online = self.fetch_remote(Some(name), stop);
                let gone = online.as_ref().is_err_and(|e| e.contains(&format!("remote ref refs/heads/{name}")));
                if gone {
                    // Pedir una rama que ya no está hace fallar lo demás.
                    let _ = self.fetch_remote(None, stop);
                }
                if stopped(stop) {
                    return Err(STOPPED.into());
                }
                if gone {
                    return Err(format!("La rama «{name}» ya no existe en el remoto. Elige otra."));
                }
                let kept = format!("refs/remotes/origin/{name}");
                let tip = self.describe(if online.is_ok() { CHOSEN } else { &kept });
                // Con su nombre exacto: en Windows, preguntar por `Login` también encuentra `login`.
                let same = || self.own(&["for-each-ref", "--format=%(refname)", &kept], LOCAL, None);
                match (online, tip) {
                    (Ok(()), tip) => Ok((version(name.clone(), "Remota", tip?, page(format!("tree/{name}"))), notes)),
                    (Err(e), Ok(tip))
                        if self.mirror.join(FRESH).is_file() && same().is_ok_and(|r| r.lines().any(|r| r == kept)) =>
                    {
                        notes.push(format!("{e} Uso lo último que descargué; puede que ya haya algo más nuevo."));
                        Ok((version(name.clone(), "Remota", tip, None), notes))
                    }
                    (Err(e), _) => Err(e),
                }
            }
            Source::Local { name, dirty } => {
                let from = self.common.to_string_lossy().into_owned();
                // Siempre la misma: con el nombre de la rama, `fix` no dejaría sitio después a `fix/login`.
                let kept = "refs/maestro/rama";
                let there =
                    || self.read(&["rev-parse", "--verify", "--quiet", &format!("refs/heads/{name}^{{commit}}")]);
                there().map_err(|_| format!("No encuentro la rama «{name}» en tu repositorio. Elige otra."))?;
                self.fetch(&from, &[&format!("+refs/heads/{name}:{kept}")], stop)?;
                let tip = self.describe(kept)?;
                // Que Git termine bien no garantiza que la trajera.
                if there()?.trim() != tip.sha {
                    return Err(format!("No pude traer lo último de «{name}». Vuelve a intentarlo."));
                }
                let mut v = version(name.clone(), "Local", tip, None);
                let branch = self.branches()?.into_iter().find(|b| b.name == *name);
                let (behind, tree) = branch.map_or((0, None), |b| (b.behind, b.worktree.filter(|t| t.is_dir())));
                if *dirty && tree.is_none() {
                    notes.push(format!(
                        "«{name}» no está abierta en ninguna carpeta, así que no hay cambios sin confirmar que incluir."
                    ));
                }
                if behind > 0 {
                    notes.push(format!(
                        "Tu rama local va {} por detrás de la remota.",
                        count(behind as usize, "commit")
                    ));
                }
                if let Some(tree) = tree {
                    let state = status(&tree)?;
                    if *dirty && state.conflicts > 0 {
                        return Err(format!(
                            "En {} hay {} con conflictos sin resolver. Resuélvelos o ejecuta la rama sin los cambios sin confirmar.",
                            tree.display(),
                            count(state.conflicts, "archivo")
                        ));
                    }
                    if *dirty && state.changes > 0 {
                        let sha = self.snapshot(&tree, &v.sha, &mut notes, stop)?;
                        (v.sha, v.changes) = (sha, state.changes);
                    } else if state.changes > 0 {
                        let n = count(state.changes, "archivo");
                        notes
                            .push(format!("En {} hay {n} sin confirmar. No entran en esta ejecución.", tree.display()));
                    }
                }
                Ok((v, notes))
            }
            Source::Pull { number } => {
                let url = self.url().ok_or("Este repositorio no tiene un remoto donde buscar Pull Requests.")?;
                self.fetch_remote(None, stop)?;
                let kept = format!("refs/maestro/pr/{number}");
                self.fetch(&url, &[&format!("+refs/pull/{number}/head:{kept}")], stop).map_err(|e| {
                    if e.starts_with("Git dice") {
                        format!("No encuentro el Pull Request {number} en este repositorio.")
                    } else {
                        e
                    }
                })?;
                let tip = self.describe(&kept)?;
                let info = slug.as_ref().and_then(|s| pull(s, *number).ok());
                // Sin datos de GitHub, solo se da por propio lo que coincide con una rama del repositorio.
                let ours = self.own(&["for-each-ref", "--points-at", &tip.sha, "refs/remotes/origin"], LOCAL, None)?;
                let mut v = version(format!("PR {number}"), "Pull Request", tip, page(format!("pull/{number}")));
                v.external = info.as_ref().map_or(ours.trim().is_empty(), |p| p.external);
                if let Some(p) = info {
                    v.label = format!("PR {number} · {}", p.branch);
                    (v.subject, v.author) = (p.title, p.author);
                }
                if v.external {
                    v.touched = self.touched(&v.sha);
                }
                Ok((v, notes))
            }
            Source::Commit { sha } => {
                if sha.len() < 7 || sha.len() > 40 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err("Un commit se escribe con entre 7 y 40 cifras hexadecimales.".into());
                }
                let missing = format!("No encuentro el commit {sha} en este proyecto.");
                let find = || self.both(&["rev-parse", "--verify", "--quiet", &format!("{sha}^{{commit}}")]);
                let full = find().or_else(|_| self.fetch_remote(None, stop).and_then(|_| find()));
                if stopped(stop) {
                    return Err(STOPPED.into());
                }
                let full = full.map_err(|_| missing.clone())?.trim().to_string();
                if self.describe(&full).is_err() {
                    self.fetch(&self.common.to_string_lossy(), &[&format!("+{full}:refs/maestro/commit")], stop)
                        .map_err(|e| if e == STOPPED { e } else { missing })?;
                }
                let v = version(full[..7].into(), "Commit", self.describe(&full)?, page(format!("commit/{full}")));
                // Un commit suelto puede venir de cualquier parte: se da por propio si está en alguna rama.
                let some = |o: Result<String, String>| o.is_ok_and(|o| !o.trim().is_empty());
                let published = || some(self.both(&["for-each-ref", "--contains", &full, "refs/remotes/origin"]));
                let ours = published()
                    || some(self.read(&["for-each-ref", "--contains", &full, "refs/heads"]))
                    // Quizá se publicó después de la última consulta.
                    || (self.fetch_remote(None, stop).is_ok() && published());
                if stopped(stop) {
                    return Err(STOPPED.into());
                }
                let touched = if ours { Vec::new() } else { self.touched(&full) };
                Ok((Version { external: !ours, touched, ..v }, notes))
            }
        }
    }

    /// Escribe una versión. Encuentra lo que Git LFS guarda en tu carpeta y aún no publicaste, y lo que `snapshot` dejó en el
    /// almacén, aunque lo tengas puesto en otro sitio. Lo de fuera no recibe los filtros de tu proyecto, que pueden
    /// descifrar, ni tus credenciales: él elige de dónde descarga LFS.
    fn write(&self, dir: &Path, external: bool, args: &[&OsStr], stop: Stop) -> Result<bool, String> {
        let mut c = git(dir)?;
        let both = [&self.common, &self.mirror].map(|d| d.join("objects"));
        // Con el separador en la ruta no se pueden juntar.
        let both = env::join_paths(&both).unwrap_or_else(|_| both[0].clone().into());
        c.env("GIT_ALTERNATE_OBJECT_DIRECTORIES", both);
        match self.mine.get().filter(|_| !external) {
            Some(all) => give(&mut c, all, true),
            None => give(&mut c, &self.given(external), true),
        }
        let out = capture(c.args(args), NETWORK, stop)?;
        if out.ok { Ok(out.stderr.contains("external filter")) } else { Err(explain(&out.stderr)) }
    }

    /// Pone una versión en una copia de trabajo de Maestro. Lo que hubiera ahí se descarta, salvo `keep`. Dice si tuvo
    /// que crearla: entonces no queda nada.
    pub fn place(&self, dir: &Path, v: &Version, keep: &[String], stop: Stop) -> Result<(bool, Notes), String> {
        let _turn = turn(&self.mirror, stop)?;
        let sha = v.sha.as_str();
        // De una copia parcial, lo que falte lo trae antes Maestro: lo de fuera se escribe sin tus credenciales.
        if v.external && self.own(&["config", "--get", "remote.origin.promisor"], LOCAL, stop).is_ok() {
            let empty = self.own(&["hash-object", "-t", "tree", "--stdin"], LOCAL, stop)?;
            self.own(&["diff", "--shortstat", "--no-ext-diff", "--no-textconv", empty.trim(), sha], NETWORK, stop)?;
        }
        let data = || {
            let link = fs::read_to_string(dir.join(".git")).unwrap_or_default();
            link.trim().strip_prefix("gitdir: ").map(|d| dir.join(d)).filter(|d| d.is_dir())
        };
        let how: Settings =
            self.given(v.external).into_iter().filter(|(k, _)| shape(k) || k.starts_with("filter.")).collect();
        // Un resumen: la orden de un filtro puede llevar su clave, y el almacén lo leen también las versiones de fuera.
        let how: String = Sha256::digest(format!("{how:?}")).iter().map(|b| format!("{b:02x}")).collect();
        let done = |new: bool, failed: bool| {
            // Perderlo solo hace que se vuelva a escribir todo.
            let _ = data().map(|d| fs::write(d.join(HOW), &how));
            let text = "Un filtro de Git de este proyecto no funcionó en la copia: los archivos que lo usan están como se guardan en el repositorio, quizá cifrados.";
            (new, failed.then(|| text.into()).into_iter().collect())
        };
        // Git la marca así mientras la crea: si sigue marcada, se cortó y no está entera.
        if let Some(data) = data().filter(|d| !d.join("locked").exists()) {
            unlock(&data);
            if fs::read_to_string(data.join(HOW)).unwrap_or_default() != how {
                // Con otros ajustes, lo que no cambia entre versiones también se escribe distinto, y Git no lo mira.
                let _ = fs::remove_file(data.join("index"));
            }
        } else {
            super::envs::remove(dir).map_err(|e| {
                format!("No pude quitar los restos de {}. Quizá haya un archivo abierto ahí: {e}", dir.display())
            })?;
            self.own(&["worktree", "prune"], LOCAL, stop)?;
            // Dos veces: una sola no vale si esa marca es de una copia con el mismo nombre que ya no está.
            let args = ["worktree", "add", "--force", "--force", "--detach"].map(OsStr::new);
            let args = [&args[..], &[dir.as_os_str(), OsStr::new(sha)]].concat();
            let failed = self.write(&self.mirror, v.external, &args, stop)?;
            self.trunks(stop);
            return Ok(done(true, failed));
        }
        if cfg!(windows) {
            let keep: Vec<PathBuf> = keep.iter().map(|k| dir.join(k)).collect();
            cut_links(dir, &keep).map_err(|e| format!("No pude limpiar {}: {e}", dir.display()))?;
        }
        let args = ["checkout", "--quiet", "--force", "--detach", sha].map(OsStr::new);
        let failed = self.write(dir, v.external, &args, stop)?;
        self.trunks(stop);
        let mut c = git(dir)?;
        c.args(["clean", "-ffdxq"]);
        for k in keep {
            // Es un patrón, y en `app/[id]` los corchetes son parte del nombre.
            let own = |c: char| "[*?".contains(c).then_some('\\').into_iter().chain([c]);
            c.args(["-e", &format!("/{}", k.replace('\\', "/").chars().flat_map(own).collect::<String>())]);
        }
        ask(&mut c, NETWORK, stop).map(|_| done(false, failed))
    }

    /// Suelta lo que ya no usa ninguna copia de trabajo. Si nadie lo usa, el almacén entero: se rehace solo.
    pub fn sweep(mirror: &Path, unused: impl FnOnce() -> bool) {
        let Ok(_turn) = turn(mirror, None) else { return };
        if unused() {
            // Apartado antes: a medio borrar seguiría pareciendo un almacén.
            let gone = mirror.with_extension("tmp");
            let _ = super::envs::remove(&gone);
            let _ = fs::rename(mirror, &gone);
            let _ = super::envs::remove(&gone);
            return;
        }
        // Cada ejecución con cambios sin confirmar guarda aquí esos archivos. Lo reciente puede ser de otra que empieza.
        for args in [["worktree", "prune"], ["prune", "--expire=1.hour.ago"]] {
            let _ = git(mirror).and_then(|mut c| ask(c.args(args), NETWORK, None));
        }
        // Los de Git LFS no los mira Git. Si vuelven a hacer falta, salen otra vez de tu carpeta o del servidor.
        if let Some(limit) = SystemTime::now().checked_sub(Duration::from_secs(7 * 24 * 60 * 60)) {
            forget(&mirror.join("lfs/objects"), limit);
        }
    }
}

/// Borra los archivos anteriores a `limit`.
fn forget(dir: &Path, limit: SystemTime) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            forget(&e.path(), limit);
        } else if e.metadata().and_then(|m| m.modified()).is_ok_and(|m| m < limit) {
            let _ = fs::remove_file(e.path());
        }
    }
}

/// ¿Están en la copia tal como en su versión? Lo que trajo o cambió otro paso no se ve al mirar solo el commit.
pub(super) fn untouched(dir: &Path, given: &[(String, String)], inputs: &[String], outputs: &[String]) -> bool {
    let list = |how: &str, l: &[String]| -> Vec<String> {
        l.iter().map(|p| format!(":({how}){}", p.replace('\\', "/"))).collect()
    };
    let which = [list("literal", inputs), list("exclude,literal", outputs)].concat();
    let args = ["status", "--porcelain", "--ignored", "--untracked-files=normal", "--"];
    clean(dir, given, args.iter().map(|a| a.to_string()).chain(which))
}

/// ¿Siguen como en su versión los archivos de esas carpetas que ya vienen en ella? Al volver a prepararla se deshará
/// cualquier cambio en ellos.
pub(super) fn intact(dir: &Path, given: &[(String, String)], places: &[String]) -> bool {
    let which = places.iter().map(|p| format!(":(literal){}", p.replace('\\', "/")));
    let args = ["status", "--porcelain", "--untracked-files=no", "--"];
    clean(dir, given, args.iter().map(|a| a.to_string()).chain(which))
}

/// ¿No dice nada Git? Con los ajustes con los que se escribió: sin ellos vería cambios donde no los hay.
fn clean(dir: &Path, given: &[(String, String)], args: impl Iterator<Item = String>) -> bool {
    let out = git(dir).and_then(|mut c| {
        give(&mut c, given, true);
        ask(c.args(args), LOCAL, None)
    });
    out.is_ok_and(|out| out.is_empty())
}

/// Los ajustes para los pasos que recogen lo de una ejecución anterior. Que lo de fuera no publique no depende de que tu
/// carpeta siga ahí.
pub(super) fn given(path: &Path, external: bool) -> Settings {
    let repo = Repo::open(path).and_then(|r| r.learn().map(|_| r));
    repo.map_or_else(|_| gate(external), |r| r.given(external))
}

/// A dónde lleva `git push origin`. Lo tuyo, a donde publicas; lo de fuera, a ningún sitio y en ningún repositorio.
fn gate(external: bool) -> Settings {
    let to = |k: &str, v: &str| (k.to_string(), v.to_string());
    match external {
        true => vec![to("remote.origin.pushurl", NOWHERE), to(&format!("url.{NOWHERE}/.insteadof"), ALIAS)],
        false => vec![to("url..insteadof", ALIAS)],
    }
}

#[derive(Default)]
struct Status {
    changes: usize,
    conflicts: usize,
}

fn status(dir: &Path) -> Result<Status, String> {
    let out = ask(git(dir)?.args(["status", "--porcelain", "--untracked-files=normal"]), LOCAL, None)?;
    let clash = |l: &&str| ["DD", "AU", "UD", "UA", "DU", "AA", "UU"].contains(&l.get(..2).unwrap_or_default());
    Ok(Status { changes: out.lines().count(), conflicts: out.lines().filter(clash).count() })
}

fn count(n: usize, what: &str) -> String {
    if n == 1 { format!("1 {what}") } else { format!("{n} {what}s") }
}

/// Archivos que deciden qué se ejecuta al instalar dependencias o al arrancar.
fn runs(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_lowercase();
    let known = [
        "package.json",
        "package-lock.json",
        "yarn.lock",
        "pnpm-lock.yaml",
        "pom.xml",
        "pyproject.toml",
        "uv.lock",
        "poetry.lock",
        "setup.py",
        "setup.cfg",
        "conftest.py",
        "makefile",
        "dockerfile",
        "cargo.toml",
        "build.rs",
        "gemfile",
    ];
    known.contains(&name.as_str())
        || [
            "requirements",
            "vite.config",
            "mvnw",
            "gradle",
            "build.gradle",
            "docker-compose",
            "compose",
            ".env",
            ".npmrc",
        ]
        .iter()
        .any(|p| name.starts_with(p))
        || [".sh", ".ps1", ".bat", ".cmd"].iter().any(|e| name.ends_with(e))
        || path.starts_with(".mvn/")
}

/// `dueño/proyecto`, de cualquiera de las formas en que se escribe una dirección de GitHub.
fn slug(url: &str) -> Option<String> {
    let rest = url.split_once("github.com")?.1.trim_start_matches([':', '/']);
    let mut parts = rest.trim_end_matches('/').split('/');
    let (owner, name) = (parts.next()?, parts.next()?);
    let name = name.strip_suffix(".git").unwrap_or(name);
    let fine = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || "-_.".contains(c));
    (fine(owner) && fine(name)).then(|| format!("{owner}/{name}"))
}

/// Entiende `12`, `#12` y el enlace de un Pull Request. El enlace tiene que ser de este repositorio.
pub fn pull_number(text: &str, repo: Option<&str>) -> Result<Option<u64>, String> {
    let t = text.trim();
    if let Some(at) = t.find("/pull/") {
        let number: String = t[at + 6..].chars().take_while(char::is_ascii_digit).collect();
        let same = slug(&t[..at]).is_some_and(|s| repo.is_some_and(|r| r.eq_ignore_ascii_case(&s)));
        return if same {
            Ok(number.parse().ok())
        } else {
            Err("Ese Pull Request es de otro repositorio. Abre la rutina que le corresponde.".into())
        };
    }
    let digits = t.strip_prefix('#').unwrap_or(t);
    // Seis cifras o más se parecen más a un commit que a un Pull Request.
    let number = digits.len() < 7 && !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
    Ok(if number { digits.parse().ok() } else { None })
}

pub fn overview(path: &Path) -> Result<Overview, String> {
    let repo = Repo::open(path)?;
    let branches = repo.branches()?;
    let there = |f: &str| repo.read(&["rev-parse", "--git-path", f]).is_ok_and(|p| path.join(p.trim()).exists());
    let pending = [
        ("MERGE_HEAD", "una fusión"),
        ("rebase-merge", "un rebase"),
        ("rebase-apply", "un rebase"),
        ("CHERRY_PICK_HEAD", "un cherry-pick"),
        ("BISECT_LOG", "un bisect"),
    ];
    Ok(Overview {
        name: repo.common.parent().map_or_else(|| file_name(path), file_name),
        slug: repo.url().as_deref().and_then(slug),
        remote: repo.remote_name().is_some(),
        changes: status(path).map_or(0, |s| s.changes),
        stashes: repo.read(&["stash", "list"]).map_or(0, |s| s.lines().count()),
        pending: pending.into_iter().find(|(f, _)| there(f)).map(|(_, what)| what),
        fetched: repo.fetched(),
        main: repo.main(&branches),
        branches,
    })
}

/// Cuántos archivos hay sin confirmar donde está abierta una rama.
pub fn changes(path: &Path, branch: &str) -> Result<usize, String> {
    let repo = Repo::open(path)?;
    let tree = repo.branches()?.into_iter().find(|b| b.name == branch).and_then(|b| b.worktree);
    tree.filter(|t| t.is_dir()).map_or(Ok(0), |t| status(&t).map(|s| s.changes))
}

/// Pregunta al remoto. Lo descargado va al almacén de Maestro, no a tu repositorio.
pub fn refresh(path: &Path) -> Result<(), String> {
    let repo = Repo::open(path)?;
    let _turn = turn(&repo.mirror, None)?;
    repo.prepare(None)?;
    repo.fetch_remote(None, None)
}

/// Los Pull Requests abiertos.
pub fn pulls(path: &Path) -> Result<Vec<Pull>, String> {
    let repo = Repo::open(path)?;
    let slug = repo.url().as_deref().and_then(slug).ok_or("Este proyecto no está en GitHub.")?;
    let list = api(&slug, "pulls?state=open&per_page=60")?;
    Ok(list.as_array().into_iter().flatten().filter_map(|v| read_pull(v, &slug)).collect())
}

fn pull(slug: &str, number: u64) -> Result<Pull, String> {
    read_pull(&api(slug, &format!("pulls/{number}"))?, slug)
        .ok_or_else(|| "GitHub no reconoce ese Pull Request.".into())
}

fn read_pull(v: &Value, slug: &str) -> Option<Pull> {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    // Si la copia de origen ya se borró, no hay forma de saber de quién era: se trata como ajena.
    let from = v["head"]["repo"]["full_name"].as_str().unwrap_or_default();
    Some(Pull {
        number: v["number"].as_u64()?,
        title: text(&v["title"]),
        author: text(&v["user"]["login"]),
        branch: text(&v["head"]["ref"]),
        draft: v["draft"].as_bool().unwrap_or(false),
        external: !from.eq_ignore_ascii_case(slug),
        updated: text(&v["updated_at"]),
        url: text(&v["html_url"]),
    })
}

/// Con `gh`, que ya tiene tu sesión y ve lo privado; sin él, como cualquier visitante.
fn api(slug: &str, what: &str) -> Result<Value, String> {
    let path = format!("repos/{slug}/{what}");
    let broken = "GitHub respondió algo que no entiendo.";
    if let Some(gh) = locate("gh", None) {
        let mut c = Command::new(gh);
        c.args(["api", &path]).env("GH_PROMPT_DISABLED", "1").env("NO_COLOR", "1");
        let out = capture(&mut c, Duration::from_secs(30), None)?;
        if out.ok {
            return serde_json::from_str(&out.stdout).map_err(|_| broken.into());
        }
    }
    let tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    let config = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(20))).https_only(true);
    let agent = ureq::Agent::new_with_config(config.tls_config(tls).build());
    let ask = agent.get(format!("https://api.github.com/{path}")).header("User-Agent", "maestro-toolbox").call();
    match ask {
        Ok(mut r) => serde_json::from_str(&r.body_mut().read_to_string().map_err(|_| broken)?).map_err(|_| broken.into()),
        Err(ureq::Error::StatusCode(_)) => Err(
            "GitHub no me deja ver los Pull Requests. Si el proyecto es privado, instala GitHub CLI y ejecuta «gh auth login». Mientras tanto puedes escribir el número del que buscas.".into(),
        ),
        Err(_) => Err("No hay conexión con GitHub.".into()),
    }
}

#[test]
fn lee_direcciones_y_numeros() {
    for u in ["https://github.com/ana/app.git", "git@github.com:ana/app.git", "https://x:y@github.com/ana/app/"] {
        assert_eq!(slug(u).as_deref(), Some("ana/app"), "{u}");
    }
    assert_eq!((slug("https://gitlab.com/ana/app"), slug("https://github.com/ana")), (None, None));
    assert_eq!(pull_number("#12", None), Ok(Some(12)));
    assert_eq!(pull_number(" https://github.com/Ana/app/pull/7/files ", Some("ana/app")), Ok(Some(7)));
    assert!(pull_number("https://github.com/otra/app/pull/7", Some("ana/app")).is_err());
    assert_eq!((pull_number("feat/12", None), pull_number("1234567", None)), (Ok(None), Ok(None)));
    assert_eq!(hide_login("no pude con https://ana:clave@host/x"), "no pude con https://host/x");
    assert_eq!(hide_login("ssh://git@host:2222/x"), "ssh://git@host:2222/x");
    assert_eq!(hide_login("ssh://ana:clave@host/x"), "ssh://host/x");
    assert_eq!(hide_login("https://untoken@host/x"), "https://host/x");
    assert!(runs("frontend/package.json") && runs("mvnw.cmd") && !runs("README.md") && !runs("src/app.ts"));
}

#[test]
fn un_archivo_abierto_no_es_un_problema_de_conexion() {
    let open = [
        "warning: failed to remove build/: Permission denied",
        "error: unable to unlink old 'src/ConnectionPool.java': Invalid argument",
    ];
    for said in open {
        let e = explain(said);
        assert!(e.contains("abierto") && !e.contains("servidor"), "{e}");
    }
    assert!(online("fatal: unable to access 'https://x/': Could not resolve host: x").contains("conexión"));
    assert!(online("git@github.com: Permission denied (publickey).").contains("identificarte"));
    assert!(explain("error: external filter 'git-lfs filter-process' failed").contains("LFS"));
}

/// Con datos como los de GitHub: es lo que decide si se pide permiso y si llegan las contraseñas.
#[test]
fn un_pull_request_de_otra_copia_es_de_fuera() {
    let from = |repo: Value| {
        let v = serde_json::json!({"number": 7, "title": "x", "head": {"ref": "main", "repo": repo}});
        read_pull(&v, "ana/app").unwrap().external
    };
    assert!(!from(serde_json::json!({"full_name": "Ana/App"})));
    assert!(from(serde_json::json!({"full_name": "otra/app"})) && from(Value::Null));
}

#[test]
fn una_cabecera_que_ya_tenia_el_almacen_no_se_manda_dos_veces() {
    let dir = env::temp_dir().join(format!("maestro-cabecera-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let run = |args: &[&str]| ask(git(&dir).unwrap().args(args), LOCAL, None).unwrap();
    run(&["init", "-q"]);
    run(&["config", "http.extraHeader", "X-Uno: 1"]);
    run(&["config", "--add", "http.extraHeader", "X-Dos: 2"]);
    let repo = Repo::open(&dir).unwrap();
    repo.learn().unwrap();
    // Como cuando te la da un archivo que solo vale en tu carpeta personal, y ahí dentro está también el almacén.
    let mut c = git(&dir).unwrap();
    give(&mut c, repo.mine.get().unwrap(), true);
    let sent = ask(c.args(["config", "--get-all", "http.extraheader"]), LOCAL, None).unwrap();
    // Una vacía borra las anteriores.
    let sent: Vec<&str> = sent.lines().rev().take_while(|l| !l.is_empty()).collect();
    assert_eq!(sent, ["X-Dos: 2", "X-Uno: 1"]);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn sin_tu_carpeta_lo_de_fuera_tampoco_publica() {
    let gone = env::temp_dir().join("maestro-no-existe");
    let dir = env::temp_dir().join(format!("maestro-publica-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let run = |args: &[&str], external| {
        let mut c = git(&dir).unwrap();
        give(&mut c, &given(&gone, external), true);
        ask(c.args(args), LOCAL, None)
    };
    for args in [&["init", "-q"][..], &["init", "-q", "--bare", "uno.git"], &["init", "-q", "--bare", "dos.git"]] {
        run(args, false).unwrap();
    }
    let who = ["-c", "user.name=Ana", "-c", "user.email=ana@example.com", "-c", "commit.gpgsign=false"];
    run(&[&who[..], &["commit", "-q", "--allow-empty", "-m", "x"]].concat(), false).unwrap();
    // Como queda en el almacén: se descarga de una y se publica en las dos.
    run(&["config", "remote.origin.url", "./uno.git"], false).unwrap();
    for to in ["./uno.git", "./dos.git"] {
        run(&["config", "--add", "remote.origin.pushurl", &format!("{ALIAS}{to}")], false).unwrap();
    }
    let push = |external| run(&["push", "-q", "origin", "HEAD:refs/heads/x"], external);
    let there = || ["uno.git", "dos.git"].map(|r| dir.join(r).join("refs/heads/x").is_file());
    assert!(push(true).is_err() && there() == [false; 2]);
    push(false).unwrap();
    assert_eq!(there(), [true; 2]);
    run(&["fetch", "-q", "origin", "x"], true).unwrap();
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn lo_de_git_lfs_se_suelta_a_los_dias() {
    let dir = env::temp_dir().join(format!("maestro-lfs-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let at = dir.join("lfs/objects/ab/cd");
    fs::create_dir_all(&at).unwrap();
    let old = SystemTime::now() - Duration::from_secs(8 * 24 * 60 * 60);
    fs::write(at.join("nuevo"), "1").unwrap();
    fs::write(at.join("viejo"), "1").unwrap();
    File::options().write(true).open(at.join("viejo")).unwrap().set_modified(old).unwrap();
    Repo::sweep(&dir, || false);
    assert!(at.join("nuevo").exists() && !at.join("viejo").exists());
    fs::remove_dir_all(&dir).unwrap();
    let _ = fs::remove_file(dir.with_extension("turno"));
}
