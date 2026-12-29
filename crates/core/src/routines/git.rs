//! Las versiones de un proyecto: ramas, Pull Requests y commits.
//!
//! Tus repositorios solo se leen. Lo que hay que descargar o preparar va a un almacén de Git propio
//! de Maestro, y de ahí salen sus copias de trabajo. Así nada de esto aparece en tus worktrees, no
//! mueve tus ramas y no compite por los bloqueos de Git con quien esté trabajando.

use super::steps::{STOPPED, Stop, capture, locate, stopped};
use crate::file_name;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::HashMap,
    env,
    fs::{self, File, TryLockError},
    io,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, UNIX_EPOCH},
};

/// Descargar puede tardar; leer, no.
const NETWORK: Duration = Duration::from_secs(180);
const LOCAL: Duration = Duration::from_secs(60);
const FRESH: &str = "maestro-actualizado";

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
        c.args(["-c", "safe.directory=*"]);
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

fn ask(cmd: &mut Command, limit: Duration, stop: Stop) -> Result<String, String> {
    let out = capture(cmd, limit, stop)?;
    if out.ok { Ok(out.stdout) } else { Err(explain(&out.stderr)) }
}

/// Lo que dice Git, en palabras y con qué hacer.
fn explain(text: &str) -> String {
    let has = |w: &[&str]| w.iter().any(|w| text.contains(w));
    if has(&["dubious ownership"]) {
        return "Git no se fía de esa carpeta porque figura a nombre de otro usuario, algo normal en discos externos. Si es tuya, ejecuta en una terminal la orden «git config --global --add safe.directory» con su ruta.".into();
    }
    if has(&["not a git repository"]) {
        return "Esa carpeta no es un repositorio de Git.".into();
    }
    if has(&["Could not resolve host", "Failed to connect", "Connection", "timed out", "unable to connect"]) {
        return "No hay conexión con el servidor del repositorio.".into();
    }
    if has(&["Authentication failed", "could not read Username", "Permission denied", "terminal prompts disabled"]) {
        return "El servidor pide identificarte. Haz «git fetch» una vez en una terminal para que Git recuerde tus credenciales.".into();
    }
    if has(&["Repository not found"]) {
        return "El repositorio remoto no existe o tu cuenta no puede verlo.".into();
    }
    let last = text.lines().rfind(|l| l.starts_with("fatal:") || l.starts_with("error:"));
    let line = last.or_else(|| text.lines().rfind(|l| !l.trim().is_empty())).unwrap_or("no dio ninguna explicación");
    format!("Git dice: {}", hide_login(line.trim_start_matches("fatal: ").trim_start_matches("error: ")))
}

/// Una dirección puede llevar dentro usuario y contraseña.
fn hide_login(text: &str) -> String {
    let Some(start) = text.find("://").map(|i| i + 3) else { return text.into() };
    let end = text[start..].find(['/', ' ', '\'']).map_or(text.len(), |i| start + i);
    match text[start..end].rfind('@') {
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
        Ok(Self { path: path.into(), common, mirror })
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
        ask(git(&self.mirror)?.args(args), limit, stop)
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
        let name = self.remote_name()?;
        Some(self.read(&["remote", "get-url", &name]).ok()?.trim().into())
    }

    /// La versión de siempre, cuando nadie eligió otra.
    pub fn usual(&self) -> Result<Source, String> {
        let branches = self.branches()?;
        let name = self.main(&branches).ok_or("Elige qué versión quieres ejecutar.")?;
        let remote = branches.iter().any(|b| b.name == name && b.remote.is_some());
        Ok(if remote { Source::Remote { name } } else { Source::Local { name, dirty: false } })
    }

    /// Prepara el almacén. En el mismo disco comparte los archivos con tu repositorio y apenas ocupa.
    fn prepare(&self, stop: Stop) -> Result<(), String> {
        if self.mirror.join("HEAD").is_file() {
            return Ok(());
        }
        let parent = self.mirror.parent().ok_or("La carpeta de entornos no es válida.")?;
        fs::create_dir_all(parent).map_err(|e| format!("No pude crear {}: {e}", parent.display()))?;
        let tmp = self.mirror.with_extension("tmp");
        let _ = fs::remove_dir_all(&tmp);
        let mut c = git(parent)?;
        c.args(["clone", "--bare", "--no-tags", "--template="]).arg(&self.common).arg(&tmp);
        ask(&mut c, NETWORK * 3, stop)?;
        // Sin HEAD, lo que haya en su sitio son restos de un borrado a medias.
        match fs::remove_dir_all(&self.mirror) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => {
                return Err(format!("No pude quitar los restos de {}: {e}", self.mirror.display()));
            }
            _ => {}
        }
        fs::rename(&tmp, &self.mirror).map_err(|e| format!("No pude preparar el almacén de Maestro: {e}"))
    }

    fn fetch(&self, from: &str, refs: &[&str], stop: Stop) -> Result<(), String> {
        // La dirección la pone el repositorio: sin `--`, una que empiece por guion sería una orden para Git.
        // Con una copia superficial (`--depth 1`), sin `--update-shallow` Git no trae lo nuevo y dice que todo fue bien.
        let mut args = vec!["fetch", "--quiet", "--no-tags", "--no-write-fetch-head", "--prune", "--update-shallow"];
        args.extend(["--", from]);
        args.extend(refs);
        self.own(&args, NETWORK, stop).map(drop)
    }

    fn fetch_remote(&self, stop: Stop) -> Result<(), String> {
        let url = self.url().ok_or("Este repositorio no tiene un remoto llamado «origin».")?;
        self.fetch(&url, &["+refs/heads/*:refs/remotes/origin/*"], stop)?;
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
        let head = self.remote_name().and_then(|r| {
            let out = self.read(&["symbolic-ref", "--short", &format!("refs/remotes/{r}/HEAD")]).ok()?;
            out.trim().strip_prefix(&format!("{r}/")).map(String::from)
        });
        head.filter(|h| has(h)).or_else(|| ["develop", "main", "master"].iter().find(|n| has(n)).map(|n| (*n).into()))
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
    fn snapshot(&self, tree: &Path, head: &str, stop: Stop) -> Result<String, String> {
        static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let index = self.mirror.join(format!("maestro-indice-{}-{n}", std::process::id()));
        let there = |args: &[&str]| -> Result<String, String> {
            let mut c = git(tree)?;
            c.env("GIT_INDEX_FILE", &index).env("GIT_OBJECT_DIRECTORY", self.mirror.join("objects")).args(args);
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
                let online = self.fetch_remote(stop);
                if stopped(stop) {
                    return Err(STOPPED.into());
                }
                let at = format!("refs/remotes/origin/{name}");
                let tip = self.describe(&at);
                match (online, tip) {
                    (Ok(()), Ok(tip)) => {
                        Ok((version(name.clone(), "Remota", tip, page(format!("tree/{name}"))), notes))
                    }
                    (Ok(()), Err(_)) => Err(format!("La rama «{name}» ya no existe en el remoto. Elige otra.")),
                    (Err(e), Ok(tip)) if self.mirror.join(FRESH).is_file() => {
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
                        let sha = self.snapshot(&tree, &v.sha, stop)?;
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
                self.fetch_remote(stop)?;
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
                let full = find().or_else(|_| self.fetch_remote(stop).and_then(|_| find()));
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
                    || (self.fetch_remote(stop).is_ok() && published());
                if stopped(stop) {
                    return Err(STOPPED.into());
                }
                let touched = if ours { Vec::new() } else { self.touched(&full) };
                Ok((Version { external: !ours, touched, ..v }, notes))
            }
        }
    }

    /// Pone `sha` en una copia de trabajo de Maestro. Lo que hubiera ahí se descarta, salvo `keep`. Dice si tuvo que
    /// crearla: entonces no queda nada.
    pub fn place(&self, dir: &Path, sha: &str, keep: &[String], stop: Stop) -> Result<bool, String> {
        let _turn = turn(&self.mirror, stop)?;
        let link = fs::read_to_string(dir.join(".git")).unwrap_or_default();
        let data = link.trim().strip_prefix("gitdir: ").map(|d| dir.join(d)).filter(|d| d.is_dir());
        // Git la marca así mientras la crea: si sigue marcada, se cortó y no está entera.
        if let Some(data) = data.filter(|d| !d.join("locked").exists()) {
            unlock(&data);
        } else {
            let _ = fs::remove_dir_all(dir);
            self.own(&["worktree", "prune"], LOCAL, stop)?;
            let mut c = git(&self.mirror)?;
            // Dos veces: una sola no vale si esa marca es de una copia con el mismo nombre que ya no está.
            c.args(["worktree", "add", "--force", "--force", "--detach"]).arg(dir).arg(sha);
            return ask(&mut c, NETWORK, stop).map(|_| true);
        }
        if cfg!(windows) {
            let keep: Vec<PathBuf> = keep.iter().map(|k| dir.join(k)).collect();
            cut_links(dir, &keep).map_err(|e| format!("No pude limpiar {}: {e}", dir.display()))?;
        }
        ask(git(dir)?.args(["checkout", "--quiet", "--force", "--detach", sha]), NETWORK, stop)?;
        let mut c = git(dir)?;
        c.args(["clean", "-ffdxq"]);
        for k in keep {
            // Es un patrón, y en `app/[id]` los corchetes son parte del nombre.
            let own = |c: char| "[*?".contains(c).then_some('\\').into_iter().chain([c]);
            c.args(["-e", &format!("/{}", k.replace('\\', "/").chars().flat_map(own).collect::<String>())]);
        }
        ask(&mut c, NETWORK, stop).map(|_| false)
    }

    /// Suelta lo que ya no usa ninguna copia de trabajo. Si nadie lo usa, el almacén entero: se rehace solo.
    pub fn sweep(mirror: &Path, unused: impl FnOnce() -> bool) {
        let Ok(_turn) = turn(mirror, None) else { return };
        if unused() {
            // Apartado antes: a medio borrar seguiría pareciendo un almacén.
            let gone = mirror.with_extension("tmp");
            let _ = fs::remove_dir_all(&gone);
            let _ = fs::rename(mirror, &gone);
            let _ = fs::remove_dir_all(gone);
            return;
        }
        // Cada ejecución con cambios sin confirmar guarda aquí esos archivos. Lo reciente puede ser de otra que empieza.
        for args in [["worktree", "prune"], ["prune", "--expire=1.hour.ago"]] {
            let _ = git(mirror).and_then(|mut c| ask(c.args(args), NETWORK, None));
        }
    }
}

/// ¿Están en la copia tal como en su versión? Lo que trajo o cambió otro paso no se ve al mirar solo el commit.
pub(super) fn untouched(dir: &Path, inputs: &[String], outputs: &[String]) -> bool {
    let list = |how: &str, l: &[String]| -> Vec<String> {
        l.iter().map(|p| format!(":({how}){}", p.replace('\\', "/"))).collect()
    };
    let which = [list("literal", inputs), list("exclude,literal", outputs)].concat();
    let args = ["status", "--porcelain", "--ignored", "--untracked-files=normal", "--"];
    git(dir).and_then(|mut c| ask(c.args(args).args(which), LOCAL, None)).is_ok_and(|out| out.is_empty())
}

/// ¿Siguen como en su versión los archivos de esas carpetas que ya vienen en ella? Al volver a prepararla se deshará
/// cualquier cambio en ellos.
pub(super) fn intact(dir: &Path, places: &[String]) -> bool {
    let which = places.iter().map(|p| format!(":(literal){}", p.replace('\\', "/")));
    git(dir)
        .and_then(|mut c| ask(c.args(["status", "--porcelain", "--untracked-files=no", "--"]).args(which), LOCAL, None))
        .is_ok_and(|out| out.is_empty())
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
    repo.fetch_remote(None)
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
    assert!(runs("frontend/package.json") && runs("mvnw.cmd") && !runs("README.md") && !runs("src/app.ts"));
}
