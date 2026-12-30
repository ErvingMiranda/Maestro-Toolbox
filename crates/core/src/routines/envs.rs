//! Los entornos: copias de trabajo que son de Maestro y se reutilizan entre ejecuciones.
//! Todo lo que hay aquí es desechable y se puede volver a preparar.

use super::{git::Repo, run};
use crate::{file_name, space, store, when};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    env, fs,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
};

/// Los que se guardan sin usar de cada rutina: lo justo para ir y venir entre dos versiones.
const KEPT: usize = 2;
const PENDING: &str =
    "dejó algo por recoger en su copia de trabajo. Ábrela en «Anteriores» y recógelo o descártalo antes.";
const ROOT_FILE: &str = "rutinas/memoria/entornos.txt";
/// Dentro de la carpeta que elijas. Con nombre propio, pero puede existir de antes: aquí solo se borra lo de Maestro.
const OWN: &str = "Entornos de Maestro";
/// Dentro, de qué carpeta de datos es. Dos equipos o dos Maestro pueden elegir el mismo disco externo.
const OWNER: &str = ".maestro-de";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Env {
    pub name: String,
    pub routine: String,
    pub sha: String,
    /// Qué versión tiene, como se mostró al ejecutarla.
    pub label: String,
    pub used: i64,
    /// Lo que ya está hecho en él: el resumen de cada paso que dejó algo. Los que hay que rehacer llevan una marca.
    pub(super) stamps: BTreeSet<String>,
    /// Lo que no existía hasta que lo puso un paso: quitarlo lo deja como estaba antes de él.
    pub(super) own: BTreeSet<String>,
    pub(super) mirror: PathBuf,
    /// La usó código de fuera, que pudo dejar cambiado lo que hay instalado.
    pub(super) external: bool,
    #[serde(skip_deserializing)]
    pub busy: bool,
    /// Una ejecución dejó aquí algo por recoger. Hasta entonces no se le da a otra ni se borra.
    #[serde(skip_deserializing)]
    pub held: bool,
}

/// Los que usa una ejecución en este momento.
static BUSY: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn busy() -> MutexGuard<'static, Vec<String>> {
    BUSY.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Donde viven los entornos. Pesan, así que no van con los ajustes, que Windows puede sincronizar.
pub fn root() -> PathBuf {
    let chosen = store::read(ROOT_FILE);
    let chosen = PathBuf::from(chosen.trim());
    // Unos ajustes copiados de otro Maestro traen también su carpeta, y sus copias no son nuestras.
    if chosen.as_os_str().is_empty() || foreign(&chosen) { usual() } else { chosen }
}

/// ¿Es de otro Maestro? Sin marca, o si se cortó al escribirla, de nadie.
fn foreign(root: &Path) -> bool {
    fs::read_to_string(root.join(OWNER)).is_ok_and(|who| !who.trim().is_empty() && who.trim() != identity())
}

/// Quién es este Maestro. Se decide una vez: con el nombre del equipo, cambiárselo haría ajenas sus propias copias.
/// Va donde Windows no sincroniza, para que otro equipo con tus mismos ajustes no diga ser este.
fn identity() -> String {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let at = usual().with_file_name("equipo.txt");
    let known = fs::read_to_string(&at).unwrap_or_default();
    if !known.trim().is_empty() {
        return known.trim().into();
    }
    let new = super::home_id();
    let _ = at.parent().map_or(Ok(()), fs::create_dir_all).and_then(|()| fs::write(&at, &new));
    new
}

/// La carpeta elegida, si está en un disco que ahora no aparece.
fn away() -> Option<PathBuf> {
    let at = root();
    (at != usual() && !at.exists() && at.parent().is_some_and(|p| !p.is_dir())).then_some(at)
}

/// Que las copias estén a mano, antes de preparar una versión.
pub(super) fn reachable() -> Result<(), String> {
    away().map_or(Ok(()), |at| {
        Err(format!(
            "No encuentro {}, donde están las copias de trabajo. Si está en un disco externo, conéctalo; si no, elige otra carpeta en «Copias de trabajo».",
            at.display()
        ))
    })
}

/// Donde van los archivos de cada ejecución. Sin el disco de las copias, lo que no usa ninguna también tiene que funcionar.
pub(super) fn data() -> PathBuf {
    if away().is_some() { usual() } else { root() }.join("datos")
}

fn usual() -> PathBuf {
    let var = |k| env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let cache = if env::var_os("MAESTRO_HOME").is_some_and(|v| !v.is_empty()) {
        store::home()
    } else if cfg!(windows) {
        var("LOCALAPPDATA").unwrap_or_else(env::temp_dir).join("Maestro")
    } else if cfg!(target_os = "macos") {
        var("HOME").unwrap_or_else(env::temp_dir).join("Library/Caches/Maestro")
    } else {
        var("XDG_CACHE_HOME")
            .or_else(|| Some(var("HOME")?.join(".cache")))
            .unwrap_or_else(env::temp_dir)
            .join("maestro")
    };
    cache.join("entornos")
}

/// Cambia de carpeta. Los entornos de la anterior se borran: se vuelven a preparar solos. Si la nueva no sirve o algo
/// falla, se sigue con la de antes.
pub fn set_root(path: Option<&Path>) -> Result<(), String> {
    let to = match path {
        Some(p) if !p.is_dir() => return Err(format!("No encuentro la carpeta {}.", p.display())),
        // La primera que no sea de otro Maestro: ni se ven ni se borran sus copias.
        Some(p) => (1..)
            .map(|n| p.join(if n == 1 { OWN.into() } else { format!("{OWN} {n}") }))
            .find(|to| !foreign(to))
            .unwrap(),
        None => usual(),
    };
    let new = if path.is_some() { to.to_string_lossy() } else { "".into() };
    let old = root();
    // Escrita de otra forma sigue siendo la misma, y soltarla borraría lo recién preparado.
    let same = fs::canonicalize(&to).is_ok_and(|to| fs::canonicalize(&old).is_ok_and(|old| old == to));
    if same || (new == store::read(ROOT_FILE).trim() && old == to) {
        return Ok(());
    }
    if !run::ours(true) {
        return Err(run::OTHER.into());
    }
    // Borrar tarda, y una que empezara mientras tanto prepararía su copia donde ya no debe.
    run::still(|| change(&old, &to, path.is_some()))
}

fn change(old: &Path, to: &Path, chosen: bool) -> Result<(), String> {
    if !busy().is_empty() {
        return Err("Alguna copia de trabajo está en uso. Espera a que termine y vuelve a intentarlo.".into());
    }
    let list = envs();
    if let Some(e) = list.iter().find(|e| e.held) {
        return Err(format!("Una ejecución de «{}» {PENDING}", e.routine));
    }
    let made = !to.exists();
    usable(to)?;
    let moved = list.iter().try_for_each(|e| drop_env(&e.name)).and_then(|()| {
        if chosen {
            claim(to);
        }
        store::write(ROOT_FILE, &if chosen { to.to_string_lossy() } else { "".into() })
    });
    if moved.is_ok() {
        clear(old);
    } else if made {
        // Vacía sobra: se acaba de crear y no se va a usar.
        let _ = fs::remove_file(to.join(OWNER));
        let _ = fs::remove_dir(to);
    }
    moved
}

/// Deja dicho de quién es una carpeta elegida. Sin poder escribirlo, otro Maestro la vería como libre y nada más.
fn claim(root: &Path) {
    if fs::read_to_string(root.join(OWNER)).unwrap_or_default().trim().is_empty() {
        let _ = fs::write(root.join(OWNER), identity());
    }
}

/// Que se pueda escribir ahí. Mejor saberlo antes de soltar lo que hay en la de ahora.
fn usable(dir: &Path) -> Result<(), String> {
    if dir.exists() && !dir.is_dir() {
        return Err(format!("{} ya existe y no es una carpeta. Cámbiale el nombre o elige otro sitio.", dir.display()));
    }
    let made = !dir.exists();
    let test = dir.join(format!(".maestro-prueba-{}", std::process::id()));
    let done = fs::create_dir_all(dir).and_then(|_| fs::create_dir(&test)).and_then(|_| fs::remove_dir(&test));
    done.map_err(|e| {
        if made {
            let _ = fs::remove_dir(dir);
        }
        format!("No puedo usar {}: {e}", dir.display())
    })
}

/// Quita los almacenes de Git que puso Maestro, su marca y las carpetas que queden vacías. Lo demás no es suyo.
fn clear(root: &Path) {
    let stores = root.join("git");
    for at in fs::read_dir(&stores).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| ours(p)) {
        if at.extension().is_some_and(|x| x == "git") {
            Repo::sweep(&at, || true);
        }
        let _ = remove(&at.with_extension("tmp"));
        let _ = fs::remove_file(at.with_extension("turno"));
    }
    let _ = fs::remove_file(root.join(OWNER));
    for dir in [stores, root.join("datos"), root.into()] {
        let _ = fs::remove_dir(dir);
    }
}

/// ¿Es un almacén de Maestro? Los nombres que pone `git` son diez cifras hexadecimales y para qué es.
fn ours(at: &Path) -> bool {
    let hex = at.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
    hex.len() == 10 && hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub(super) fn dir(name: &str) -> PathBuf {
    root().join(name)
}

fn meta(name: &str) -> PathBuf {
    root().join(format!("{name}.json"))
}

/// Los que hay, el más reciente primero.
pub fn envs() -> Vec<Env> {
    list(&busy())
}

fn list(used: &[String]) -> Vec<Env> {
    let files = fs::read_dir(root()).into_iter().flatten().flatten().map(|e| e.path());
    let held = run::held();
    let read = |p: PathBuf| {
        let name = file_name(&p).strip_suffix(".json")?.to_string();
        let e: Env = serde_json::from_str(&fs::read_to_string(&p).ok()?).ok()?;
        // En una carpeta que ya existía puede haber otros `.json`. El nombre dice si es uno de los suyos.
        let ours = name.strip_prefix(&format!("{}-", e.routine)).is_some_and(|n| n.parse::<u32>().is_ok());
        (ours && e.name == name).then(|| Env { busy: used.contains(&name), held: held.contains(&dir(&name)), ..e })
    };
    let mut list: Vec<Env> = files.filter_map(read).collect();
    list.sort_by(|a, b| b.used.cmp(&a.used).then_with(|| a.name.cmp(&b.name)));
    list
}

/// El entorno que está en esa carpeta.
pub(super) fn at(path: &Path) -> Option<Env> {
    envs().into_iter().find(|e| dir(&e.name) == path)
}

/// Lo que ocupa un entorno. Recorre sus archivos, así que se pide aparte.
pub fn size(name: &str) -> u64 {
    let at = dir(name);
    space::Scan::new(&at, &space::Progress::default()).ok().and_then(|s| s.folder(&at)).map_or(0, |f| f.size)
}

pub(super) fn save(e: &Env) -> Result<(), String> {
    let text = serde_json::to_string_pretty(e).map_err(|e| e.to_string())?;
    // Aparte y renombrado: a medias, la copia seguiría ocupando sitio sin que Maestro supiera que es suya.
    let (to, tmp) = (meta(&e.name), root().join(format!("{}.json.tmp", e.name)));
    let done = fs::write(&tmp, text).and_then(|_| store::put(&tmp, &to));
    done.map_err(|e| format!("No pude guardar los datos del entorno: {e}"))
}

/// Aparta un entorno para `sha`: el que ya la tiene, el que ya tiene sus dependencias, uno nuevo o el que
/// lleva más tiempo sin usarse. Nunca uno que esté en marcha o donde quede algo por recoger.
///
/// El código de fuera tiene los suyos, uno por commit: pudo cambiar lo instalado, y ni tú ni el siguiente
/// deben heredarlo. Al revés tampoco: en los tuyos puede quedar algo personal.
pub(super) fn take(routine: &str, mirror: &Path, sha: &str, external: bool, wanted: &[&String]) -> Result<Env, String> {
    let mut used = busy();
    let all = list(&used);
    let fits = |e: &&Env| e.external == external && (!external || e.sha == sha);
    let mine = all.iter().rev().filter(|e| !e.busy && !e.held && e.routine == routine && e.mirror == mirror);
    let idle: Vec<&Env> = mine.filter(fits).collect();
    let same = idle.iter().find(|e| e.sha == sha);
    let ready = || idle.iter().rev().find(|e| !wanted.is_empty() && wanted.iter().all(|v| e.stamps.contains(*v)));
    let oldest = || if idle.len() >= KEPT { idle.first() } else { None };
    let chosen = same.or_else(ready).or_else(oldest).map(|e| (*e).clone());
    let e = chosen.unwrap_or_else(|| {
        let taken = |n: &String| meta(n).exists() || dir(n).exists() || used.contains(n);
        let name = (1..).map(|i| format!("{routine}-{i}")).find(|n| !taken(n)).unwrap();
        Env { name, routine: routine.into(), mirror: mirror.into(), external, ..Default::default() }
    });
    fs::create_dir_all(root()).map_err(|e| format!("No pude crear {}: {e}", root().display()))?;
    if root() != usual() {
        claim(&root());
    }
    save(&e)?;
    used.push(e.name.clone());
    Ok(e)
}

/// Devuelve el entorno.
pub(super) fn release(e: &Env) {
    // Si no se puede anotar, la próxima vez se prepara de nuevo y ya está.
    let _ = save(&Env { used: when::now(), ..e.clone() });
    busy().retain(|n| *n != e.name);
}

/// Borra los que sobran de una rutina. Puede tardar, así que se hace cuando ya nadie espera.
pub(super) fn trim(routine: &str) {
    let idle = envs().into_iter().filter(|x| x.routine == routine && !x.busy && !x.held);
    for old in idle.skip(KEPT) {
        let _ = drop_env(&old.name);
    }
}

/// Borra un entorno que no esté en uso. Solo vale para los que creó Maestro.
pub fn drop_env(name: &str) -> Result<(), String> {
    if !run::ours(true) {
        return Err(run::OTHER.into());
    }
    let e = {
        let mut used = busy();
        let e = list(&used).into_iter().find(|e| e.name == name).ok_or("Ese entorno ya no existe.")?;
        if e.busy {
            return Err("Ese entorno está en uso. Detén antes la rutina.".into());
        }
        if e.held {
            return Err(format!("Una ejecución {PENDING}"));
        }
        // Borrar tarda: apartado, ninguna ejecución lo elige mientras tanto.
        used.push(name.into());
        e
    };
    // Si se queda a medias, que nadie dé por instalado lo que falta.
    let _ = save(&Env { sha: String::new(), stamps: BTreeSet::new(), ..e.clone() });
    let gone = remove(&dir(name))
        .map_err(|e| format!("No pude borrar el entorno, quizá haya un archivo abierto: {e}"))
        .and_then(|_| fs::remove_file(meta(name)).map_err(|e| format!("No pude borrar los datos del entorno: {e}")));
    busy().retain(|n| n != name);
    gone?;
    // Sin copias ni nada en marcha, tampoco hace falta su almacén. Solo si está donde Maestro los pone.
    if e.mirror.parent() != Some(&*root().join("git")) || !ours(&e.mirror) {
        return Ok(());
    }
    Repo::sweep(&e.mirror, || super::active().is_empty() && !envs().iter().any(|x| x.mirror == e.mirror));
    Ok(())
}

/// Borra una carpeta de Maestro. Un proceso recién cerrado puede tardar un momento en soltar sus archivos.
pub(super) fn remove(dir: &Path) -> std::io::Result<()> {
    for n in 0..10 {
        match fs::remove_dir_all(dir) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Ok(()) => return Ok(()),
            // Quizá no sea de quien lo tiene abierto, sino de quien lo protegió.
            Err(_) if n == 0 => unseal(dir),
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(200)),
        }
    }
    fs::remove_dir_all(dir)
}

/// Quita la protección de lo que no se dejó borrar por ella: en exFAT, los archivos de solo lectura, como los de Git; en
/// los demás sistemas, las carpetas donde no se puede escribir, como las que deja Go.
fn unseal(dir: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
    }
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(kind) = e.file_type() else { continue };
        if kind.is_dir() {
            unseal(&e.path());
        } else if cfg!(windows)
            && !kind.is_symlink()
            // Se prueba antes: un objeto de Git puede ser el mismo archivo que el de tu repositorio, y así no se toca.
            && fs::remove_file(e.path()).is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied)
            && let Ok(m) = e.metadata()
            && m.permissions().readonly()
        {
            let mut free = m.permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            free.set_readonly(false);
            let _ = fs::set_permissions(e.path(), free).and_then(|()| fs::remove_file(e.path()));
        }
    }
}

/// Espacio libre donde viven los entornos.
pub fn free() -> Option<u64> {
    let at = std::path::absolute(root()).ok()?;
    crate::machine::free(&at)
}
