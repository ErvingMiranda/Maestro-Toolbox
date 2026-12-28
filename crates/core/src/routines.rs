//! Rutinas: varios pasos que se ejecutan con un botón.
//! Aquí está qué es una rutina y cómo se guarda. `run` la ejecuta, `git` trae la versión elegida
//! `envs` le da una copia de trabajo aparte y `share` la prepara para salir de este equipo o entrar en él.

mod envs;
mod git;
mod run;
mod share;
mod steps;
mod suggest;
#[cfg(test)]
mod tests;

pub use envs::{
    Env, drop_env, envs, free as envs_free, root as envs_root, set_root as set_envs_root, size as env_size,
};
pub use git::{Branch, Overview, Pull, Source, Tip, Version, changes, overview, pull_number, pulls, refresh};
pub use run::{
    Link, Mark, RunView, State, StepView, active, answer, clean, clear_history, forget, history, log, quit, run_open,
    start, stop, view,
};
pub use share::{
    Arrival, EXAMPLE, Export, Gap, Need, SCHEMA, Taken, Twin, adapt, adapted, arrive, export, for_ai, guide, receive,
    settle, validate,
};
pub use suggest::suggest;

use crate::store;
use serde::{Deserialize, Serialize, de::IgnoredAny};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::SystemTime,
};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Routine {
    /// Es también el nombre del archivo. Lo pone Maestro al guardarla.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub id: String,
    pub name: String,
    pub about: String,
    /// Uno o dos caracteres para reconocerla de un vistazo.
    pub icon: String,
    /// Con un repositorio, cada ejecución trabaja en una copia aparte de la versión elegida.
    pub repo: Option<PathBuf>,
    /// Sin repositorio, dónde se ejecutan los pasos.
    pub folder: Option<PathBuf>,
    /// Nombre y puerto preferido. Si está ocupado, se usa otro.
    pub ports: BTreeMap<String, u16>,
    pub controls: Vec<Control>,
    pub steps: Vec<Step>,
    /// Se hacen siempre al terminar, también si algo falla o se detiene.
    pub finally: Vec<Step>,
    // La cabecera de un archivo. Aquí solo se admite: la lee `share` antes de llegar a la rutina.
    #[serde(rename = "$schema", skip_serializing)]
    schema: IgnoredAny,
    #[serde(rename = "maestro", skip_serializing)]
    format: IgnoredAny,
    #[serde(rename = "memory", skip_serializing)]
    kept: IgnoredAny,
}

/// Lo que se elige antes de ejecutar.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Control {
    pub id: String,
    pub label: String,
    pub help: String,
    pub kind: ControlKind,
    /// Los interruptores valen «true» o «false».
    pub default: String,
    pub options: Vec<Choice>,
    /// Da acceso a datos tuyos: no se puede activar con código de fuera.
    pub personal: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ControlKind {
    #[default]
    Switch,
    Choice,
    Text,
    File,
    Folder,
    /// Va al almacén de credenciales del sistema, nunca a un archivo ni a un registro.
    Secret,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Choice {
    pub value: String,
    pub label: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Ejecuta un programa y espera a que termine.
    #[default]
    Run,
    /// Deja un programa funcionando y sigue cuando está listo.
    Serve,
    /// Copia un archivo o una carpeta. El original no se toca.
    Copy,
    /// Abre un enlace, un documento o una aplicación.
    Open,
}

/// Un paso. Cada tipo usa solo algunos campos; `check` avisa si falta alguno.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Step {
    pub label: String,
    pub kind: Kind,
    /// Solo se hace si se cumplen todas.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub when: Vec<When>,
    /// Si falla, la rutina sigue.
    #[serde(skip_serializing_if = "is_default")]
    pub optional: bool,
    /// El programa y cada argumento por separado: nunca pasan por una shell.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cmd: Vec<String>,
    /// Código escrito aquí mismo. `cmd` dice con qué se interpreta.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub script: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub dir: String,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    /// Si estos archivos no cambiaron desde la última vez, el paso se salta.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<String>,
    /// Lo que deja preparado y se conserva al cambiar de versión.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub outputs: Vec<String>,
    /// Una dirección que responde cuando el programa está listo.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub ready: String,
    /// Segundos de paciencia. Con 0, lo normal para ese tipo de paso.
    #[serde(skip_serializing_if = "is_default")]
    pub limit: u64,
    /// Veces que se repite si falla. En un servicio, si no llega a arrancar.
    #[serde(skip_serializing_if = "is_default")]
    pub retries: u32,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub from: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub to: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub target: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct When {
    pub control: String,
    pub is: String,
}

/// Lo elegido para ejecutar: qué versión y con qué opciones.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Setup {
    pub source: Option<Source>,
    pub values: BTreeMap<String, String>,
}

/// Lo que Maestro recuerda de una rutina. Va aparte para que al compartirla no viaje nada tuyo.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Memory {
    pub favorite: bool,
    pub last: Setup,
    /// Ramas marcadas con estrella.
    pub stars: Vec<String>,
    pub presets: Vec<Preset>,
    /// Commits de fuera que ya se autorizaron.
    pub trusted: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    pub setup: Setup,
}

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

const DIR: &str = "rutinas";
/// Los nombres que Maestro pone por su cuenta. `puerto.` y `azar.` llevan otro detrás.
const BUILT_IN: [&str; 7] = ["carpeta", "datos", "ejecucion", "rama", "commit", "hoy", "ahora"];

impl Routine {
    /// Dice qué falta o sobra, en palabras y con el paso donde está.
    pub fn check(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("Ponle un nombre a la rutina.".into());
        }
        if self.steps.is_empty() {
            return Err("Añade al menos un paso.".into());
        }
        if let Some(name) = self.ports.keys().find(|n| !is_name(n)) {
            return Err(format!("El puerto «{name}» solo puede llevar minúsculas, números y guiones bajos."));
        }
        let mut seen = BTreeSet::new();
        for c in &self.controls {
            let who = if c.label.is_empty() { &c.id } else { &c.label };
            if c.label.trim().is_empty() {
                return Err(format!("A la opción «{}» le falta el texto que verás al ejecutar.", c.id));
            }
            if !is_name(&c.id) || BUILT_IN.contains(&c.id.as_str()) {
                return Err(format!(
                    "La opción «{who}» necesita un identificador propio en minúsculas, sin espacios ni tildes."
                ));
            }
            if !seen.insert(&c.id) {
                return Err(format!("Hay dos opciones con el identificador «{}».", c.id));
            }
            if c.kind == ControlKind::Choice && c.options.is_empty() {
                return Err(format!("La opción «{who}» no tiene nada que elegir."));
            }
        }
        let all = self.steps.iter().map(|s| ("paso", s)).chain(self.finally.iter().map(|s| ("paso final", s)));
        let mut n = BTreeMap::new();
        for (group, step) in all {
            let i = n.entry(group).or_insert(0);
            *i += 1;
            let at = |e: String| format!("En el {group} {i}, «{}»: {e}", step.label);
            step.check(self).map_err(at)?;
            if group == "paso final" && step.kind == Kind::Serve {
                return Err(at("al terminar no se puede dejar nada funcionando.".into()));
            }
        }
        Ok(())
    }

    fn secret_ids(&self) -> Vec<String> {
        self.controls.iter().filter(|c| c.kind == ControlKind::Secret).map(|c| c.id.clone()).collect()
    }

    fn known(&self, name: &str) -> bool {
        match name.split_once('.') {
            Some(("puerto", p)) => self.ports.contains_key(p),
            Some(("azar", a)) => is_name(a),
            Some(_) => false,
            None => BUILT_IN.contains(&name) || self.controls.iter().any(|c| c.id == name),
        }
    }

    /// Lo elegido, completado con los valores de cada opción y sin restos de versiones anteriores.
    fn values(&self, given: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        let pick = |c: &Control| {
            let valid = |v: &&String| match c.kind {
                ControlKind::Switch => ["true", "false"].contains(&v.as_str()),
                ControlKind::Choice => c.options.iter().any(|o| o.value == **v),
                _ => true,
            };
            let fallback = || match c.kind {
                ControlKind::Switch if c.default != "true" => "false".into(),
                ControlKind::Choice if !c.options.iter().any(|o| o.value == c.default) => {
                    c.options.first().map(|o| o.value.clone()).unwrap_or_default()
                }
                _ => c.default.clone(),
            };
            given.get(&c.id).filter(valid).cloned().unwrap_or_else(fallback)
        };
        self.controls.iter().filter(|c| c.kind != ControlKind::Secret).map(|c| (c.id.clone(), pick(c))).collect()
    }
}

impl Step {
    /// Todo texto donde puede haber marcadores. Solo cuenta lo que usa este tipo de paso: al cambiarlo de tipo
    /// quedan restos del anterior, por si te arrepientes.
    fn texts(&self) -> Vec<&String> {
        match self.kind {
            Kind::Run => [&self.dir].into_iter().chain(&self.cmd).chain(self.env.values()).collect(),
            Kind::Serve => [&self.dir, &self.ready].into_iter().chain(&self.cmd).chain(self.env.values()).collect(),
            Kind::Copy => vec![&self.from, &self.to],
            Kind::Open => vec![&self.target],
        }
    }

    fn check(&self, r: &Routine) -> Result<(), String> {
        if self.label.trim().is_empty() {
            return Err("ponle un nombre, es lo que verás mientras se ejecuta.".into());
        }
        let need = |ok: bool, what: &str| if ok { Ok(()) } else { Err(what.to_string()) };
        match self.kind {
            Kind::Run | Kind::Serve => {
                need(self.cmd.first().is_some_and(|c| !c.trim().is_empty()), "falta el programa que hay que ejecutar.")?
            }
            Kind::Copy => {
                need(!self.from.is_empty() && !self.to.is_empty(), "faltan el original o el destino de la copia.")?
            }
            Kind::Open => need(!self.target.is_empty(), "falta qué hay que abrir.")?,
        }
        if !self.script.is_empty() && steps::interpreter(self.cmd.first().map_or("", |c| c)).is_none() {
            return Err("un script escrito aquí se interpreta con powershell, python, node o bash.".into());
        }
        for w in &self.when {
            let c = r.controls.iter().find(|c| c.id == w.control);
            need(c.is_some(), &format!("depende de «{}», que no es una opción de esta rutina.", w.control))?;
        }
        // Solo se salta lo que termina. En otro tipo de paso son restos.
        let cached = self.kind == Kind::Run;
        for p in self.inputs.iter().chain(&self.outputs).filter(|_| cached) {
            let plain = Path::new(p).components().all(|c| matches!(c, std::path::Component::Normal(_)));
            need(plain && !p.is_empty(), &format!("«{p}» tiene que ser una ruta dentro del proyecto."))?;
        }
        need(
            self.kind != Kind::Serve || steps::says(&self.ready).is_none_or(|t| !t.is_empty()),
            "falta el texto que escribe cuando está listo, después de «dice:».",
        )?;
        need(self.retries <= 10, "repetirlo más de 10 veces no lo va a arreglar.")?;
        // Sin saber qué deja, tampoco se sabría si sigue ahí.
        need(
            !cached || self.inputs.is_empty() || !self.outputs.is_empty(),
            "para poder saltarlo hace falta decir también qué deja preparado.",
        )?;
        for name in self.env.keys() {
            need(!name.is_empty() && !name.contains(['=', '\0']), "hay una variable de entorno sin nombre válido.")?;
        }
        for t in self.texts() {
            for name in steps::names(t)? {
                need(
                    r.known(name),
                    &format!("no conozco {{{name}}}. Si querías escribir llaves, dóblalas: {{{{{name}}}}}."),
                )?;
            }
        }
        Ok(())
    }
}

fn is_name(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// «Mi rutina nº 1» → `mi-rutina-n-1`.
fn slug(name: &str) -> String {
    let plain: String = crate::plain(name)
        .chars()
        .map(|c| match c {
            'ñ' => 'n',
            c if c.is_ascii_alphanumeric() => c,
            _ => '-',
        })
        .collect();
    let parts: Vec<&str> = plain.split('-').filter(|p| !p.is_empty()).collect();
    let s: String = parts.join("-").chars().take(40).collect();
    if s.is_empty() { "rutina".into() } else { s.trim_end_matches('-').into() }
}

fn is_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn file(id: &str) -> String {
    format!("{DIR}/{id}.json")
}

/// Una rutina guardada, o por qué no se puede leer.
#[derive(Debug, Clone, Serialize)]
pub struct Saved {
    pub id: String,
    pub routine: Option<Routine>,
    pub error: Option<String>,
    pub memory: Memory,
}

/// Las favoritas primero y, dentro de cada grupo, por nombre.
pub fn all() -> Vec<Saved> {
    let read = fs::read_dir(store::home().join(DIR));
    let mut list: Vec<Saved> = read
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.strip_suffix(".json").map(String::from))
        .filter(|id| is_id(id))
        .map(|id| {
            let (routine, error) = match get(&id) {
                Ok(r) => (Some(r), None),
                Err(e) => (None, Some(e)),
            };
            Saved { memory: memory(&id), routine, error, id }
        })
        .collect();
    let name = |s: &Saved| crate::plain(s.routine.as_ref().map_or(&s.id, |r| &r.name));
    list.sort_by_key(|s| (!s.memory.favorite, name(s)));
    list
}

/// Las que también están en Inicio.
pub fn favorites() -> Vec<Routine> {
    all().into_iter().filter(|s| s.memory.favorite).filter_map(|s| s.routine).collect()
}

pub fn get(id: &str) -> Result<Routine, String> {
    if !is_id(id) {
        return Err("Esa rutina no existe.".into());
    }
    let path = store::home().join(file(id));
    let text = fs::read_to_string(&path).map_err(|_| "Esa rutina ya no existe.".to_string())?;
    let mut r = parse(&text)?;
    r.check()?;
    r.id = id.into();
    Ok(r)
}

/// Lee una rutina escrita como texto. Puede estar a medias: se comprueba al guardarla.
pub fn parse(text: &str) -> Result<Routine, String> {
    let text = text.trim_start_matches('\u{feff}');
    share::supported(text)?;
    let mut r: Routine = serde_json::from_str(text).map_err(share::explain)?;
    // El identificador es de este equipo. Uno que llegue escrito reemplazaría a la tuya y usaría sus secretos.
    r.id.clear();
    Ok(r)
}

/// Tal como se guarda: con el número del formato y sin lo que está vacío.
pub fn text(r: &Routine) -> String {
    serde_json::to_string_pretty(&share::document(r, None)).unwrap_or_default()
}

/// Guarda una rutina nueva, sin `id`, o los cambios de una que ya existe. Devuelve su identificador.
pub fn save(mut r: Routine) -> Result<String, String> {
    r.name = r.name.trim().into();
    r.check()?;
    if r.id.is_empty() {
        let base = slug(&r.name);
        let taken = |id: &str| store::home().join(file(id)).exists();
        r.id = (1..).map(|n| if n == 1 { base.clone() } else { format!("{base}-{n}") }).find(|i| !taken(i)).unwrap();
    } else {
        let path = get_file(&r.id)?;
        let (old, kept) = (fs::read_to_string(path).unwrap_or_default(), r.secret_ids());
        // Si no se entiende lo que había, no se sabe cuáles sobran: se quedan todas.
        let had = parse(&old).map_or_else(|_| kept.clone(), |r| r.secret_ids());
        // Las que ya no pide, y las que quedaran de otra que se llamaba así y alguien borró a mano.
        let mut gone: Vec<String> = had.iter().filter(|c| !kept.contains(c)).cloned().collect();
        gone.extend(kept.iter().filter(|c| !had.contains(c)).cloned());
        // Primero se guarda: si no se puede, sus contraseñas siguen donde estaban.
        store::write(&file(&r.id), &text(&r))?;
        take_secrets(&r.id, &gone).inspect_err(|_| {
            let _ = store::write(&file(&r.id), &old);
        })?;
        return Ok(r.id);
    }
    // Si alguien borró a mano otra que se llamaba así, tampoco hereda sus contraseñas.
    for c in r.secret_ids() {
        vault::set(&r.id, &c, None).map_err(|_| {
            "Esta rutina usa contraseñas y no pude abrir el almacén de credenciales de tu sistema. Ábrelo y vuelve a guardarla."
        })?;
    }
    // Ni sus permisos.
    let _ = fs::remove_file(store::home().join(memory_file(&r.id)));
    store::write(&file(&r.id), &text(&r))?;
    Ok(r.id)
}

fn get_file(id: &str) -> Result<PathBuf, String> {
    let path = store::home().join(file(id));
    if is_id(id) && path.is_file() { Ok(path) } else { Err("Esa rutina ya no existe.".into()) }
}

/// Va a la Papelera, como todo lo que Maestro borra. Sus copias de trabajo son desechables.
pub fn delete(id: &str) -> Result<(), String> {
    let path = get_file(id)?;
    if !run::ours(true) {
        return Err(run::OTHER.into());
    }
    if active().iter().any(|r| r.routine == id) {
        return Err("Está en marcha. Detenla antes de borrarla.".into());
    }
    let past = || history().into_iter().filter(|v| v.routine == id);
    // Lo que dejó una ejecución cortada se recoge ahora: después nadie sabría cómo.
    for v in past().filter(|v| v.can_clean) {
        clean(&v.id).map_err(|e| {
            format!("Antes de eliminarla tengo que recoger lo que dejó, y no pude. {e} Si ya no importa, descarta esa ejecución y vuelve a intentarlo.")
        })?;
    }
    let secrets = get(id).map(|r| r.secret_ids()).unwrap_or_default();
    trash::delete(&path).map_err(|e| format!("No pude enviarla a la Papelera: {e}"))?;
    for e in envs().into_iter().filter(|e| e.routine == id) {
        let _ = drop_env(&e.name);
    }
    for c in secrets {
        let _ = vault::set(id, &c, None);
    }
    let _ = fs::remove_file(store::home().join(memory_file(id)));
    // Si no, otra rutina con el mismo nombre heredaría su historial.
    for v in past() {
        let _ = forget(&v.id);
    }
    Ok(())
}

fn memory_file(id: &str) -> String {
    format!("{DIR}/memoria/{id}.json")
}

pub fn memory(id: &str) -> Memory {
    if !is_id(id) {
        return Memory::default();
    }
    serde_json::from_str(&store::read(&memory_file(id))).unwrap_or_default()
}

static REMEMBERING: Mutex<()> = Mutex::new(());

/// Cambia lo que se recuerda de una rutina que existe.
pub fn remember(id: &str, change: impl FnOnce(&mut Memory)) -> Result<Memory, String> {
    // Se lee, se cambia y se escribe: dos a la vez perderían uno de los cambios.
    let _turn = REMEMBERING.lock().unwrap_or_else(PoisonError::into_inner);
    get_file(id)?;
    let mut m = memory(id);
    change(&mut m);
    store::write(&memory_file(id), &serde_json::to_string_pretty(&m).map_err(|e| e.to_string())?)?;
    Ok(m)
}

/// La que mejor encaja con lo escrito, para la bandeja y los comandos.
pub fn find(query: &str) -> Option<Routine> {
    let q = crate::plain(query.trim());
    if q.is_empty() {
        return None;
    }
    let list: Vec<Routine> = all().into_iter().filter_map(|s| s.routine).collect();
    let rank = |r: &Routine| {
        let n = crate::plain(&r.name);
        let at = n.find(&q)?;
        Some((n != q && r.id != q, at != 0, n.chars().count()))
    };
    list.iter()
        .find(|r| r.id == q)
        .cloned()
        .or_else(|| list.into_iter().filter_map(|r| Some((rank(&r)?, r))).min_by_key(|(k, _)| *k).map(|(_, r)| r))
}

/// La que se llama exactamente así. Se consulta con cada tecla, así que solo se releen los nombres si la carpeta cambió.
pub fn exact(name: &str) -> Option<Routine> {
    /// Cuándo cambió la carpeta, y el nombre y el identificador de cada una.
    type Names = (Option<SystemTime>, Vec<(String, String)>);
    static NAMES: Mutex<Names> = Mutex::new((None, Vec::new()));
    let q = crate::plain(name.trim());
    if !(2..=60).contains(&q.chars().count()) {
        return None;
    }
    let changed = fs::metadata(store::home().join(DIR)).and_then(|m| m.modified()).ok()?;
    let id = {
        let mut names = NAMES.lock().unwrap_or_else(PoisonError::into_inner);
        if names.0 != Some(changed) {
            let read = |s: Saved| Some((crate::plain(&s.routine?.name), s.id));
            *names = (Some(changed), all().into_iter().filter_map(read).collect());
        }
        names.1.iter().find(|(n, _)| *n == q).map(|(_, id)| id.clone())?
    };
    get(&id).ok()
}

/// Guarda o borra un secreto de la rutina.
pub fn set_secret(id: &str, control: &str, value: Option<&str>) -> Result<(), String> {
    if !get(id)?.secret_ids().iter().any(|c| c == control) {
        return Err("Esa opción no guarda un secreto.".into());
    }
    vault::set(id, control, value.filter(|v| !v.is_empty()))
}

/// Qué secretos de la rutina ya tienen valor. Nunca se devuelve el valor.
pub fn secrets(id: &str) -> Vec<String> {
    let mut ids = get(id).map(|r| r.secret_ids()).unwrap_or_default();
    ids.retain(|c| vault::get(id, c).is_some());
    ids
}

/// Quita del almacén esas contraseñas y las devuelve, por si hay que deshacerlo. O todas, o ninguna.
fn take_secrets(id: &str, controls: &[String]) -> Result<Vec<(String, String)>, String> {
    let mut taken = Vec::new();
    for c in controls {
        // Sin poder leerla no se borra: después no habría forma de devolverla.
        let value = match vault::read(id, c).and_then(|v| vault::set(id, c, None).map(|()| v)) {
            Ok(v) => v,
            Err(e) => return Err(if give_secrets(id, &taken) { e } else { format!("{e} {LOST}") }),
        };
        taken.extend(value.map(|v| (c.clone(), v)));
    }
    Ok(taken)
}
const LOST: &str = "Alguna de sus contraseñas se perdió: escríbelas otra vez.";

/// Las pone donde estaban. Intenta todas aunque falle alguna.
fn give_secrets(id: &str, taken: &[(String, String)]) -> bool {
    taken.iter().filter(|(c, v)| vault::set(id, c, Some(v)).is_err()).count() == 0
}

#[cfg(not(test))]
mod vault {
    const SERVICE: &str = "ErvingMiranda.Maestro.Rutinas";

    fn entry(id: &str, control: &str) -> keyring::Result<keyring::Entry> {
        let name = format!("{id}/{control}");
        if cfg!(windows) {
            keyring::Entry::new_with_target(&format!("{SERVICE}/{name}"), SERVICE, &name)
        } else {
            keyring::Entry::new(SERVICE, &name)
        }
    }
    pub fn get(id: &str, control: &str) -> Option<String> {
        read(id, control).ok().flatten()
    }
    /// Que no se pueda leer no es lo mismo que no tenerla.
    pub fn read(id: &str, control: &str) -> Result<Option<String>, String> {
        match entry(id, control).and_then(|e| e.get_password()) {
            Ok(v) => Ok(Some(v)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err("Tu sistema no dejó leer su almacén de credenciales.".into()),
        }
    }
    pub fn set(id: &str, control: &str, value: Option<&str>) -> Result<(), String> {
        let done = entry(id, control).and_then(|e| match value {
            Some(v) => e.set_password(v),
            None => e.delete_credential(),
        });
        match done {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err("Tu sistema no pudo guardar el secreto en su almacén de credenciales.".into()),
        }
    }
}
#[cfg(test)]
use tests::vault;
