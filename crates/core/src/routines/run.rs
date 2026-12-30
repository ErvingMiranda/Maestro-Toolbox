//! Ejecuta una rutina de principio a fin y, pase lo que pase, recoge lo que dejó.
//!
//! Cada ejecución tiene su hilo, sus procesos y su carpeta desechable. Detenerla suelta solo eso.
//! Si Maestro se cierra de golpe, lo pendiente queda anotado y Windows cierra los procesos.
//! ponytail: en macOS y Linux un corte así los deja vivos; haría falta anotar cada grupo y cerrarlo al volver.

use super::{
    Control, ControlKind, Env, Kind, Memory, Routine, Setup, Step, Version, envs, get,
    git::{self, Repo},
    is_id, memory, remember, rename_keys, share,
    steps::{self, STOPPED, Stop, Vars, stopped},
    vault,
};
use crate::{apps, file_name, store, system, tex::Tree, when::now};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Component, Path, PathBuf},
    process::ExitStatus,
    sync::{
        Arc, Mutex, MutexGuard, OnceLock, PoisonError,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// Segundos de paciencia si el paso no dice otra cosa: ejecutar, estar listo y recoger.
const RUN: u64 = 30 * 60;
const READY: u64 = 5 * 60;
const LAST: u64 = 60;
/// Ejecuciones que se recuerdan de cada rutina.
const KEPT: usize = 20;
const MORE: &str = "Si solo va lento, dale más minutos de paciencia al editar el paso.";
/// Así empieza el aviso de que quedó algo, para retirarlo cuando deja de ser verdad.
const LEFT: &str = "No pude recogerlo todo.";
/// Las variables que lee el propio Maestro. Una opción llamada `home` no debe cambiarle a un paso dónde guarda todo.
pub(super) const MINE: [&str; 2] = ["MAESTRO_HOME", "MAESTRO_UI_LOG"];
const LOG_LIMIT: u64 = 2 << 20;
const LOW: u64 = 5 << 30;
const FULL: u64 = 1 << 30;
pub(super) const OTHER: &str =
    "Otra ventana de Maestro ya está ejecutando rutinas. Ciérrala para ejecutarlas o cambiarlas aquí.";

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Preparing,
    /// Espera una respuesta para seguir.
    Asking,
    Running,
    /// Todo está en marcha y se queda así hasta que lo detengas.
    Ready,
    Stopping,
    Done,
    /// El trabajo salió bien, pero no se pudo recoger todo.
    Unfinished,
    Failed,
    Stopped,
    /// Maestro se cerró antes de que terminara.
    Interrupted,
}

impl State {
    pub fn over(self) -> bool {
        matches!(self, Self::Done | Self::Unfinished | Self::Failed | Self::Stopped | Self::Interrupted)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mark {
    Pending,
    Running,
    /// Un servicio que ya responde.
    Ready,
    Done,
    Skipped,
    Failed,
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepView {
    pub label: String,
    /// `check`, `version` o el tipo del paso.
    pub kind: String,
    pub state: Mark,
    /// Lo último que dijo, o por qué se saltó o falló.
    pub detail: String,
    pub started: Option<i64>,
    pub ended: Option<i64>,
    /// De los que se hacen siempre al terminar.
    pub last: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub label: String,
    /// Sin los secretos que lleve dentro.
    pub target: String,
    /// La dirección entera, si lleva alguno. Solo en memoria.
    #[serde(skip)]
    real: Option<String>,
}

/// Una ejecución, tal como se muestra y se guarda en el historial.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunView {
    pub id: String,
    pub routine: String,
    pub name: String,
    pub icon: String,
    pub state: State,
    pub started: i64,
    pub ended: Option<i64>,
    pub version: Option<Version>,
    pub setup: Setup,
    /// Las opciones elegidas, en palabras.
    pub chosen: Vec<(String, String)>,
    pub ports: BTreeMap<String, u16>,
    pub steps: Vec<StepView>,
    pub notes: Vec<String>,
    /// Lo que abrió y se puede volver a abrir.
    pub links: Vec<Link>,
    pub problem: Option<String>,
    pub question: Option<String>,
    /// Quedó algo por recoger.
    #[serde(skip_deserializing)]
    pub can_clean: bool,
}

/// Lo necesario para recoger después lo que una ejecución no pudo. Sin secretos.
#[derive(Serialize, Deserialize)]
struct Leftover {
    routine: Routine,
    vars: BTreeMap<String, String>,
    dir: PathBuf,
    data: PathBuf,
    external: bool,
    began: bool,
    /// Ya se intentó recoger y un paso final falló.
    #[serde(default)]
    tried: bool,
}

struct Live {
    id: String,
    routine: String,
    view: Mutex<RunView>,
    stop: AtomicBool,
    answer: Mutex<Option<bool>>,
}

static LIVE: Mutex<Vec<Arc<Live>>> = Mutex::new(Vec::new());

fn hold<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Solo una ventana de Maestro ejecuta rutinas. Así se sabe qué ejecución sigue viva y cuál se cortó.
/// Para ejecutar hay que quedárselo (`keep`); para mirar basta con saber que no lo tiene otra.
pub(super) fn ours(keep: bool) -> bool {
    static OWNER: Mutex<Option<File>> = Mutex::new(None);
    let mut owner = hold(&OWNER);
    if owner.is_none() {
        let dir = store::home().join(super::DIR);
        let open = fs::create_dir_all(&dir).and_then(|_| File::create(dir.join(".en-uso")));
        let Ok(file) = open else { return false };
        // Otra ventana que solo mira lo tiene un instante, y eso no es estar ejecutando.
        let free = (0..5).any(|n| {
            thread::sleep(Duration::from_millis(5 * n));
            file.try_lock().is_ok()
        });
        if !keep {
            return free;
        }
        *owner = free.then_some(file);
    }
    owner.is_some()
}

fn past(id: &str) -> PathBuf {
    store::home().join(super::DIR).join("historial").join(id)
}

impl Live {
    fn edit<T>(&self, f: impl FnOnce(&mut RunView) -> T) -> T {
        f(&mut hold(&self.view))
    }
    /// Un historial que no se puede escribir no debe parar la rutina.
    fn save(&self) {
        let text = self.edit(|v| serde_json::to_string(v).unwrap_or_default());
        let _ = store::write(&format!("{}/historial/{}/ejecucion.json", super::DIR, self.id), &text);
    }
    fn state(&self, s: State) {
        self.edit(|v| {
            // Si ya se pidió detener, que no vuelva a parecer en marcha.
            if v.state != State::Stopping || s.over() {
                v.state = s;
            }
        });
        self.save();
    }
    fn note(&self, text: String) {
        self.edit(|v| v.notes.push(text));
    }
}

/// Un programa en marcha y el hilo que guarda lo que dice.
struct Process {
    at: usize,
    label: String,
    tree: Tree,
    log: thread::JoinHandle<()>,
    since: Instant,
    /// Cuándo dejó de escribir, que suele ser cuando se cerró. Puede descubrirse mucho después.
    quiet: Arc<OnceLock<Instant>>,
    /// La última vez que se le vio abierto: hay quien deja de escribir y sigue.
    seen: Instant,
    /// Ya escribió lo que su paso esperaba.
    said: Arc<AtomicBool>,
}

impl Process {
    /// Cierra el programa y todo lo que haya abierto, y espera a que se guarde lo último que dijo.
    fn end(self) {
        drop(self.tree);
        for _ in 0..40 {
            if self.log.is_finished() {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
    }
}

struct Job {
    live: Arc<Live>,
    routine: Routine,
    source: Option<super::Source>,
    vars: Vars,
    dir: PathBuf,
    data: PathBuf,
    env: Option<Env>,
    /// Los ajustes de Git de tu proyecto que valen en la copia.
    git: git::Settings,
    external: bool,
    /// Ya empezó algún paso, así que puede haber algo que recoger.
    began: bool,
    /// Con código de fuera, las opciones que son una contraseña aunque no estén marcadas.
    fed: Vec<String>,
    /// De cada paso que deja algo en la copia de trabajo, su resumen. Lo calcula `layers`.
    wanted: BTreeMap<usize, String>,
    /// Lo que un paso dice que necesita y no está en la versión.
    absent: BTreeMap<usize, Vec<String>>,
    services: Vec<Process>,
    /// Los reintentos gastados de cada paso, falle al empezar o cuando ya se había dado por abierto.
    retried: BTreeMap<usize, u32>,
    /// El servicio que se cayó mientras se daba otro paso, y por qué.
    fallen: Option<String>,
}

// --- Lo que se pide desde fuera ---

pub fn start(id: &str, setup: Setup) -> Result<String, String> {
    if !ours(true) {
        return Err(OTHER.into());
    }
    let routine = get(id)?;
    if let Some(gap) = share::gap(&routine) {
        return Err(format!(
            "A «{}» le falta algo de este equipo: {gap}. Ábrela en Rutinas y pulsa «Adaptar».",
            routine.name
        ));
    }
    let git = routine.repo.is_some();
    // Sin versión elegida es la de siempre, aunque la última vez se eligiera otra.
    let source = setup.source.filter(|_| git);
    let given = setup.values;
    let setup = Setup { source, values: routine.values(&given) };
    // Antes de tomar el turno: el sistema puede preguntar por el llavero, y lo que está en marcha no tiene que esperar.
    let secrets = secrets(&routine)?;
    let mut live = hold(&LIVE);
    if MOVING.load(Relaxed) {
        return Err(
            "Estoy cambiando de sitio las copias de trabajo. Espera a que termine y vuelve a ejecutarla.".into()
        );
    }
    if !git && live.iter().any(|l| l.routine == id) {
        return Err(format!("«{}» ya está en marcha.", routine.name));
    }
    let mut notes = Vec::new();
    for (c, was) in routine.controls.iter().filter_map(|c| Some((c, given.get(&c.id)?))) {
        if c.kind == ControlKind::Choice && !c.admits(was) {
            let now = &setup.values[&c.id];
            let now = c.options.iter().find(|o| o.value == *now).map_or(now, |o| &o.label);
            notes.push(format!("«{was}» ya no está entre lo que ofrece «{}». Esta vez usa «{now}».", c.label));
        }
    }
    let mut used: Vec<u16> =
        live.iter().flat_map(|l| l.edit(|v| v.ports.values().copied().collect::<Vec<_>>())).collect();
    let mut ports = BTreeMap::new();
    for (name, &prefer) in &routine.ports {
        let p = steps::port(prefer, &used)?;
        if p != prefer && prefer != 0 {
            notes.push(format!("El puerto {prefer} está ocupado. Esta vez «{name}» usa el {p}."));
        }
        used.push(p);
        ports.insert(name.clone(), p);
    }
    let run = new_folder()?;
    let data = envs::data().join(&run);
    let dir = routine.folder.clone().unwrap_or_else(|| data.clone());
    let mut vars = vars(&routine, &run, &setup, &ports, secrets)?;
    for (name, path) in [("datos", &data), ("carpeta", &dir)] {
        vars.map.insert(name.into(), path.to_string_lossy().into_owned());
    }
    let view = RunView {
        id: run.clone(),
        routine: id.into(),
        name: routine.name.clone(),
        icon: routine.icon.clone(),
        state: State::Preparing,
        started: now(),
        ended: None,
        version: None,
        chosen: chosen(&routine, &setup.values),
        setup,
        ports,
        steps: step_views(&routine),
        notes,
        links: Vec::new(),
        problem: None,
        question: None,
        can_clean: false,
    };
    let one = Arc::new(Live {
        id: run.clone(),
        routine: id.into(),
        stop: AtomicBool::new(false),
        answer: Mutex::new(None),
        view: Mutex::new(view),
    });
    one.save();
    live.push(one.clone());
    let source = one.edit(|v| v.setup.source.clone());
    let job = Job {
        live: one,
        routine,
        source,
        vars,
        dir,
        data,
        env: None,
        git: Vec::new(),
        external: false,
        began: false,
        fed: Vec::new(),
        wanted: BTreeMap::new(),
        absent: BTreeMap::new(),
        services: Vec::new(),
        retried: BTreeMap::new(),
        fallen: None,
    };
    thread::spawn(move || job.drive());
    Ok(run)
}

/// Pide que se detenga. Puede tardar un momento: antes recoge lo suyo.
pub fn stop(run: &str) {
    if let Some(l) = hold(&LIVE).iter().find(|l| l.id == run) {
        l.stop.store(true, Relaxed);
        l.edit(|v| v.state = State::Stopping);
    }
}

/// Contesta a lo que preguntó una ejecución.
pub fn answer(run: &str, yes: bool) {
    if let Some(l) = hold(&LIVE).iter().find(|l| l.id == run) {
        *hold(&l.answer) = Some(yes);
    }
}

/// Las que están en marcha.
pub fn active() -> Vec<RunView> {
    hold(&LIVE).iter().map(|l| l.edit(|v| v.clone())).collect()
}

fn stored(id: &str) -> Option<RunView> {
    if !is_id(id) {
        return None;
    }
    let mut v: RunView = serde_json::from_str(&fs::read_to_string(past(id).join("ejecucion.json")).ok()?).ok()?;
    if v.id != id {
        return None;
    }
    if !v.state.over() {
        v.state = State::Interrupted;
    }
    // Lo que se lee del disco no está en marcha, tampoco un paso final que se cortó mientras se recogía.
    for s in v.steps.iter_mut().filter(|s| matches!(s.state, Mark::Running | Mark::Ready)) {
        s.state = Mark::Stopped;
    }
    // Un enlace con un secreto se guardó tapado, y así ya no lleva a ninguna parte.
    v.links.retain(|l| !l.target.contains(steps::HIDDEN));
    v.can_clean = past(id).join("pendiente.json").is_file();
    // Lo que manda es si queda algo. Al recogerlo deja de estar a medias, y en las de antes solo estaba anotado ahí.
    if matches!(v.state, State::Done | State::Unfinished) {
        v.state = if v.can_clean { State::Unfinished } else { State::Done };
    }
    Some(v)
}

/// Las que ya terminaron, la más reciente primero.
pub fn history() -> Vec<RunView> {
    // Si las rutinas son de otra ventana, no se sabe cuáles siguen vivas.
    let sure = ours(false);
    let live: Vec<String> = hold(&LIVE).iter().map(|l| l.id.clone()).collect();
    let dirs = fs::read_dir(store::home().join(super::DIR).join("historial")).into_iter().flatten().flatten();
    let ids = dirs.filter_map(|e| e.file_name().into_string().ok()).filter(|id| is_id(id) && !live.contains(id));
    let mut list: Vec<RunView> =
        ids.filter_map(|id| stored(&id)).filter(|v| sure || v.state != State::Interrupted).collect();
    list.sort_by(|a, b| b.id.cmp(&a.id));
    list
}

/// Una ejecución, siga en marcha o no.
pub fn view(run: &str) -> Option<RunView> {
    let live = hold(&LIVE).iter().find(|l| l.id == run).map(|l| l.edit(|v| v.clone()));
    live.or_else(|| stored(run))
}

/// Lo último que escribió un paso.
pub fn log(run: &str, step: usize) -> String {
    const SHOWN: u64 = 128 << 10;
    let read = || -> io::Result<String> {
        let mut f = File::open(past(run).join(format!("{step}.txt")))?;
        let len = f.metadata()?.len();
        f.seek(SeekFrom::Start(len.saturating_sub(SHOWN)))?;
        let mut bytes = Vec::new();
        f.read_to_end(&mut bytes)?;
        let text = String::from_utf8_lossy(&bytes);
        // Si se corta, que empiece en una línea entera.
        let cut = if len > SHOWN { text.find('\n').map_or(0, |i| i + 1) } else { 0 };
        Ok(text[cut..].into())
    };
    if is_id(run) { read().unwrap_or_default() } else { String::new() }
}

/// Vuelve a abrir algo que esa ejecución ya abrió.
pub fn run_open(run: &str, link: usize) -> Result<(), String> {
    let v = view(run).ok_or("Esa ejecución ya no existe.")?;
    let l = v.links.get(link).ok_or("Ese enlace ya no existe.")?;
    open(l.real.as_ref().unwrap_or(&l.target), Path::new("")).map(drop)
}

fn leftover(run: &str) -> Option<Leftover> {
    serde_json::from_str(&fs::read_to_string(past(run).join("pendiente.json")).ok()?).ok()
}

/// Dónde trabajaron las ejecuciones que dejaron algo por recoger. Sus pasos finales necesitan encontrar esa carpeta
/// como estaba. Se lee del disco, así que vale también para las que se cortaron.
pub(super) fn held() -> Vec<PathBuf> {
    let dirs = fs::read_dir(past("")).into_iter().flatten().flatten();
    let ids = dirs.filter_map(|e| e.file_name().into_string().ok());
    // Una que ya no se puede leer tampoco se puede recoger ni descartar: no debe bloquear nada.
    ids.filter_map(|id| leftover(&id).filter(|_| stored(&id).is_some())).map(|l| l.dir).collect()
}

/// La ruta sale de un archivo: solo se borra si es sin duda la carpeta desechable de esa ejecución.
fn disposable(data: &Path, run: &str) -> bool {
    data.ends_with(Path::new("datos").join(run))
}

/// Las que se están recogiendo ahora.
static CLEANING: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Hace algo que necesita que no haya ninguna en marcha, y mientras tanto no deja empezar otra.
pub(super) fn still<T>(work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    {
        let live = hold(&LIVE);
        if !live.is_empty() || MOVING.swap(true, Relaxed) {
            return Err("Hay rutinas en marcha. Detenlas antes de cambiar la carpeta.".into());
        }
    }
    let done = work();
    MOVING.store(false, Relaxed);
    done
}
static MOVING: AtomicBool = AtomicBool::new(false);

/// ¿Se está recogiendo alguna de esta rutina?
pub(super) fn collecting(routine: &str) -> bool {
    hold(&CLEANING).clone().iter().any(|r| stored(r).is_some_and(|v| v.routine == routine))
}

/// ¿Se está recogiendo alguna? No cuenta como en marcha, pero cerrar Maestro ahora la dejaría a medias.
pub fn cleaning() -> bool {
    !hold(&CLEANING).is_empty()
}

/// Aparta una ejecución terminada mientras se hace algo con lo que dejó, para que no se haga dos veces a la vez.
/// Con `quiet`, tampoco mientras trabaja en el mismo sitio otra de su rutina: apagaría lo que esa tiene encendido.
fn alone<T>(run: &str, quiet: bool, work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    if !ours(true) {
        return Err(OTHER.into());
    }
    let live = hold(&LIVE);
    if live.iter().any(|l| l.id == run) {
        return Err("Esa ejecución sigue en marcha.".into());
    }
    // Con un repositorio cada una tiene su copia, y no se estorban.
    if quiet
        && let Some(v) = leftover(run).filter(|l| l.routine.repo.is_none()).and_then(|_| stored(run))
        && live.iter().any(|l| l.routine == v.routine)
    {
        return Err(format!("«{}» está en marcha otra vez. Detenla antes de recoger lo anterior.", v.name));
    }
    let mut now = hold(&CLEANING);
    if now.iter().any(|r| r == run) {
        return Err("Ya lo estoy recogiendo.".into());
    }
    now.push(run.into());
    drop((now, live));
    let done = work();
    hold(&CLEANING).retain(|r| r != run);
    done
}

/// Recoge lo que dejó una ejecución que se cortó.
pub fn clean(run: &str) -> Result<(), String> {
    alone(run, true, || collect(run, None))
}

/// Da por perdida una ejecución: la olvida con su carpeta desechable. Lo que dejara en otro sitio sigue ahí.
pub fn forget(run: &str) -> Result<(), String> {
    alone(run, false, || {
        // Aunque no se entienda lo anotado: si no, no habría forma de quitarla.
        if !is_id(run) || !past(run).is_dir() {
            return Err("Esa ejecución ya no existe.".into());
        }
        let data = leftover(run).map(|l| l.data).filter(|d| disposable(d, run));
        let gone = data.map(|d| envs::remove(&d).map_err(|e| (d, e)));
        fs::remove_dir_all(past(run)).map_err(|e| format!("No pude borrar su historial: {e}"))?;
        // Aunque esa carpeta no se deje borrar, la ejecución se olvida: si no, la rutina no se podría eliminar nunca.
        match gone {
            Some(Err((d, e))) => {
                Err(format!("La descarté, pero no pude borrar {}: {e} Puedes borrarla tú.", d.display()))
            }
            _ => Ok(()),
        }
    })
}

fn collect(run: &str, stop: Stop) -> Result<(), String> {
    let mut view = stored(run).ok_or("Esa ejecución ya no existe.")?;
    if !view.can_clean {
        return Ok(());
    }
    let mut left = leftover(run).ok_or("No entiendo lo que quedó anotado.")?;
    left.routine = left.routine.lean();
    // Si desde entonces corregiste cómo se recoge, vale lo corregido. Lo de fuera se recoge como se autorizó.
    if !left.external
        && let Ok(now) = get(&view.routine)
        && now.finally != left.routine.finally
    {
        // Lo que ya salió bien y sigue igual no se repite.
        let shown = view.steps.iter().filter(|s| s.last).cloned();
        let mut before: Vec<(Step, StepView)> =
            left.routine.finally.drain(..).zip(shown).filter(|(s, v)| s.label == v.label).collect();
        // Ni cómo se llama ni cuánto se le espera cambian lo que ya hizo.
        let does = |s: &Step| Step { label: String::new(), limit: 0, retries: 0, optional: false, ..s.clone() };
        view.steps.retain(|s| !s.last);
        for (step, new) in now.finally.iter().zip(step_views(&now).into_iter().filter(|s| s.last)) {
            let done = before.iter().position(|(s, v)| does(s) == does(step) && v.state == Mark::Done);
            let label = new.label.clone();
            view.steps.push(done.map_or(new, |i| StepView { label, ..before.remove(i).1 }));
        }
        // Con el valor de siempre en vez del que tuvo, lo corregido borraría o apagaría otra cosa.
        let lacks = |c: &&Control| c.kind != ControlKind::Secret && !left.vars.get(&c.id).is_some_and(|v| c.admits(v));
        if let Some(c) = now.controls.iter().filter(lacks).find(|c| now.finally.iter().any(|s| s.uses(&c.id))) {
            return Err(format!(
                "Sus pasos finales usan ahora «{}», y no sé cuánto valía en esa ejecución. Vuelve a dejarlos sin esa opción o descarta la ejecución.",
                c.label
            ));
        }
        left.vars.extend(now.values(&left.vars));
        (left.routine.controls, left.routine.finally) = (now.controls, now.finally);
    }
    // Mientras quede algo por recoger, nadie toca esa copia. Si aun así tiene otra versión, no es la suya.
    let env = envs::at(&left.dir);
    let tried = left.tried;
    if let (Some(e), Some(v)) = (&env, &view.version)
        && left.began
        && !left.routine.finally.is_empty()
        && e.sha != v.sha
    {
        return Err("La copia donde trabajó ya tiene otra versión, y sus pasos finales no deben hacerse ahí.".into());
    }
    let mut vars = Vars { map: left.vars, secrets: Vec::new() };
    let fed = if left.external { share::secretive(&left.routine) } else { Vec::new() };
    for id in left.routine.secret_ids().into_iter().filter(|_| !left.external) {
        let value = vault::read(&view.routine, &id)?.unwrap_or_default();
        vars.secrets.push(value.clone());
        vars.map.insert(id, value);
    }
    let repo = left.routine.repo.as_deref().filter(|_| env.is_some());
    let git = repo.map(|p| git::given(p, left.external)).unwrap_or_default();
    // Los valores al azar no se guardaron. Para cerrar algo basta con que haya uno.
    chance(&mut vars, &left.routine.finally)?;
    let live = Live {
        id: run.into(),
        routine: view.routine.clone(),
        stop: AtomicBool::new(false),
        answer: Mutex::new(None),
        view: Mutex::new(view),
    };
    let mut job = Job {
        live: Arc::new(live),
        routine: left.routine,
        source: None,
        vars,
        dir: left.dir,
        data: left.data,
        env,
        git,
        external: left.external,
        began: left.began,
        fed,
        wanted: BTreeMap::new(),
        absent: BTreeMap::new(),
        services: Vec::new(),
        retried: BTreeMap::new(),
        fallen: None,
    };
    if !job.external && job.began {
        // Con la contraseña vacía el paso haría otra cosa, y se daría por recogido.
        let first = job.first() + job.routine.steps.len();
        let left = job.live.edit(|v| v.steps[first..].iter().map(|s| s.state != Mark::Done).collect::<Vec<_>>());
        let waits: Vec<&Step> =
            job.routine.finally.iter().zip(left).filter(|(s, left)| *left && job.applies(s)).map(|(s, _)| s).collect();
        let empty =
            |c: &&Control| c.kind == ControlKind::Secret && job.vars.map.get(&c.id).is_none_or(String::is_empty);
        if let Some(c) = job.routine.controls.iter().filter(empty).find(|c| waits.iter().any(|s| s.marks(&c.id))) {
            return Err(format!(
                "Sus pasos finales usan la contraseña «{}», y ya no está guardada. Escríbela otra vez en la rutina, en una opción de tipo Secreto, o descarta la ejecución.",
                c.label
            ));
        }
        // Lo corregido, antes de hacer nada: si esto se corta, los pasos y lo que se anotó de ellos hablan de lo mismo.
        job.live.save();
        job.jot_as(tried);
    }
    let done = job.tidy(stop);
    if !done.as_ref().is_err_and(|e| e == STOPPED) {
        job.live.edit(|v| v.notes.retain(|n| !n.starts_with(LEFT)));
    }
    if let Err(e) = done.as_ref()
        && e != STOPPED
    {
        job.live.note(e.clone());
        job.jot_as(true); // también si solo falló borrar la carpeta: a la segunda ya no se insiste
    }
    job.live.save();
    done
}

/// Pone al día las ejecuciones terminadas cuando cambian las opciones de su rutina: sus identificadores nuevos y, de un
/// texto que ahora es una contraseña (`hidden`), nada de lo que valía. Una que se quitó va con el nombre vacío.
pub(super) fn revise(
    routine: &str,
    renamed: &BTreeMap<String, String>,
    hidden: &BTreeSet<String>,
) -> Result<(), String> {
    // Si uno no se deja, los demás se limpian igual.
    let mut done = Ok(());
    for mut v in history().into_iter().filter(|v| v.routine == routine) {
        let file = |name: &str| format!("{}/historial/{}/{name}", super::DIR, v.id);
        let secrets: Vec<String> = hidden.iter().filter_map(|c| v.setup.values.remove(c)).collect();
        let vars = Vars { secrets, ..Vars::default() };
        // Lo que se recortó para enseñarlo pudo quedarse con media.
        let hide = |t: &str| vars.hide(t).split_inclusive(CUT).map(|t| vars.trimmed(t)).collect::<String>();
        if vars.secrets.iter().any(|s| !s.trim().is_empty()) {
            let said = v.steps.iter_mut().map(|s| &mut s.detail).chain(&mut v.notes).chain(&mut v.problem);
            let said = said.chain(v.links.iter_mut().map(|l| &mut l.target));
            said.chain(v.chosen.iter_mut().map(|(_, word)| word)).for_each(|t| *t = hide(t));
            // Hasta que no estén limpios todos, aquí sigue el valor: sin él, al volver a guardar no se sabría qué quitar.
            let mut clear = Ok(());
            for n in 0..v.steps.len() {
                let text = match fs::read(past(&v.id).join(format!("{n}.txt"))) {
                    Ok(b) => String::from_utf8_lossy(&b).into_owned(),
                    Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                    Err(e) => {
                        clear = clear.and(Err(e.to_string()));
                        continue;
                    }
                };
                let clean = hide(&text);
                if clean != text {
                    clear = clear.and(store::write(&file(&format!("{n}.txt")), &clean));
                }
            }
            if clear.is_err() {
                done = done.and(clear);
                continue;
            }
        }
        rename_keys(&mut v.setup.values, renamed);
        done = done.and(store::write(&file("ejecucion.json"), &serde_json::to_string(&v).unwrap_or_default()));
        // Lo de fuera se recoge como se autorizó, con los nombres que tenía.
        if let Some(mut left) = leftover(&v.id).filter(|l| !l.external) {
            rename_keys(&mut left.vars, renamed);
            // También en sus pasos: si no, lo que ya salió bien parecería otro y se repetiría.
            left.routine.rename(renamed);
            done = done.and(store::write(&file("pendiente.json"), &serde_json::to_string(&left).unwrap_or_default()));
        }
    }
    done.map_err(|e| {
        format!(
            "Lo que escribiste en esa opción está en el registro de una ejecución anterior y no pude quitarlo: {e}. Cierra el programa que lo tenga abierto, o borra el historial de esta rutina, y vuelve a guardar."
        )
    })
}

/// Olvida las ejecuciones terminadas de una rutina. Las que tienen algo por recoger se conservan.
pub fn clear_history(routine: &str) {
    for v in history().into_iter().filter(|v| v.routine == routine && !v.can_clean) {
        let _ = fs::remove_dir_all(past(&v.id));
    }
}

/// Detiene todo y espera, hasta donde alcance la paciencia, a que cada una recoja lo suyo.
pub fn quit(patience: Duration) {
    for l in hold(&LIVE).iter() {
        l.stop.store(true, Relaxed);
        l.edit(|v| v.state = State::Stopping);
    }
    let start = Instant::now();
    while (!hold(&LIVE).is_empty() || cleaning()) && start.elapsed() < patience {
        thread::sleep(Duration::from_millis(50));
    }
}

// --- Preparar ---

/// El nombre de cada ejecución es también el de su carpeta: ordena por fecha y sirve para nombrar cosas suyas.
fn new_folder() -> Result<String, String> {
    let base = past("");
    let fail = |e: io::Error| format!("No pude guardar en {}: {e}", base.display());
    fs::create_dir_all(&base).map_err(fail)?;
    let mut ms = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
    loop {
        let id = format!("{ms:x}");
        match fs::create_dir(base.join(&id)) {
            Ok(()) => return Ok(id),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => ms += 1,
            Err(e) => return Err(fail(e)),
        }
    }
}

fn step_views(r: &Routine) -> Vec<StepView> {
    let new = |label: &str, kind: &str, last| StepView {
        label: label.into(),
        kind: kind.into(),
        state: Mark::Pending,
        detail: String::new(),
        started: None,
        ended: None,
        last,
    };
    let of = |s: &Step, last| {
        let kind = match s.kind {
            Kind::Run => "run",
            Kind::Serve => "serve",
            Kind::Copy => "copy",
            Kind::Open => "open",
        };
        new(&s.label, kind, last)
    };
    let mut out = vec![new("Comprobar lo necesario", "check", false)];
    out.extend(r.repo.iter().map(|_| new("Preparar la versión", "version", false)));
    out.extend(r.steps.iter().map(|s| of(s, false)));
    out.extend(r.finally.iter().map(|s| of(s, true)));
    out
}

fn chosen(r: &Routine, values: &BTreeMap<String, String>) -> Vec<(String, String)> {
    let word = |c: &Control| {
        let v = values.get(&c.id)?;
        Some(match c.kind {
            ControlKind::Switch if v == "true" => "sí".into(),
            ControlKind::Switch => "no".into(),
            ControlKind::Choice => c.options.iter().find(|o| o.value == *v).map_or(v, |o| &o.label).clone(),
            ControlKind::File | ControlKind::Folder => file_name(Path::new(v)),
            ControlKind::Text => v.clone(),
            ControlKind::Secret => return None,
        })
    };
    r.controls.iter().filter_map(|c| Some((c.label.clone(), word(c)?))).collect()
}

fn random() -> Result<String, String> {
    let mut b = [0u8; 32];
    getrandom::getrandom(&mut b).map_err(|e| format!("Tu sistema no me dio un valor al azar: {e}"))?;
    Ok(b.iter().map(|b| format!("{b:02x}")).collect())
}

/// Da un valor a cada `{azar.…}` que lo necesite.
fn chance<'a>(v: &mut Vars, steps: impl IntoIterator<Item = &'a Step>) -> Result<(), String> {
    for text in steps.into_iter().flat_map(Step::texts) {
        for name in steps::names(text)?.into_iter().filter(|n| n.starts_with("azar.")) {
            if !v.map.contains_key(name) {
                let value = random()?;
                v.secrets.push(value.clone());
                v.map.insert(name.into(), value);
            }
        }
    }
    Ok(())
}

fn secrets(r: &Routine) -> Result<Vec<(String, String)>, String> {
    r.secret_ids().into_iter().map(|id| Ok((id.clone(), vault::read(&r.id, &id)?.unwrap_or_default()))).collect()
}

fn vars(
    r: &Routine,
    run: &str,
    setup: &Setup,
    ports: &BTreeMap<String, u16>,
    secrets: Vec<(String, String)>,
) -> Result<Vars, String> {
    let mut v = Vars { map: setup.values.clone(), secrets: Vec::new() };
    for (id, value) in secrets {
        v.secrets.push(value.clone());
        v.map.insert(id, value);
    }
    for (name, port) in ports {
        v.map.insert(format!("puerto.{name}"), port.to_string());
    }
    chance(&mut v, r.steps.iter().chain(&r.finally))?;
    let time = chrono::Local::now();
    let mut set = |k: &str, value: String| v.map.insert(k.into(), value);
    set("ejecucion", run.into());
    set("hoy", time.format("%Y-%m-%d").to_string());
    set("ahora", time.format("%Y-%m-%d_%H-%M-%S").to_string());
    set("rama", String::new());
    set("commit", String::new());
    Ok(v)
}

/// Un respiro antes de repetir: lo que falla por ir justo de tiempo o de red suele salir poco después.
fn breathe(stop: Stop) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(2) && !stopped(stop) {
        thread::sleep(Duration::from_millis(50));
    }
}

/// Con qué nombre recibe un programa cada marcador.
pub(super) fn variable(name: &str) -> String {
    format!("MAESTRO_{}", name.replace('.', "_").to_uppercase())
}

fn code(status: ExitStatus) -> String {
    status.code().map_or("una señal del sistema".into(), |c| format!("el código {c}"))
}

/// Abre un enlace, una carpeta, un documento o una aplicación. Un programa suelto no: para eso está ejecutar.
fn open(target: &str, base: &Path) -> Result<String, String> {
    let low = target.to_ascii_lowercase();
    if low.starts_with("http://") || low.starts_with("https://") {
        return system::open_url(target).map(|_| target.into());
    }
    let path = base.join(target);
    if path.exists() {
        return system::open_path(&path).map(|_| path.to_string_lossy().into_owned());
    }
    if target.contains(['/', '\\']) {
        return Err(format!("no encuentro {target}."));
    }
    if !apps::AVAILABLE {
        return Err(format!(
            "no encuentro {target}. Si es una aplicación, abrirla por su nombre solo funciona en Windows: aquí, usa un paso que ejecute un programa."
        ));
    }
    let new = || apps::App { id: String::new(), name: target.into() };
    apps::open(&apps::best(target, apps::known()).unwrap_or_else(new)).map(|_| target.into())
}

// --- Ejecutar ---

impl Job {
    fn drive(mut self) {
        let result = self.work();
        let mirror = self.env.as_ref().map(|e| e.mirror.clone());
        self.close(result);
        hold(&LIVE).retain(|l| !Arc::ptr_eq(l, &self.live));
        // Lo que sigue ya no lo espera nadie.
        envs::trim(&self.live.routine);
        let dirty = self.live.edit(|v| v.version.as_ref().is_some_and(|v| v.changes > 0));
        if let Some(mirror) = mirror.filter(|_| dirty) {
            Repo::sweep(&mirror, || false);
        }
        // Solo sobran las antiguas que ya no tienen nada pendiente.
        for old in history().iter().filter(|v| v.routine == self.live.routine && !v.can_clean).skip(KEPT) {
            let _ = fs::remove_dir_all(past(&old.id));
        }
    }

    /// Hace algo mientras el paso `at` se muestra en curso, y anota cómo acabó.
    fn doing(
        &mut self,
        at: usize,
        work: impl FnOnce(&mut Self) -> Result<(Mark, String), String>,
    ) -> Result<(), String> {
        self.live.edit(|v| (v.steps[at].state, v.steps[at].started) = (Mark::Running, Some(now())));
        self.live.save();
        // Lo que se muestra también se guarda en el historial: ahí no va ningún secreto.
        let done = match work(self) {
            Ok((mark, detail)) => Ok((mark, self.vars.hide(&detail))),
            // Es una señal, no un texto: con un secreto de una letra dejaría de reconocerse.
            Err(e) if e == STOPPED => Err(e),
            Err(e) => Err(self.vars.hide(&e)),
        };
        self.live.edit(|v| {
            let s = &mut v.steps[at];
            let (state, detail) = match &done {
                Ok((m, d)) => (*m, d.clone()),
                Err(e) if e == STOPPED => (Mark::Stopped, String::new()),
                Err(e) => (Mark::Failed, e.clone()),
            };
            s.state = state;
            // Sin nada mejor que decir, vale lo último que escribió el programa.
            if !detail.is_empty() {
                s.detail = detail;
            }
            s.ended = (state != Mark::Ready).then(now);
        });
        self.live.save();
        done.map(drop)
    }

    fn work(&mut self) -> Result<(), String> {
        let live = self.live.clone();
        let stop: Stop = Some(&live.stop);
        self.doing(0, |j| j.check(stop))?;
        if stopped(stop) {
            return Err(STOPPED.into());
        }
        fs::create_dir_all(&self.data).map_err(|e| format!("No pude crear {}: {e}", self.data.display()))?;
        self.jot();
        if let Some(repo) = self.routine.repo.clone() {
            self.doing(1, |j| j.version(&repo, stop))?;
            // La copia de trabajo ya tiene su sitio definitivo.
            self.jot();
        }
        if stopped(stop) {
            return Err(STOPPED.into());
        }
        self.live.state(State::Running);
        self.began = true;
        self.jot();
        let first = self.first();
        for (n, step) in self.routine.steps.clone().iter().enumerate() {
            if stopped(stop) {
                return Err(STOPPED.into());
            }
            self.watch(stop)?;
            let at = first + n;
            if !self.applies(step) {
                self.skip(at, "No hace falta con estas opciones");
                continue;
            }
            if self.withheld(step) {
                self.skip(at, "El código de fuera no recibe tus datos");
                continue;
            }
            // El resumen es de la versión. Si a este paso le llega otra cosa, ni se salta ni se da por hecho después.
            let sure = !self.wanted.contains_key(&n)
                || step.inputs.is_empty()
                || git::untouched(&self.dir, &self.git, &step.inputs, &step.outputs);
            if let Some(l) = self.absent.get(&n).filter(|_| sure) {
                self.live.note(format!(
                    "No encuentro «{}» en esta versión, así que «{}» no notará sus cambios. Mira que esté bien escrito, con sus mayúsculas.",
                    l.join("» ni «"),
                    step.label
                ));
            }
            if sure && self.unchanged(n, step) {
                self.skip(at, "Sin cambios desde la última vez");
                continue;
            }
            if !sure {
                self.again(n);
            }
            self.begin(n)?;
            match self.doing(at, |j| j.step(at, step, stop, if step.kind == Kind::Serve { READY } else { RUN })) {
                Ok(()) => self.done(n, step),
                Err(e) if e == STOPPED => return Err(self.fallen.take().unwrap_or(e)),
                Err(e) if step.optional => {
                    self.again(n);
                    self.live.note(format!("«{}» no salió bien y seguí sin él: {e}", step.label));
                }
                Err(e) => return Err(format!("«{}»: {e}", step.label)),
            }
        }
        // Copiar o abrir no los vigila: alguno pudo cerrarse durante el último paso.
        self.watch(stop)?;
        if self.services.is_empty() {
            return Ok(());
        }
        // Si ningún paso abrió nada, al menos se puede abrir lo que está funcionando.
        if self.live.edit(|v| v.links.is_empty()) {
            let up = |at: usize| self.live.edit(|v| v.steps[at].state == Mark::Ready);
            let mut web =
                self.routine.steps.iter().enumerate().filter(|(n, s)| s.ready.starts_with("http") && up(first + n));
            if let Some((_, s)) = web.next() {
                self.link("Abrir", self.vars.fill(&s.ready)?);
            }
        }
        self.live.state(State::Ready);
        while !self.services.is_empty() {
            if stopped(stop) {
                return Err(STOPPED.into());
            }
            self.watch(stop)?;
            thread::sleep(Duration::from_millis(200));
        }
        Ok(())
    }

    /// Algo que se puede volver a abrir.
    fn link(&self, label: &str, target: String) {
        let shown = self.vars.hide(&target);
        let real = Some(target).filter(|t| *t != shown);
        self.live.edit(|v| v.links.push(Link { label: label.into(), target: shown, real }));
    }

    /// En qué lugar de la lista está el primer paso de la rutina.
    fn first(&self) -> usize {
        1 + usize::from(self.routine.repo.is_some())
    }

    fn applies(&self, s: &Step) -> bool {
        s.when.iter().all(|w| self.vars.map.get(&w.control).is_some_and(|v| *v == w.is))
    }

    /// Copiar o abrir algo tuyo no tiene sentido con código de fuera: ahí no llega, y sin ese dato la ruta sería otra.
    fn withheld(&self, s: &Step) -> bool {
        let personal = |n: &&str| self.routine.controls.iter().any(|c| c.id == *n && self.private(c));
        self.external
            && matches!(s.kind, Kind::Copy | Kind::Open)
            && s.texts().iter().any(|t| steps::names(t).unwrap_or_default().iter().any(personal))
    }

    /// Lo que el código de fuera no recibe: tus datos, tus contraseñas y lo que acaba siendo una.
    fn private(&self, c: &Control) -> bool {
        c.personal || c.kind == ControlKind::Secret || self.fed.contains(&c.id)
    }

    /// Los marcadores que se pueden anotar y dar a cualquier programa: todos menos los secretos. Se mira cuál es y no
    /// cuánto vale, porque uno corto puede coincidir con otra opción.
    fn known(&self) -> BTreeMap<String, String> {
        let secret = self.routine.secret_ids();
        let known = |(k, v): &(String, String)| v.is_empty() || !(k.starts_with("azar.") || secret.contains(k));
        self.vars.map.clone().into_iter().filter(known).collect()
    }

    fn skip(&self, at: usize, why: &str) {
        self.live.edit(|v| (v.steps[at].state, v.steps[at].detail) = (Mark::Skipped, why.into()));
    }

    /// Lo que se puede saber antes de tocar nada: mejor ahora que a mitad.
    fn check(&mut self, stop: Stop) -> Result<(Mark, String), String> {
        // Si se está recogiendo otra de esta rutina, lo que apague al final sería lo que se encendiera ahora.
        while collecting(&self.live.routine) {
            if stopped(stop) {
                return Err(STOPPED.into());
            }
            thread::sleep(Duration::from_millis(50));
        }
        let mut left = 0;
        for old in history().iter().filter(|v| v.routine == self.live.routine && v.can_clean) {
            // Lo que ya falló no se repite en cada inicio: para eso está su botón.
            let tried = leftover(&old.id).is_none_or(|l| l.tried);
            match if tried { Err(String::new()) } else { alone(&old.id, false, || collect(&old.id, stop)) } {
                Ok(()) => {}
                Err(e) if e == STOPPED => return Err(e),
                Err(_) => left += 1,
            }
        }
        if left > 0 {
            let of =
                if left == 1 { "una ejecución anterior".into() } else { format!("{left} ejecuciones anteriores") };
            self.live.note(format!("Queda algo por recoger de {of}. Ábrela en «Anteriores» para ver por qué."));
        }
        let mut missing: Vec<String> = Vec::new();
        let active: Vec<&Step> =
            self.routine.steps.iter().chain(&self.routine.finally).filter(|s| self.applies(s)).collect();
        for s in &active {
            if let Some(name) = s.cmd.first().and_then(|c| steps::needs(c))
                && steps::locate(name, None).is_none()
                && !missing.iter().any(|m| m == name)
            {
                missing.push(name.into());
            }
        }
        if !missing.is_empty() {
            return Err(format!(
                "No encuentro {} en este equipo. Instala lo que falta o revisa que esté en el PATH, y vuelve a probar.",
                missing.join(" ni ")
            ));
        }
        for c in &self.routine.controls {
            let value = self.vars.map.get(&c.id).map_or("", |v| v);
            // Una contraseña solo llega por su marcador. Lo demás, también como variable.
            let used = |s: &&Step| s.marks(&c.id) || c.kind != ControlKind::Secret && s.reads(&c.id);
            let used = active.iter().any(used);
            let there = match c.kind {
                ControlKind::File => Path::new(value).is_file(),
                ControlKind::Folder => Path::new(value).is_dir(),
                ControlKind::Secret => !value.is_empty(),
                _ => true,
            };
            if used && !there {
                return Err(match value {
                    "" => format!("Falta elegir «{}».", c.label),
                    _ => format!("No encuentro «{}» en {value}. Si lo moviste, elige dónde está ahora.", c.label),
                });
            }
        }
        if self.routine.repo.is_some() {
            envs::reachable()?;
            match envs::free() {
                Some(n) if n < FULL => {
                    return Err(format!(
                        "Queda muy poco espacio en {}. Libera al menos 1 GB o cambia la carpeta de los entornos.",
                        envs::root().display()
                    ));
                }
                Some(n) if n < LOW => {
                    self.live.note(format!("Queda poco espacio donde se preparan las versiones: {} GB.", n >> 30));
                }
                _ => {}
            }
        } else if let Some(folder) = self.routine.folder.as_ref().filter(|f| !f.is_dir()) {
            return Err(format!("No encuentro la carpeta {}. Cámbiala al editar la rutina.", folder.display()));
        }
        Ok((Mark::Done, "Todo está en su sitio".into()))
    }

    fn version(&mut self, path: &Path, stop: Stop) -> Result<(Mark, String), String> {
        super::git::whole(path)?;
        let repo = Repo::open(path)?;
        let source = self.source.clone().map_or_else(|| repo.usual(), Ok)?;
        let (version, notes) = repo.resolve(&source, stop)?;
        self.live.edit(|v| {
            v.version = Some(version.clone());
            v.notes.extend(notes);
        });
        self.live.save();
        if !repo.blob(&version.sha, ".gitmodules").is_empty() {
            self.live
                .note("Este proyecto usa submódulos de Git, y esos no se preparan: sus carpetas están vacías.".into());
        }
        if version.external {
            self.outside(&version, stop)?;
        }
        let mut set = |k: &str, v: &str| self.vars.map.insert(k.into(), v.into());
        set("rama", &version.label);
        set("commit", &version.sha);
        (self.wanted, self.absent) = self.layers(&repo, &version.sha);
        let skips = |n: &usize, v: &str| !v.starts_with(AGAIN) && !self.routine.steps[*n].inputs.is_empty();
        let ready: Vec<&String> = self.wanted.iter().filter(|(n, v)| skips(n, v)).map(|(_, v)| v).collect();
        let mut env = envs::take(&self.routine.id, &repo.mirror, &version.sha, version.external, &ready)?;
        self.dir = envs::dir(&env.name);
        let [good, left, extra] = self.settled(&env.stamps, &env.own);
        (env.sha, env.label) = (version.sha.clone(), version.label.clone());
        // Antes de tocar nada: si lo anotado siguiera hablando de la versión anterior, se daría por hecho lo que no está.
        // Lo que sobra sigue anotado hasta que se quite: si algo lo impide, la próxima vez se vuelve a intentar.
        env.stamps = good.iter().cloned().chain(left.iter().map(|g| format!("{AGAIN}{}", plain(g)))).collect();
        let noted = envs::save(&env);
        // Ya está apartada: aunque eso falle, al terminar hay que devolverla.
        self.env = Some(env);
        noted?;
        for p in &extra {
            wipe(&self.dir.join(p))?;
        }
        let keep: Vec<String> = good.iter().flat_map(|v| made(v)).map(String::from).collect();
        let (new, said) = repo.place(&self.dir, &version, &keep, stop)?;
        self.live.edit(|v| v.notes.extend(said));
        self.git = repo.given(version.external);
        if let Some(e) = &mut self.env {
            // Si hubo que crearla, no queda nada de lo anotado. Fuera de lo que se conserva, lo que haya es de la versión.
            e.stamps = if new { BTreeSet::new() } else { good };
            let kept = |q: &String| !new && keep.iter().any(|o| within(q, o)) && there(&self.dir.join(q));
            e.own.retain(kept);
            envs::save(e)?;
        }
        self.vars.map.insert("carpeta".into(), self.dir.to_string_lossy().into_owned());
        Ok((Mark::Done, format!("{} · {}", version.label, &version.sha[..7.min(version.sha.len())])))
    }

    /// El código de fuera no recibe nada tuyo, y solo se ejecuta si lo autorizas para ese commit exacto.
    fn outside(&mut self, version: &Version, stop: Stop) -> Result<(), String> {
        self.external = true;
        self.fed = share::secretive(&self.routine);
        let mut off = Vec::new();
        let private: Vec<Control> = self.routine.controls.iter().filter(|c| self.private(c)).cloned().collect();
        for c in private {
            let none = if c.kind == ControlKind::Switch { "false" } else { "" };
            let was = self.vars.map.insert(c.id.clone(), none.into());
            if was.is_some_and(|w| w != none) {
                off.push(format!("«{}»", c.label));
            }
        }
        if !off.is_empty() {
            self.live.note(format!("Es código de fuera, así que no recibe tus datos: desactivé {}.", off.join(", ")));
            let words = chosen(&self.routine, &self.vars.map);
            self.live.edit(|v| v.chosen = words);
        }
        if memory(&self.routine.id).trusted.contains(&version.sha) {
            return Ok(());
        }
        let from = if version.kind == "Commit" {
            "Este commit no está en ninguna rama del proyecto.".to_string()
        } else {
            format!("{} lo publicó desde una copia del proyecto que no controla tu equipo.", version.author)
        };
        let text = format!(
            "{from} Si sigues, su código y lo que instale podrán leer y cambiar lo mismo que tú en este equipo. Revisa los cambios antes de ejecutarlo."
        );
        self.live.edit(|v| v.question = Some(text));
        self.live.state(State::Asking);
        let yes = loop {
            if stopped(stop) {
                return Err(STOPPED.into());
            }
            if let Some(a) = hold(&self.live.answer).take() {
                break a;
            }
            thread::sleep(Duration::from_millis(80));
        };
        self.live.edit(|v| v.question = None);
        if !yes {
            return Err(STOPPED.into());
        }
        let trust = |m: &mut Memory| {
            m.trusted.push(version.sha.clone());
            let extra = m.trusted.len().saturating_sub(50);
            m.trusted.drain(..extra);
        };
        remember(&self.routine.id, trust)?;
        self.live.state(State::Preparing);
        Ok(())
    }

    /// Los pasos de esta ejecución que dejan algo en la copia de trabajo, en orden, y lo que no se encontró de `inputs`.
    /// Van como capas: de cada uno, un resumen de todo lo que lo haría salir distinto, incluidos los de debajo, y dónde
    /// deja lo suyo. Los que se repiten siempre también cuentan: así se sabe quién escribió encima de quién.
    fn layers(&self, repo: &Repo, sha: &str) -> (BTreeMap<usize, String>, BTreeMap<usize, Vec<String>>) {
        let mut all: BTreeMap<usize, String> = BTreeMap::new();
        let mut absent: BTreeMap<usize, Vec<String>> = BTreeMap::new();
        for (n, s) in self.routine.steps.iter().enumerate().filter(|(_, s)| self.applies(s) && !self.withheld(s)) {
            let outs = match s.kind {
                Kind::Run => s.outputs.clone(),
                Kind::Copy => self.inner(&s.to).into_iter().collect(),
                _ => Vec::new(),
            };
            if outs.is_empty() {
                continue;
            }
            let mut h = Sha256::new();
            let mut add = |t: &str| {
                h.update((t.len() as u64).to_le_bytes());
                h.update(t);
            };
            // Lo que se copia puede ser distinto cada vez, así que ni eso ni lo que se haga con ello se da por hecho.
            let mut again = false;
            for m in self.under(&all, n, &outs) {
                add(&all[&m]);
                let under = &self.routine.steps[m];
                // Uno que se hace siempre también puede dejar cada vez otra cosa en lo que este mira.
                let feeds = under.inputs.is_empty() && shared(&s.inputs, made(&all[&m]));
                again |= s.kind == Kind::Run && (under.kind == Kind::Copy || all[&m].starts_with(AGAIN) || feeds);
            }
            if s.kind == Kind::Run {
                add(&s.script);
                s.env.keys().for_each(|k| add(k));
                let texts = s.texts();
                texts.iter().for_each(|t| add(t));
                // Cuenta cuánto vale cada dato que usa, sea como marcador o como variable. La carpeta no: el resumen es
                // de una copia, y siempre está en el mismo sitio.
                for (k, v) in self.vars.map.iter().filter(|(k, _)| *k != "carpeta" && !s.inputs.is_empty()) {
                    if s.marks(k) || s.reads(k) {
                        add(k);
                        add(v);
                    }
                }
                for p in &s.inputs {
                    add(p);
                    let there = repo.blob(sha, p);
                    if there.is_empty() {
                        absent.entry(n).or_default().push(p.clone());
                    }
                    add(&there);
                }
                // Lo que la versión ya trae en ese sitio.
                outs.iter().for_each(|o| add(&repo.blob(sha, o)));
            }
            let sum: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
            let mark = if again { AGAIN.to_string() } else { String::new() };
            all.insert(n, format!("{mark}{sum}\t{}", outs.join("\t")));
        }
        (all, absent)
    }

    /// Las capas sobre las que se hace un paso: las anteriores que escriben donde él, o en algo que mira.
    fn under(&self, all: &BTreeMap<usize, String>, n: usize, outs: &[String]) -> Vec<usize> {
        let inputs = &self.routine.steps[n].inputs;
        let rests = |v: &str| shared(outs, made(v)) || shared(inputs, made(v));
        all.range(..n).filter(|(_, v)| rests(v)).map(|(m, _)| *m).collect()
    }

    /// Adónde copia, si es dentro de la copia de trabajo.
    fn inner(&self, to: &str) -> Option<String> {
        let to = self.vars.fill(&to.replace("{carpeta}", ".")).ok()?;
        let mut at: Vec<String> = Vec::new();
        for c in Path::new(to.trim()).components() {
            match c {
                Component::Normal(p) => at.push(p.to_string_lossy().into()),
                Component::CurDir => {}
                Component::ParentDir => drop(at.pop()?),
                _ => return None,
            }
        }
        (!at.is_empty()).then(|| at.join("/"))
    }

    /// De lo anotado en una copia de trabajo: lo que vale tal como está, lo que sobra y las carpetas que hay que quitar a
    /// mano: Git no entra en las que se conservan ni en un submódulo. Lo demás lo limpia él. Tiene que quedar lo mismo que
    /// saldría empezando de cero.
    fn settled(&self, noted: &BTreeSet<String>, own: &BTreeSet<String>) -> [BTreeSet<String>; 3] {
        let mut good: Vec<(usize, &String)> = Vec::new();
        for (n, v) in &self.wanted {
            let outs: Vec<String> = made(v).map(String::from).collect();
            let steps = &self.routine.steps;
            let under = self.under(&self.wanted, *n, &outs);
            let firm = under.iter().all(|m| good.iter().any(|(g, _)| g == m));
            // Quien mira esa carpeta antes de este paso no puede encontrarse ya lo que este pondrá después.
            let seen = steps[..*n].iter().any(|s| self.applies(s) && shared(&s.inputs, &outs));
            // Encima de uno que se hace siempre, se repite también: sobre lo suyo de la otra vez saldría distinto.
            let over = |m: &usize| steps[*m].inputs.is_empty() && shared(&outs, made(&self.wanted[m]));
            let firm = firm && !seen && (steps[*n].inputs.is_empty() || !under.iter().any(over));
            if firm && !v.starts_with(AGAIN) && noted.contains(v) && outs.iter().all(|o| self.dir.join(o).exists()) {
                good.push((*n, v));
            }
        }
        let mut good: Vec<&String> = good.into_iter().map(|(_, v)| v).collect();
        let mut left: Vec<&String> = noted.iter().filter(|g| !good.contains(g)).collect();
        // Una carpeta que no existía antes de su paso se puede quitar sin tocar lo de debajo, si no lleva a otro sitio.
        let removable = |q: &str, good: &[&String]| {
            !good.iter().flat_map(|v| made(v)).any(|o| within(o, q)) && real(&self.dir, Path::new(q))
        };
        loop {
            let fits = |p: &str, o: &str| own.iter().any(|q| within(p, q) && within(q, o) && removable(q, &good));
            let spoilt = |v: &&String| {
                let mut gone = left.iter().flat_map(|g| made(g));
                gone.any(|p| made(v).any(|o| shared([p], [o]) && !fits(p, o)))
            };
            // Si no, lo de debajo se rehace. Se empieza por arriba, para no quitar más de lo necesario.
            let Some(i) = good.iter().rposition(spoilt) else { break };
            left.push(good.remove(i));
        }
        let loose = |q: &&String| left.iter().flat_map(|g| made(g)).any(|p| within(p, q)) && removable(q, &good);
        let extra = own.iter().filter(loose).cloned().collect();
        [good.into_iter().cloned().collect(), left.into_iter().cloned().collect(), extra]
    }

    fn unchanged(&self, n: usize, s: &Step) -> bool {
        let (Some(e), Some(v)) = (&self.env, self.wanted.get(&n)) else { return false };
        let made = || s.outputs.iter().all(|o| self.dir.join(o).exists());
        !s.inputs.is_empty() && !v.starts_with(AGAIN) && e.stamps.contains(v) && made()
    }

    /// La próxima vez habrá que rehacer este paso, y con él lo que se haga encima.
    fn again(&mut self, n: usize) {
        let mut outs: Vec<String> = Vec::new();
        for (m, v) in self.wanted.range_mut(n..) {
            if *m == n || shared(&outs, made(v)) || shared(&outs, &self.routine.steps[*m].inputs) {
                outs.extend(made(v).map(String::from));
                if !v.starts_with(AGAIN) {
                    v.insert(0, AGAIN);
                }
            }
        }
    }

    /// Antes de hacer un paso, anota que está a medias: si falla o se corta, no se da por bueno. Lo que se hizo encima de
    /// él deja de valer.
    fn begin(&mut self, n: usize) -> Result<(), String> {
        let (Some(e), Some(v)) = (&mut self.env, self.wanted.get(&n)) else { return Ok(()) };
        let below = |g: &String| self.wanted.range(..n).any(|(_, w)| plain(w) == plain(g));
        e.stamps.retain(|g| !shared(made(g), made(v)) || below(g));
        e.stamps.insert(format!("{AGAIN}{}", plain(v)));
        // Antes de borrar nada: si se corta a mitad, lo que quede no puede darse por bueno.
        envs::save(e)?;
        // Uno que dice de qué depende empieza de cero, si lo que hay es solo suyo. Los demás aprovechan lo que ya hicieron.
        if !self.routine.steps[n].inputs.is_empty() {
            let others = |o: &str| self.wanted.range(..n).any(|(_, w)| made(w).any(|p| within(p, o)));
            for o in made(v).filter(|o| e.own.contains(*o) && !others(o) && real(&self.dir, Path::new(o))) {
                wipe(&self.dir.join(o))?;
            }
        }
        // Lo que se hizo encima en una carpeta propia se va a repetir: también empieza de cero.
        let inside = |q: &&String| made(v).any(|o| within(q, o) && !within(o, q));
        let earlier = |q: &str| self.wanted.range(..n).any(|(_, w)| made(w).any(|p| within(p, q)));
        for q in e.own.iter().filter(inside).filter(|q| !earlier(q) && real(&self.dir, Path::new(q))) {
            wipe(&self.dir.join(q))?;
        }
        for o in made(v) {
            e.own.retain(|q| within(o, q) || !within(q, o));
            if !there(&self.dir.join(o)) {
                e.own.insert(o.into());
            }
        }
        envs::save(e)
    }

    /// Salió bien. Vale para la próxima vez si dejó todo lo que dice y Git no se lo va a deshacer al preparar la versión.
    fn done(&mut self, n: usize, s: &Step) {
        let (Some(e), Some(v)) = (&mut self.env, self.wanted.get(&n)) else { return };
        let missing = made(v).find(|o| !self.dir.join(o).exists());
        if let Some(o) = missing.filter(|_| !s.inputs.is_empty()) {
            self.live.note(format!(
                "«{}» terminó bien, pero no dejó «{o}». Mientras falte, se repetirá siempre, junto a lo que comparta su carpeta. Mira que esté bien escrito.",
                s.label
            ));
        }
        // Una copia se hace siempre: si es algo nuevo se quita antes, y si reemplazó a otro, basta con volver a hacerlo.
        let sound = match s.kind {
            Kind::Copy => !made(v).any(|o| e.own.contains(o)),
            // Uno que se repite siempre volverá a dejarlo como toca.
            _ => missing.is_none() && (s.inputs.is_empty() || git::intact(&self.dir, &self.git, &s.outputs)),
        };
        if !sound {
            return self.again(n);
        }
        if !v.starts_with(AGAIN) {
            e.stamps.remove(&format!("{AGAIN}{v}"));
            e.stamps.insert(v.clone());
            // Si no se puede anotar, la próxima vez se prepara de nuevo.
            let _ = envs::save(e);
        }
    }

    fn folder(&self, s: &Step) -> Result<PathBuf, String> {
        let dir = self.dir.join(self.vars.fill(&s.dir)?);
        if dir.is_dir() { Ok(dir) } else { Err(format!("no encuentro la carpeta {}.", dir.display())) }
    }

    fn launch(&self, at: usize, s: &Step) -> Result<Process, String> {
        let cmd = s.cmd.iter().map(|c| self.vars.fill(c)).collect::<Result<Vec<_>, _>>()?;
        let dir = self.folder(s)?;
        let fail = |e: io::Error| format!("no pude iniciar {}: {e}", cmd[0]);
        let script = match steps::interpreter(&cmd[0]).filter(|_| !s.script.is_empty()) {
            Some((ext, _)) => {
                let file = self.data.join(format!(".paso-{at}.{ext}"));
                // PowerShell 5 lee como ANSI los archivos sin esta marca.
                let bom = if ext == "ps1" { "\u{feff}" } else { "" };
                fs::write(&file, format!("{bom}{}", s.script)).map_err(fail)?;
                Some(file)
            }
            None => None,
        };
        let mut c = steps::command(&cmd, script.as_deref(), &dir, self.external)?;
        // Los puertos, al final: en una rutina de antes, una opción puede llegar con el nombre de uno.
        let (ports, rest): (Vec<_>, Vec<_>) = self.known().into_iter().partition(|(k, _)| k.starts_with("puerto."));
        for (k, v) in rest.into_iter().chain(ports).map(|(k, v)| (variable(&k), v)) {
            if !MINE.contains(&k.as_str()) {
                c.env(k, v);
            }
        }
        for (k, v) in &s.env {
            c.env(k, self.vars.fill(v)?);
        }
        if self.env.is_some() {
            // En un disco externo Git no sabe de quién es la carpeta y no deja usarla. La copia es de Maestro.
            let own = ("safe.directory".to_string(), self.dir.to_string_lossy().replace('\\', "/"));
            git::give(&mut c, &[&self.git[..], &[own]].concat(), !self.external);
        }
        let ready = self.vars.fill(&s.ready)?;
        let mut log = Log::new(past(&self.live.id).join(format!("{at}.txt")));
        // En una línea, aunque un argumento tenga varias: así se reconoce dónde empieza cada intento.
        log.line(&self.vars.hide(&format!("> {}", cmd.join(" "))).replace(['\r', '\n'], " "));
        log.line(&self.vars.hide(&format!("  en {}\n", dir.display())));
        let (from, to) = io::pipe().map_err(fail)?;
        c.stdout(to.try_clone().map_err(fail)?).stderr(to);
        let tree = Tree::spawn(&mut c).map_err(fail)?;
        // `c` guarda el otro extremo: mientras exista, la lectura no terminaría nunca.
        drop(c);
        let (live, vars) = (self.live.clone(), self.vars.clone());
        let said = Arc::new(AtomicBool::new(false));
        let sign = steps::says(&ready).map(|t| (t.to_string(), said.clone()));
        let quiet = Arc::new(OnceLock::new());
        let ends = quiet.clone();
        let log = thread::spawn(move || {
            listen(from, log, &live, at, &vars, sign);
            let _ = ends.set(Instant::now());
        });
        let since = Instant::now();
        Ok(Process { at, label: s.label.clone(), tree, log, since, quiet, seen: since, said })
    }

    /// Da el paso, y lo repite las veces que diga si falla.
    fn step(&mut self, at: usize, s: &Step, stop: Stop, usual: u64) -> Result<(Mark, String), String> {
        let tries = if matches!(s.kind, Kind::Run | Kind::Serve) { s.retries } else { 0 };
        loop {
            match self.attempt(at, s, stop, usual) {
                Err(e) if e != STOPPED && self.retried.get(&at).copied().unwrap_or(0) < tries => {
                    let n = self.retry(at);
                    self.live.note(self.vars.hide(&format!("«{}» falló y lo repito ({n} de {tries}): {e}", s.label)));
                    breathe(stop);
                }
                done => return done,
            }
            if stopped(stop) {
                return Err(STOPPED.into());
            }
        }
    }

    /// Gasta un reintento de ese paso y dice cuál es.
    fn retry(&mut self, at: usize) -> u32 {
        let n = self.retried.entry(at).or_default();
        *n += 1;
        *n
    }

    fn attempt(&mut self, at: usize, s: &Step, stop: Stop, usual: u64) -> Result<(Mark, String), String> {
        let limit = Duration::from_secs(if s.limit > 0 { s.limit } else { usual });
        // Lo que se tarde en volver a abrir otro servicio no es de este paso: se le devuelve.
        let mut start = Instant::now();
        let mut last = start;
        match s.kind {
            Kind::Copy => {
                // Una ruta vacía sería la carpeta de trabajo entera.
                let place = |t: &str| match self.vars.fill(t)?.trim() {
                    "" => Err("falta el original o el destino de la copia.".to_string()),
                    t => Ok(self.dir.join(t)),
                };
                let own = [Some(self.data.as_path()), self.env.as_ref().map(|_| self.dir.as_path())];
                let own: Vec<&Path> = own.into_iter().flatten().collect();
                let done = steps::copy(&place(&s.from)?, &place(&s.to)?, &own, stop)?;
                // Lo que no se copió importa después, cuando ya nadie mira el detalle del paso.
                if let Some((_, but)) = done.split_once(". ") {
                    self.live.note(self.vars.hide(&format!("«{}»: {but}", s.label)));
                }
                Ok((Mark::Done, done))
            }
            Kind::Open => {
                let target = open(&self.vars.fill(&s.target)?, &self.dir)?;
                self.link(&s.label, target.clone());
                Ok((Mark::Done, target))
            }
            Kind::Run => {
                let mut p = self.launch(at, s)?;
                let end = loop {
                    steps::awake(&mut start, &mut last);
                    match p.tree.try_wait() {
                        Ok(Some(status)) if status.success() => break Ok((Mark::Done, String::new())),
                        Ok(Some(status)) => break Err(format!("terminó con {}.", code(status))),
                        Err(e) => break Err(format!("lo perdí de vista: {e}")),
                        Ok(None) if stopped(stop) => break Err(STOPPED.into()),
                        Ok(None) if start.elapsed() > limit => {
                            break Err(format!("no terminó en {}. {MORE}", crate::when::span(limit.as_secs() as i64)));
                        }
                        Ok(None) => {}
                    }
                    let paused = Instant::now();
                    if let Err(e) = self.watch(stop) {
                        self.fallen = Some(e);
                        break Err(STOPPED.into());
                    }
                    start += paused.elapsed();
                    last = Instant::now();
                    thread::sleep(Duration::from_millis(25));
                };
                p.end();
                end.map_err(|e: String| self.explain(at, e))
            }
            Kind::Serve => {
                let ready = self.vars.fill(&s.ready)?;
                // Si algo ya contesta ahí, no es nuestro y no habría forma de distinguirlo.
                let sign = steps::says(&ready).is_some();
                if !ready.is_empty() && !sign && steps::responds(&ready, Duration::from_secs(3)) {
                    return Err(format!("ya hay otro programa respondiendo en {ready}. No lo toco."));
                }
                let wait = match ready.as_str() {
                    "" => "Abriendo".into(),
                    _ => format!("Esperando a que esté listo, hasta {}", crate::when::span(limit.as_secs() as i64)),
                };
                self.live.edit(|v| v.steps[at].detail = wait);
                let mut p = self.launch(at, s)?;
                // Se pregunta aparte: la primera respuesta puede tardar, y mientras tanto hay que poder detenerlo.
                let mut asked: Option<thread::JoinHandle<bool>> = None;
                let end = loop {
                    steps::awake(&mut start, &mut last);
                    match p.tree.try_wait() {
                        Ok(Some(status)) => {
                            // Lo último que escribió puede ser que ya estaba listo: entonces no es que no arrancara.
                            let said = p.said.clone();
                            p.end();
                            if said.load(Relaxed) {
                                self.retried.insert(at, u32::MAX);
                                let e = format!("se cerró nada más estar listo, con {}.", code(status));
                                return Err(self.explain(at, e));
                            }
                            let e = format!("se cerró antes de estar listo, con {}.", code(status));
                            return Err(self.explain(at, e));
                        }
                        Err(e) => break Err(format!("lo perdí de vista: {e}")),
                        Ok(None) if stopped(stop) => break Err(STOPPED.into()),
                        Ok(None) => {}
                    }
                    // Sin una dirección donde preguntar, basta con que no se cierre enseguida.
                    let up = if ready.is_empty() {
                        start.elapsed().as_secs() >= 1
                    } else if sign {
                        p.said.load(Relaxed)
                    } else if let Some(a) = asked.take_if(|a| a.is_finished()) {
                        a.join().unwrap_or(false)
                    } else {
                        let to = ready.clone();
                        asked.get_or_insert_with(|| {
                            thread::spawn(move || steps::responds(&to, Duration::from_secs(30)))
                        });
                        false
                    };
                    if up {
                        break Ok((Mark::Ready, if ready.is_empty() || sign { "Abierto".into() } else { ready }));
                    }
                    // Si se cayó aquello de lo que depende, esperar más no sirve.
                    let paused = Instant::now();
                    if let Err(e) = self.watch(stop) {
                        self.fallen = Some(e);
                        break Err(STOPPED.into());
                    }
                    start += paused.elapsed();
                    last = Instant::now();
                    if start.elapsed() > limit {
                        let time = crate::when::span(limit.as_secs() as i64);
                        break Err(match steps::says(&ready) {
                            Some(t) => format!("no dijo «{t}» después de {time}. {MORE}"),
                            None => format!("no respondió en {ready} después de {time}. {MORE}"),
                        });
                    }
                    thread::sleep(Duration::from_millis(200));
                };
                if end.is_ok() {
                    self.services.push(p)
                } else {
                    p.end()
                }
                end.map_err(|e| self.explain(at, e))
            }
        }
    }

    /// Lo último que escribió un programa suele decir más que su código de salida.
    fn explain(&self, at: usize, e: String) -> String {
        let all = log(&self.live.id, at);
        let all: Vec<&str> = all.lines().collect();
        // Cada intento empieza por la orden y dónde se ejecutó. Lo de antes lo dijo el anterior.
        let begins = |w: &[&str]| w[0].starts_with("> ") && w[1].starts_with("  en ");
        let from = all.windows(2).rposition(begins).map_or(0, |i| i + 2);
        let last = all[from..].iter().rfind(|l| !l.trim().is_empty());
        let Some(last) = last.filter(|_| e != STOPPED) else { return e };
        format!("{e} Lo último que dijo: {}", brief(last, 240))
    }

    /// Mira qué servicios se cerraron, todos: con dos a la vez, que el primero sea prescindible no disculpa al otro. Con
    /// todo listo, uno que se despide sin errores es alguien cerrando su ventana, y los demás siguen abiertos. Antes, a
    /// los pasos que quedan les falta algo con lo que contaban.
    fn watch(&mut self, stop: Stop) -> Result<(), String> {
        let closed = |s: &mut Process| {
            let open = matches!(s.tree.try_wait(), Ok(None));
            if open {
                s.seen = Instant::now();
            }
            !open
        };
        while let Some(i) = self.services.iter_mut().position(closed) {
            let mut s = self.services.remove(i);
            let status = s.tree.try_wait().ok().flatten();
            let clean = status.is_some_and(|s| s.success());
            let fine = clean && self.live.edit(|v| matches!(v.state, State::Ready | State::Stopping));
            let closed = s.quiet.get().map_or_else(Instant::now, |q| s.seen.max(*q));
            let (at, label, lasted) = (s.at, s.label.clone(), closed.duration_since(s.since));
            s.end();
            let why = match status {
                Some(_) if clean => "sin errores, pero antes de que todo estuviera listo".into(),
                s => format!("con {}", s.map_or("un error".into(), code)),
            };
            let step = self.routine.steps[at - self.first()].clone();
            self.live.edit(|v| {
                let s = &mut v.steps[at];
                (s.state, s.ended) = (if fine { Mark::Done } else { Mark::Failed }, Some(now()));
                s.detail = if fine { "Se cerró".into() } else { format!("Se cerró {why}") };
            });
            // Sin nada que diga que está listo, se dio por abierto antes de saber si arrancaba. Hasta que se agota su
            // paciencia, caerse cuenta como no haber arrancado. Uno que avisó no se repite: se cayó mientras se usaba.
            let patience = Duration::from_secs(if step.limit > 0 { step.limit } else { READY });
            let again = lasted <= patience
                && step.ready.is_empty()
                && self.retried.get(&at).copied().unwrap_or(0) < step.retries;
            if fine {
                continue;
            }
            let e = if again {
                let n = self.retry(at);
                let e = self.explain(at, format!("se cerró {why}."));
                self.live
                    .note(format!("«{label}» no llegó a arrancar y lo abro otra vez ({n} de {}): {e}", step.retries));
                breathe(stop);
                // Como la primera vez: se espera a que arranque y, si no, gasta otro de los intentos que le queden.
                let open =
                    |j: &mut Self| if stopped(stop) { Err(STOPPED.into()) } else { j.step(at, &step, stop, READY) };
                match self.doing(at, open) {
                    Ok(()) => continue,
                    // Lo detuviste tú, o se cayó otro servicio mientras se esperaba a este.
                    Err(e) if e == STOPPED => return Err(self.fallen.take().unwrap_or(e)),
                    Err(e) => format!("«{label}»: {e}"),
                }
            } else {
                self.explain(at, format!("«{label}» se cerró {why}."))
            };
            if !step.optional {
                return Err(e);
            }
            self.live.note(format!("Sigo sin un servicio prescindible: {e}"));
        }
        Ok(())
    }

    // --- Recoger ---

    fn close(&mut self, result: Result<(), String>) {
        if self.began {
            self.live.edit(|v| v.state = State::Stopping);
        }
        while let Some(s) = self.services.pop() {
            let at = s.at;
            s.end();
            self.live.edit(|v| (v.steps[at].state, v.steps[at].ended) = (Mark::Stopped, Some(now())));
        }
        let tidy = self.tidy(None);
        let state = match (&result, &tidy) {
            (Ok(()), Ok(())) => State::Done,
            (Ok(()), Err(_)) => State::Unfinished,
            (Err(e), _) if e == STOPPED => State::Stopped,
            (Err(_), _) => State::Failed,
        };
        if let Err(e) = tidy {
            self.live.note(e);
        }
        // Después de recoger: si algo quedó pendiente ya está anotado, y la copia sigue apartada.
        if let Some(e) = self.env.take() {
            envs::release(&e);
        }
        self.live.edit(|v| {
            v.ended = Some(now());
            v.question = None;
            v.problem = result.err().filter(|e| e != STOPPED);
        });
        self.live.state(state);
    }

    /// Anota qué habría que recoger si esto se cortara ahora.
    fn jot(&self) {
        self.jot_as(false);
    }

    fn jot_as(&self, tried: bool) {
        let left = Leftover {
            routine: self.routine.clone(),
            vars: self.known(),
            dir: self.dir.clone(),
            data: self.data.clone(),
            external: self.external,
            began: self.began,
            tried,
        };
        let text = serde_json::to_string(&left).unwrap_or_default();
        let _ = store::write(&format!("{}/historial/{}/pendiente.json", super::DIR, self.live.id), &text);
    }

    /// Los pasos finales y la carpeta desechable. Si algo falla, queda anotado para volver a intentarlo.
    fn tidy(&mut self, stop: Stop) -> Result<(), String> {
        let first = self.first() + self.routine.steps.len();
        let mut failed = Vec::new();
        let last = if self.began { self.routine.finally.clone() } else { Vec::new() };
        for (n, s) in last.iter().enumerate() {
            let at = first + n;
            if self.live.edit(|v| v.steps[at].state == Mark::Done) {
                continue; // salió bien en un intento anterior
            }
            if !self.applies(s) {
                self.skip(at, "No hace falta con estas opciones");
            } else if self.withheld(s) {
                self.skip(at, "El código de fuera no recibe tus datos");
            } else if let Err(e) = self.doing(at, |j| j.step(at, s, stop, LAST)) {
                if e == STOPPED {
                    return Err(e);
                }
                if !s.optional {
                    failed.push(format!("«{}»: {e}", s.label));
                }
            }
        }
        // Volver a intentarlo necesita esos datos, así que se quedan hasta que salga bien o lo descartes.
        if !failed.is_empty() {
            self.jot_as(true);
        } else if disposable(&self.data, &self.live.id)
            && let Err(e) = envs::remove(&self.data)
        {
            failed.push(format!("no pude borrar {}: {e}", self.data.display()));
        }
        if failed.is_empty() {
            let _ = fs::remove_file(past(&self.live.id).join("pendiente.json"));
            return Ok(());
        }
        Err(format!("{LEFT} {}", failed.join(" ")))
    }
}

/// ¿Es ese sitio, o está dentro? Con mayúsculas o sin ellas: en Windows y macOS es lo mismo.
pub(super) fn within(p: &str, at: &str) -> bool {
    Path::new(&p.to_lowercase()).starts_with(at.to_lowercase())
}

/// ¿Escriben en el mismo sitio, o uno dentro del otro?
fn shared<A: AsRef<str>, B: AsRef<str>>(
    a: impl IntoIterator<Item = A>,
    b: impl IntoIterator<Item = B> + Clone,
) -> bool {
    let over = |a: &str, b: &str| within(a, b) || within(b, a);
    a.into_iter().any(|a| b.clone().into_iter().any(|b| over(a.as_ref(), b.as_ref())))
}

/// Delante del resumen de un paso que la próxima vez hay que rehacer: quedó a medias, o usó algo que no está en la versión.
const AGAIN: char = '-';

fn plain(stamp: &str) -> &str {
    stamp.trim_start_matches(AGAIN)
}

/// Lo que dejó el paso de un resumen anotado.
fn made(stamp: &str) -> impl Iterator<Item = &str> + Clone {
    stamp.split('\t').skip(1)
}

/// ¿Hay algo ahí, aunque sea un enlace roto?
fn there(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok()
}

/// ¿Se llega a `path` sin pasar por un enlace? A través de uno, lo que hay es de otro sitio.
fn real(dir: &Path, path: &Path) -> bool {
    let up = path.parent().unwrap_or(path);
    let same = || Some(fs::canonicalize(dir.join(up)).ok()? == fs::canonicalize(dir).ok()?.join(up));
    !dir.join(up).exists() || same() == Some(true)
}

/// Quita algo de una copia de trabajo. De un enlace, solo el enlace.
fn wipe(p: &Path) -> Result<(), String> {
    let gone = match fs::symlink_metadata(p) {
        Err(_) => return Ok(()),
        Ok(m) if m.is_symlink() => fs::remove_dir(p).or_else(|_| fs::remove_file(p)),
        Ok(m) if m.is_dir() => envs::remove(p),
        Ok(_) => fs::remove_file(p),
    };
    gone.map_err(|e| format!("No pude limpiar {}: {e}", p.display()))
}

/// El registro de un paso. No crece sin fin: al pasarse, se queda con la mitad más reciente.
struct Log {
    path: PathBuf,
    file: Option<File>,
    size: u64,
}

impl Log {
    fn new(path: PathBuf) -> Self {
        // Se añade al final: recoger más tarde no debe borrar lo que se dijo antes.
        let file = File::options().create(true).append(true).open(&path).ok();
        Self { size: fs::metadata(&path).map_or(0, |m| m.len()), path, file }
    }
    fn line(&mut self, text: &str) {
        let Some(f) = &mut self.file else { return };
        self.size += text.len() as u64 + 1;
        let _ = f.write_all(format!("{text}\n").as_bytes());
        if self.size > LOG_LIMIT {
            self.file = None;
            let bytes = fs::read(&self.path).unwrap_or_default();
            let half = &bytes[bytes.len() / 2..];
            let from = half.iter().position(|b| *b == b'\n').map_or(0, |i| i + 1);
            let _ = fs::write(&self.path, [b"(el principio se recort\xc3\xb3)\n", &half[from..]].concat());
            *self = Self::new(self.path.clone());
        }
    }
}

/// Con lo que acaba un texto recortado.
const CUT: char = '…';

fn brief(text: &str, most: usize) -> String {
    match text.trim().char_indices().nth(most) {
        Some((end, _)) => format!("{}{CUT}", &text.trim()[..end]),
        None => text.trim().into(),
    }
}

/// Guarda lo que dice un programa, línea a línea, y muestra la última.
/// `sign` es el texto con el que un servicio dice que está listo, y dónde se apunta que lo dijo.
fn listen(
    mut from: impl Read,
    mut log: Log,
    live: &Live,
    at: usize,
    vars: &Vars,
    sign: Option<(String, Arc<AtomicBool>)>,
) {
    /// Lo que se guarda de una línea. Una sola puede ser un archivo entero.
    const LINE: usize = 8000;
    let mut buf = [0u8; 16 << 10];
    let mut line: Vec<u8> = Vec::new();
    let mut returned = false;
    let mut emit = |line: &mut Vec<u8>, keep: bool| {
        let cut = line.len() >= LINE;
        // Si se cortó en mitad de una letra, sobra: con ella la línea entera parecería de otra codificación.
        if cut
            && let Err(e) = std::str::from_utf8(line)
            && e.error_len().is_none()
        {
            line.truncate(e.valid_up_to());
        }
        let text = steps::clean_line(&steps::decode(line));
        line.clear();
        if let Some((_, said)) = sign.as_ref().filter(|(t, _)| text.contains(t)) {
            said.store(true, Relaxed);
        }
        let text = if cut { vars.trimmed(&format!("{text}{CUT}")) } else { vars.hide(&text) };
        if keep {
            log.line(&text);
        }
        if !text.trim().is_empty() {
            let short = brief(&text, 180);
            // De un servicio importa si ya responde; lo que va diciendo está en el registro.
            live.edit(|v| {
                if v.steps[at].kind != "serve" {
                    v.steps[at].detail = short;
                }
            });
        }
    };
    while let Ok(n @ 1..) = from.read(&mut buf) {
        for &b in &buf[..n] {
            // Una barra de progreso reescribe su línea: se muestra, pero no llena el registro.
            if returned && b != b'\n' && b != b'\r' {
                emit(&mut line, false);
            }
            returned = b == b'\r';
            match b {
                b'\n' => emit(&mut line, true),
                b'\r' => {}
                _ if line.len() < LINE => line.push(b),
                _ => {}
            }
        }
        // Quien se queda esperando puede no acabar la línea en la que dice que está listo.
        if let Some((_, said)) = sign.as_ref().filter(|(t, _)| steps::decode(&line).contains(t)) {
            said.store(true, Relaxed);
        }
    }
    if !line.is_empty() {
        emit(&mut line, true);
    }
}
