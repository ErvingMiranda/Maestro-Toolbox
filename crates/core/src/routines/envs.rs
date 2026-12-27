//! Los entornos: copias de trabajo que son de Maestro y se reutilizan entre ejecuciones.
//! Todo lo que hay aquí es desechable y se puede volver a preparar.

use super::git::{Repo, now};
use crate::{file_name, space, store};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
};

/// Los que se guardan sin usar de cada rutina: lo justo para ir y venir entre dos versiones.
const KEPT: usize = 2;
const ROOT_FILE: &str = "rutinas/memoria/entornos.txt";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Env {
    pub name: String,
    pub routine: String,
    pub sha: String,
    /// Qué versión tiene, como se mostró al ejecutarla.
    pub label: String,
    pub used: i64,
    /// Lo que ya está hecho en él: el resumen de cada paso que se puede saltar, esté en el orden que esté.
    pub(super) stamps: BTreeSet<String>,
    pub(super) mirror: PathBuf,
    #[serde(skip_deserializing)]
    pub busy: bool,
}

/// Los que usa una ejecución en este momento.
static BUSY: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn busy() -> MutexGuard<'static, Vec<String>> {
    BUSY.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Donde viven los entornos. Pesan, así que no van con los ajustes, que Windows puede sincronizar.
pub fn root() -> PathBuf {
    let chosen = store::read(ROOT_FILE);
    if !chosen.trim().is_empty() {
        return PathBuf::from(chosen.trim());
    }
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

/// Cambia de carpeta. Los entornos de la anterior se borran: se vuelven a preparar solos.
pub fn set_root(path: Option<&Path>) -> Result<(), String> {
    let new = match path {
        Some(p) if !p.is_dir() => return Err(format!("No encuentro la carpeta {}.", p.display())),
        // Una subcarpeta con nombre propio: así borrar un entorno nunca toca lo que ya tuvieras ahí.
        Some(p) => p.join("Entornos de Maestro").to_string_lossy().into_owned(),
        None => String::new(),
    };
    if !busy().is_empty() {
        return Err("Hay rutinas en marcha. Detenlas antes de cambiar la carpeta.".into());
    }
    for e in envs() {
        drop_env(&e.name)?;
    }
    let _ = fs::remove_dir_all(root().join("git"));
    store::write(ROOT_FILE, &new)
}

pub(super) fn dir(name: &str) -> PathBuf {
    root().join(name)
}

fn meta(name: &str) -> PathBuf {
    root().join(format!("{name}.json"))
}

/// Los que hay, el más reciente primero.
pub fn envs() -> Vec<Env> {
    let used = busy();
    let files = fs::read_dir(root()).into_iter().flatten().flatten().map(|e| e.path());
    let read = |p: PathBuf| {
        let name = file_name(&p).strip_suffix(".json")?.to_string();
        let e: Env = serde_json::from_str(&fs::read_to_string(&p).ok()?).ok()?;
        (e.name == name).then(|| Env { busy: used.contains(&name), ..e })
    };
    let mut list: Vec<Env> = files.filter_map(read).collect();
    list.sort_by(|a, b| b.used.cmp(&a.used).then_with(|| a.name.cmp(&b.name)));
    list
}

/// Lo que ocupa un entorno. Recorre sus archivos, así que se pide aparte.
pub fn size(name: &str) -> u64 {
    let at = dir(name);
    space::Scan::new(&at, &space::Progress::default()).ok().and_then(|s| s.folder(&at)).map_or(0, |f| f.size)
}

pub(super) fn save(e: &Env) -> Result<(), String> {
    let text = serde_json::to_string_pretty(e).map_err(|e| e.to_string())?;
    fs::write(meta(&e.name), text).map_err(|e| format!("No pude guardar los datos del entorno: {e}"))
}

/// Aparta un entorno para `sha`: el que ya la tiene, el que ya tiene sus dependencias, uno nuevo o el que
/// lleva más tiempo sin usarse. Nunca uno que esté en marcha.
pub(super) fn take(routine: &str, mirror: &Path, sha: &str, wanted: &BTreeMap<usize, String>) -> Result<Env, String> {
    let mut used = busy();
    let all: Vec<Env> = {
        // `envs` también mira cuáles están ocupados, y el cerrojo ya es nuestro.
        let files = fs::read_dir(root()).into_iter().flatten().flatten().map(|e| e.path());
        files.filter_map(|p| serde_json::from_str(&fs::read_to_string(p).ok()?).ok()).collect()
    };
    let mut idle: Vec<&Env> =
        all.iter().filter(|e| e.routine == routine && e.mirror == mirror && !used.contains(&e.name)).collect();
    idle.sort_by_key(|e| e.used);
    let same = idle.iter().find(|e| e.sha == sha);
    let ready = || idle.iter().rev().find(|e| !wanted.is_empty() && wanted.values().all(|v| e.stamps.contains(v)));
    let oldest = || if idle.len() >= KEPT { idle.first() } else { None };
    let chosen = same.or_else(ready).or_else(oldest).map(|e| (*e).clone());
    let e = chosen.unwrap_or_else(|| {
        let taken = |n: &String| meta(n).exists() || dir(n).exists() || used.contains(n);
        let name = (1..).map(|i| format!("{routine}-{i}")).find(|n| !taken(n)).unwrap();
        Env { name, routine: routine.into(), mirror: mirror.into(), ..Default::default() }
    });
    fs::create_dir_all(root()).map_err(|e| format!("No pude crear {}: {e}", root().display()))?;
    save(&e)?;
    used.push(e.name.clone());
    Ok(e)
}

/// Devuelve el entorno y borra los que sobran de esa rutina.
pub(super) fn release(e: &Env) {
    // Si no se puede anotar, la próxima vez se prepara de nuevo y ya está.
    let _ = save(&Env { used: now(), ..e.clone() });
    busy().retain(|n| *n != e.name);
    let idle = envs().into_iter().filter(|x| x.routine == e.routine && !x.busy);
    for old in idle.skip(KEPT) {
        let _ = drop_env(&old.name);
    }
}

/// Borra un entorno que no esté en uso. Solo vale para los que creó Maestro.
pub fn drop_env(name: &str) -> Result<(), String> {
    let e = envs().into_iter().find(|e| e.name == name).ok_or("Ese entorno ya no existe.")?;
    if e.busy {
        return Err("Ese entorno está en uso. Detén antes la rutina.".into());
    }
    remove(&dir(name)).map_err(|e| format!("No pude borrar el entorno, quizá haya un archivo abierto: {e}"))?;
    fs::remove_file(meta(name)).map_err(|e| format!("No pude borrar los datos del entorno: {e}"))?;
    Repo::forget(&e.mirror);
    Ok(())
}

/// Un proceso recién cerrado puede tardar un momento en soltar sus archivos.
pub(super) fn remove(dir: &Path) -> std::io::Result<()> {
    for _ in 0..10 {
        match fs::remove_dir_all(dir) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Ok(()) => return Ok(()),
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(200)),
        }
    }
    fs::remove_dir_all(dir)
}

/// Espacio libre donde viven los entornos.
pub fn free() -> Option<u64> {
    let at = std::path::absolute(root()).ok()?;
    crate::machine::free(&at)
}
