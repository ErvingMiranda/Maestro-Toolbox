//! Academia: tus tareas de Moodle, sin servidor intermedio.
//! El token vive en el almacén de credenciales del sistema; nunca en archivos ni en pantalla.

mod moodle;
mod tasks;
#[cfg(test)]
mod tests;

use moodle::{Moodle, Site};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

/// Lo único que se guarda en disco: a qué sitio y con qué usuario. No son secretos.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Session {
    pub site: String,
    pub account: String,
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Pending,
    Draft,
    Submitted,
    NotRequired,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Task {
    pub id: u64,
    pub course_id: u64,
    pub course: String,
    pub name: String,
    /// Segundos Unix.
    pub due: Option<i64>,
    pub state: State,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct Agenda {
    /// Ordenadas por vencimiento; sin fecha al final. Incluye todos los estados.
    pub tasks: Vec<Task>,
    /// Aviso si Moodle respondió a medias.
    pub warning: Option<String>,
    pub demo: bool,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct Attendance {
    pub course: String,
    pub name: String,
    /// (registradas, programadas)
    pub sessions: Option<(u32, u32)>,
    /// Asistencia sobre las sesiones registradas, de 0 a 100, si Moodle la publica.
    pub percent: Option<u8>,
    pub url: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct File {
    pub id: String,
    pub name: String,
    pub size: Option<u64>,
    /// Motivo por el que no se puede bajar.
    pub blocked: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct Detail {
    pub task: Task,
    pub description: String,
    pub attachments: Vec<File>,
    pub submitted: Vec<File>,
    /// Página de la tarea en Moodle.
    pub url: Option<String>,
    /// `Err` explica por qué no se puede subir un archivo aquí.
    pub upload: Result<Effect, String>,
    /// `Err` explica por qué no se puede enviar el borrador.
    pub submit: Result<(), String>,
    pub statement: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Effect {
    /// Guardar deja un borrador.
    Draft,
    /// Guardar ya cuenta como entrega.
    Final,
}

/// Lo que la interfaz debe mostrar y la persona aceptar antes de escribir en Moodle.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Plan {
    /// Identifica este plan; caduca si la tarea cambia.
    pub id: String,
    pub course: String,
    pub name: String,
    pub files: Vec<File>,
    pub effect: Effect,
    pub statement: Option<String>,
}

const NO_SESSION: &str = "No hay una sesión de Moodle en este equipo. Ejecuta `mst conectar` para iniciarla.";
const PLAN_LIFE: Duration = Duration::from_secs(10 * 60);

/// Sesión de este proceso. Sin `Debug` a propósito: lleva el token.
#[derive(Clone)]
struct Active {
    session: Session,
    token: String,
    /// No sirve para consultar; se guarda para taparlo si Moodle lo repite en un texto.
    private: Option<String>,
}
static ACTIVE: Mutex<Option<Active>> = Mutex::new(None);
static PENDING: Mutex<Option<tasks::Pending>> = Mutex::new(None);

fn hold<T>(m: &'static Mutex<T>) -> MutexGuard<'static, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// El almacén de credenciales del sistema.
#[cfg(not(test))]
mod vault {
    const SERVICE: &str = "ErvingMiranda.Maestro.Academia/MoodleToken/Mobile";

    fn entry(binding: &str) -> keyring::Result<keyring::Entry> {
        // En Windows este es el nombre que usaba Maestro 0.9, y así su sesión sigue sirviendo.
        // En los demás sistemas `target` elige un llavero, no una entrada.
        if cfg!(windows) {
            keyring::Entry::new_with_target(&format!("{SERVICE}/{binding}"), SERVICE, "Moodle")
        } else {
            keyring::Entry::new(SERVICE, binding)
        }
    }
    pub fn read(binding: &str) -> Result<Option<String>, String> {
        match entry(binding).and_then(|e| e.get_password()) {
            Ok(t) => Ok(Some(t)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err("No se pudo leer la sesión guardada en tu sistema.".into()),
        }
    }
    pub fn write(binding: &str, token: &str) -> Result<(), String> {
        entry(binding).and_then(|e| e.set_password(token)).map_err(|_| {
            "Moodle aceptó tus datos, pero tu sistema no pudo guardar la sesión. Inténtalo sin recordarla.".into()
        })
    }
    pub fn delete(binding: &str) -> Result<(), String> {
        match entry(binding).and_then(|e| e.delete_credential()) {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err("Tu sistema no pudo borrar la sesión guardada.".into()),
        }
    }
}
#[cfg(test)]
use tests::vault;

#[cfg(not(test))]
use crate::store::home;
#[cfg(test)]
use tests::home;

fn saved() -> Option<Session> {
    let s: Session = serde_json::from_str(&fs::read_to_string(home().join("academia.json")).ok()?).ok()?;
    let ok = Site::parse(&s.site).is_some() && moodle::account(&s.account).is_some();
    ok.then_some(s)
}

fn save(s: &Session) -> Result<(), String> {
    let dir = home();
    let fail = |e: std::io::Error| format!("No pude guardar en {}: {e}", dir.display());
    fs::create_dir_all(&dir).map_err(fail)?;
    let tmp = dir.join(format!("academia.json.{}.tmp", std::process::id()));
    fs::write(&tmp, serde_json::to_string(s).unwrap_or_default()).map_err(fail)?;
    fs::rename(&tmp, dir.join("academia.json")).map_err(fail)
}

fn connect() -> Result<Moodle, String> {
    if let Some(a) = hold(&ACTIVE).clone() {
        let site = Site::parse(&a.session.site).ok_or(NO_SESSION)?;
        return Ok(Moodle::new(site, &a.session.account, a.token, a.private)?);
    }
    let s = saved().ok_or(NO_SESSION)?;
    let site = Site::parse(&s.site).ok_or(NO_SESSION)?;
    let token = vault::read(&site.binding(&s.account))?.ok_or(NO_SESSION)?;
    Ok(Moodle::new(site, &s.account, token, None)?)
}

/// Tareas inventadas, con fechas relativas a hoy.
pub fn demo() -> Agenda {
    use State::*;
    let at = |days: u64, hour: u32| {
        (chrono::Local::now().date_naive() + chrono::Days::new(days))
            .and_hms_opt(hour, 0, 0)?
            .and_local_timezone(chrono::Local)
            .earliest()
            .map(|d| d.timestamp())
    };
    let tasks = [
        (1, "Redes de ejemplo", "Práctica de paquetes", at(0, 17), Pending),
        (2, "Cálculo de ejemplo", "Hoja de derivadas", at(0, 20), Draft),
        (3, "Diseño de ejemplo", "Boceto comentado", at(1, 16), Pending),
        (2, "Cálculo de ejemplo", "Ejercicios de límites", at(2, 10), Pending),
        (1, "Redes de ejemplo", "Informe de latencia", at(3, 18), Submitted),
        (3, "Diseño de ejemplo", "Exposición en clase", at(5, 9), NotRequired),
        (3, "Diseño de ejemplo", "Portafolio del curso", None, Pending),
    ];
    Agenda {
        tasks: (1..)
            .zip(tasks)
            .map(|(id, (course_id, course, name, due, state))| Task {
                id,
                course_id,
                course: course.into(),
                name: name.into(),
                due,
                state,
            })
            .collect(),
        warning: None,
        demo: true,
    }
}

pub fn session() -> Option<Session> {
    let active = hold(&ACTIVE).as_ref().map(|a| a.session.clone());
    active.or_else(saved)
}

/// Comprueba el sitio, inicia sesión y, si `remember`, guarda el token. Sin contraseña (`""`)
/// intenta recuperar la sesión que ya guardó una versión anterior de Maestro.
pub fn login(site: &str, account: &str, password: &str, remember: bool) -> Result<Session, String> {
    let site = Site::parse(site).ok_or(
        "Escribe la dirección HTTPS de tu Moodle, sin usuario, parámetros ni fragmento. Por ejemplo: https://moodle.example.test/campus",
    )?;
    let account = moodle::account(account).ok_or("Escribe el nombre de usuario de tu cuenta de Moodle.")?;
    let binding = site.binding(account);
    let old = if password.is_empty() {
        Some(
            vault::read(&binding)?
                .ok_or("Escribe tu contraseña. No hay una sesión guardada para este sitio y usuario.")?,
        )
    } else {
        None
    };

    moodle::check_site(&site)?;
    let session = Session { site: site.name(), account: account.into() };
    let recovered = old.is_some();
    let (token, private) = match old {
        Some(token) => (token, None),
        None => moodle::ask_token(&site, account, password)?,
    };
    // También valida la forma del token antes de guardarlo.
    let moodle = Moodle::new(site, account, token.clone(), private.clone())?;
    if recovered {
        moodle.service()?;
    } else if remember {
        vault::write(&binding, &token)?;
    }
    if recovered || remember {
        // Solo se recuerda una cuenta: el token de la anterior no debe quedarse sin dueño.
        if let Some((site, s)) = saved().and_then(|s| Some((Site::parse(&s.site)?, s))) {
            let previous = site.binding(&s.account);
            if previous != binding {
                vault::delete(&previous)?;
            }
        }
        save(&session)?;
    }
    *hold(&PENDING) = None;
    *hold(&ACTIVE) = Some(Active { session: session.clone(), token, private });
    Ok(session)
}

/// Borra el token guardado y el sitio.
pub fn forget() -> Result<(), String> {
    *hold(&PENDING) = None;
    let active = hold(&ACTIVE).take().map(|a| a.session);
    let saved = saved();
    for s in active.iter().chain(&saved) {
        if let Some(site) = Site::parse(&s.site) {
            vault::delete(&site.binding(&s.account))?;
        }
    }
    // El archivo va al final: si el almacén falla, aún se sabe qué falta borrar.
    match fs::remove_file(home().join("academia.json")) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("El token se borró, pero no pude quitar academia.json: {e}"))
        }
        _ => Ok(()),
    }
}

pub fn agenda() -> Result<Agenda, String> {
    Ok(tasks::agenda(&connect()?)?)
}

pub fn attendance() -> Result<Vec<Attendance>, String> {
    Ok(tasks::attendance(&connect()?)?)
}

pub fn detail(course_id: u64, task_id: u64) -> Result<Detail, String> {
    Ok(tasks::load(&connect()?, course_id, task_id)?.detail)
}

/// Guarda un adjunto en `dir` sin pisar archivos; devuelve la ruta final.
pub fn download(course_id: u64, task_id: u64, file_id: &str, dir: &Path) -> Result<PathBuf, String> {
    Ok(tasks::download(&connect()?, course_id, task_id, file_id, dir)?)
}

/// Con `file`, prepara subir ese archivo; sin él, enviar el borrador existente. No escribe nada.
pub fn plan(course_id: u64, task_id: u64, file: Option<&Path>) -> Result<Plan, String> {
    *hold(&PENDING) = None;
    let (plan, pending) = tasks::plan(&connect()?, course_id, task_id, file)?;
    *hold(&PENDING) = Some(pending);
    Ok(plan)
}

/// Ejecuta un plan ya aceptado y comprueba en Moodle que quedó como se prometió.
pub fn confirm(plan_id: &str) -> Result<Detail, String> {
    let plan = hold(&PENDING)
        .take_if(|p| p.id == plan_id)
        .ok_or("Esta confirmación ya no está disponible. Prepara la entrega otra vez.")?;
    if Instant::now() >= plan.expires {
        return Err("La confirmación caducó. Prepara la entrega otra vez.".into());
    }
    // Entre dos procesos de Maestro (ventana y terminal) o dos hilos, solo uno escribe.
    let dir = home();
    let lock = fs::create_dir_all(&dir)
        .and_then(|()| fs::File::create(dir.join("academia.lock")))
        .map_err(|e| format!("No pude guardar en {}: {e}", dir.display()))?;
    lock.try_lock().map_err(|_| "Hay otra entrega de Maestro en curso. Espera a que termine.")?;
    Ok(tasks::confirm(&connect()?, &plan)?)
}
