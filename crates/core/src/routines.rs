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
    Link, Mark, RunView, State, StepView, active, answer, clean, cleaning, clear_history, forget, history, log, quit,
    run_open, start, stop, view,
};
pub use share::{
    Arrival, EXAMPLE, Export, Gap, Need, SCHEMA, Taken, Twin, adapt, adapted, arrive, dropped, export, for_ai, guide,
    receive, receive_renamed, settle, validate,
};
pub use suggest::suggest;

use crate::store;
use regex::Regex;
use serde::{Deserialize, Serialize, de::IgnoredAny};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex, PoisonError},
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

impl Control {
    /// ¿Puede valer eso? Un interruptor solo dice sí o no, y una lista, lo que hay en ella.
    fn admits(&self, value: &str) -> bool {
        match self.kind {
            ControlKind::Switch => ["true", "false"].contains(&value),
            ControlKind::Choice => self.options.iter().any(|o| o.value == value),
            _ => true,
        }
    }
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

impl Memory {
    /// Cambia los valores recordados: los últimos y los de cada configuración guardada.
    fn each(&mut self, mut change: impl FnMut(&mut BTreeMap<String, String>)) {
        change(&mut self.last.values);
        self.presets.iter_mut().for_each(|p| change(&mut p.setup.values));
    }

    /// Pone a lo recordado los identificadores nuevos de las opciones.
    fn rename(&mut self, renamed: &BTreeMap<String, String>) {
        self.each(|v| rename_keys(v, renamed));
    }

    /// Solo lo que se puede recordar de esa rutina: ni opciones que ya no tiene, ni contraseñas.
    fn keep_only(&mut self, r: &Routine) {
        let fits = |id: &String| r.controls.iter().any(|c| c.id == *id && c.kind != ControlKind::Secret);
        self.each(|v| v.retain(|id, _| fits(id)));
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    pub setup: Setup,
}

/// Lo que valía cada opción, con su identificador de ahora. En `renamed`, una que se quitó va con el nombre vacío.
fn rename_keys(values: &mut BTreeMap<String, String>, renamed: &BTreeMap<String, String>) {
    let now = |k: String| match renamed.get(&k) {
        Some(n) => Some(n.clone()).filter(|n| !n.is_empty()),
        None => (!renamed.values().any(|n| *n == k)).then_some(k),
    };
    *values = std::mem::take(values).into_iter().filter_map(|(k, v)| Some((now(k)?, v))).collect();
}

/// Las opciones de antes con un valor a la vista que ahora son una contraseña: lo que valían hay que olvidarlo.
fn veiled(old: &Routine, now: &Routine, renamed: &BTreeMap<String, String>) -> BTreeSet<String> {
    let secret = now.secret_ids();
    let shown = old.controls.iter().filter(|c| !matches!(c.kind, ControlKind::Secret | ControlKind::Switch));
    let same = |id: &&String| match renamed.get(*id) {
        Some(n) => secret.contains(n),
        None => secret.contains(id) && !renamed.values().any(|n| n == *id),
    };
    shown.map(|c| &c.id).filter(same).cloned().collect()
}

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

const DIR: &str = "rutinas";
/// Los nombres que Maestro pone por su cuenta. `puerto.` y `azar.` llevan otro detrás.
const BUILT_IN: [&str; 7] = ["carpeta", "datos", "ejecucion", "rama", "commit", "hoy", "ahora"];

impl Routine {
    /// Sin lo que no usa: al cambiar un paso o una opción de tipo quedan restos, y ni se comprueban, ni se ejecutan, ni
    /// se guardan. De una contraseña, tampoco el valor: ese va al almacén.
    fn lean(mut self) -> Self {
        if self.repo.is_some() {
            self.folder = None;
        }
        for c in &mut self.controls {
            if c.kind != ControlKind::Choice {
                c.options.clear();
            }
            if c.kind == ControlKind::Secret || !c.admits(&c.default) {
                c.default.clear();
            }
        }
        for s in self.steps.iter_mut().chain(&mut self.finally) {
            *s = std::mem::take(s).lean();
        }
        self
    }

    /// Cambia el identificador de unas opciones y todo lo que las nombra, igual que hace el editor.
    fn rename(&mut self, renamed: &BTreeMap<String, String>) {
        let now = |id: &str| renamed.get(id).filter(|n| !n.is_empty());
        for c in &mut self.controls {
            c.id = now(&c.id).unwrap_or(&c.id).clone();
        }
        self.steps.iter_mut().chain(&mut self.finally).for_each(|s| s.rename(renamed));
    }

    /// Lo que no se admite al guardar una rutina. Aparte de `check`: una que ya tenías guardada se sigue abriendo.
    fn clashes(&self) -> Result<(), String> {
        // `${Nombre}` es de una consola, no un marcador mal escrito.
        static NAMED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\$?)\{([A-Za-z0-9_.]+)\}").expect("regex fija"));
        let texts: Vec<String> =
            self.steps.iter().chain(&self.finally).flat_map(Step::texts).map(|t| t.replace("{{", "")).collect();
        let named = texts.iter().flat_map(|t| NAMED.captures_iter(t)).map(|c| c.extract::<2>().1);
        for name in named.filter(|[console, _]| console.is_empty()).map(|[_, name]| name) {
            let right = name.to_lowercase();
            if right != name && self.known(&right) {
                return Err(format!(
                    "{{{name}}} se quedaría escrito tal cual. Si es un marcador, va en minúsculas: {{{right}}}. Si querías escribir las llaves, dóblalas: {{{{{name}}}}}."
                ));
            }
        }
        for c in &self.controls {
            let mut values = BTreeSet::new();
            if let Some(o) = c.options.iter().find(|o| !values.insert(&o.value)) {
                return Err(match o.value.as_str() {
                    "" => format!(
                        "En la lista «{}» hay varias opciones sin su `value`: se elija la que se elija, sería la primera.",
                        c.label
                    ),
                    v => format!(
                        "En la lista «{}» hay dos opciones que valen «{v}»: se elija la que se elija, sería la primera.",
                        c.label
                    ),
                });
            }
            let mark = format!("{{{}}}", c.id);
            if !c.id.contains(|c: char| c.is_ascii_lowercase()) && texts.iter().any(|t| t.contains(&mark)) {
                return Err(format!(
                    "{mark} se quedaría escrito tal cual: ponle alguna letra al identificador de «{}».",
                    c.label
                ));
            }
            // Así recibe cada programa las opciones y los puertos, y con el mismo nombre uno taparía al otro.
            let var = run::variable(&c.id);
            if let Some(p) = self.ports.keys().find(|p| run::variable(&format!("puerto.{p}")) == var) {
                return Err(format!(
                    "La opción «{}» y el puerto «{p}» llegarían a los programas con el mismo nombre, {var}. Cambia el identificador de uno de los dos.",
                    c.label
                ));
            }
        }
        // Una condición que nunca se cumple parece un paso que se hace, y no se hace.
        for (s, w) in self.steps.iter().chain(&self.finally).flat_map(|s| s.when.iter().map(move |w| (s, w))) {
            let Some(c) = self.controls.iter().find(|c| c.id == w.control) else { continue };
            if c.kind == ControlKind::Secret {
                return Err(format!(
                    "«{}» depende de la contraseña «{}», y su valor quedaría escrito en la rutina. Usa un interruptor para decidirlo.",
                    s.label, c.label
                ));
            }
            if !c.admits(&w.is) {
                return Err(format!(
                    "«{}» solo se hace si «{}» vale «{}», y no puede valer eso: no se haría nunca. Corrige su condición.",
                    s.label, c.label, w.is
                ));
            }
        }
        Ok(())
    }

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
            step.clone().lean().check(self).map_err(at)?;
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
            let fallback = || match c.kind {
                ControlKind::Switch if c.default != "true" => "false".into(),
                ControlKind::Choice if !c.admits(&c.default) => {
                    c.options.first().map(|o| o.value.clone()).unwrap_or_default()
                }
                _ => c.default.clone(),
            };
            given.get(&c.id).filter(|v| c.admits(v)).cloned().unwrap_or_else(fallback)
        };
        self.controls.iter().filter(|c| c.kind != ControlKind::Secret).map(|c| (c.id.clone(), pick(c))).collect()
    }
}

/// Una variable de Maestro en lo que se ejecuta: lo que lleva delante, su nombre entero y lo que la cierra.
/// En Windows da igual cómo se escriba, pero en minúsculas solo cuenta donde se ve que se lee del sistema: `maestro_web`
/// puede ser una imagen o un archivo, y `$maestro_web`, una variable del propio script.
static VARIABLE: LazyLock<Regex> = LazyLock::new(|| {
    let read = r#"env:\\?|env\.|environ\[\s*["']|environ\.get\(\s*["']|getenv\(\s*["']|environmentvariable\(\s*["']|\bdefined\s+"#;
    Regex::new(&format!(r"(?i)({read})(maestro_\w+)()|([%!])(maestro_\w+)([%!:])|(?-i)()\b(MAESTRO_[A-Z0-9_]+)\b()"))
        .expect("regex fija")
});

impl Step {
    /// Solo los campos que usa este tipo de paso.
    fn lean(self) -> Self {
        let Step { label, kind, when, optional, limit, retries, .. } = self;
        let base = Step { label, kind, when, optional, ..Step::default() };
        match kind {
            Kind::Copy => Step { from: self.from, to: self.to, ..base },
            Kind::Open => Step { target: self.target, ..base },
            Kind::Run | Kind::Serve => {
                let (cmd, script, dir, env) = (self.cmd, self.script, self.dir, self.env);
                let both = Step { cmd, script, dir, env, limit, retries, ..base };
                match kind {
                    Kind::Serve => Step { ready: self.ready, ..both },
                    _ => Step { inputs: self.inputs, outputs: self.outputs, ..both },
                }
            }
        }
    }

    /// Todo texto donde puede haber marcadores, en los campos que usa este tipo de paso.
    fn texts(&self) -> Vec<&String> {
        match self.kind {
            Kind::Run => [&self.dir].into_iter().chain(&self.cmd).chain(self.env.values()).collect(),
            Kind::Serve => [&self.dir, &self.ready].into_iter().chain(&self.cmd).chain(self.env.values()).collect(),
            Kind::Copy => vec![&self.from, &self.to],
            Kind::Open => vec![&self.target],
        }
    }

    /// ¿Lleva su marcador? Es la única forma de que le llegue una contraseña.
    fn marks(&self, id: &str) -> bool {
        self.texts().iter().any(|t| steps::names(t).is_ok_and(|n| n.contains(&id)))
    }

    /// ¿Lee algún programa suyo la variable de ese dato? El nombre entero: `MAESTRO_DESTINO_2` es de otro.
    fn reads(&self, id: &str) -> bool {
        let var = run::variable(id);
        let named = |t: &String| VARIABLE.captures_iter(t).any(|c| c.extract::<3>().1[1].eq_ignore_ascii_case(&var));
        !run::MINE.contains(&var.as_str()) && [&self.script].into_iter().chain(self.texts()).any(named)
    }

    /// ¿Depende de esa opción? Por su marcador, por una condición o porque un programa lee su variable.
    fn uses(&self, id: &str) -> bool {
        self.marks(id) || self.when.iter().any(|w| w.control == id) || self.reads(id)
    }

    fn rename(&mut self, renamed: &BTreeMap<String, String>) {
        static MARK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{\{|\}\}|\{([a-z0-9_]+)\}").expect("regex fija"));
        let list: Vec<(&String, &String)> = renamed.iter().filter(|(_, now)| !now.is_empty()).collect();
        let now = |id: &str| list.iter().find(|(was, _)| *was == id).map(|(_, now)| *now);
        let mark = |t: &mut String| {
            let put = |m: &regex::Captures| match m.get(1).and_then(|id| now(id.as_str())) {
                Some(n) => format!("{{{n}}}"),
                None => m[0].to_string(),
            };
            *t = MARK.replace_all(t, put).into_owned();
        };
        let var = |t: &mut String| {
            let put = |m: &regex::Captures| {
                let (all, [sign, name, end]) = m.extract();
                let new = list.iter().find(|(was, _)| run::variable(was).eq_ignore_ascii_case(name));
                new.map_or_else(|| all.to_string(), |(_, now)| format!("{sign}{}{end}", run::variable(now)))
            };
            *t = VARIABLE.replace_all(t, put).into_owned();
        };
        let Step { dir, ready, from, to, target, .. } = self;
        [dir, ready, from, to, target].into_iter().for_each(mark);
        self.env.values_mut().chain(&mut self.cmd).for_each(mark);
        self.cmd.iter_mut().chain([&mut self.script]).for_each(var);
        for w in &mut self.when {
            w.control = now(&w.control).unwrap_or(&w.control).clone();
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
        for p in self.inputs.iter().chain(&self.outputs) {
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
            self.inputs.is_empty() || !self.outputs.is_empty(),
            "para poder saltarlo hace falta decir también qué deja preparado.",
        )?;
        for name in self.env.keys() {
            need(!name.is_empty() && !name.contains(['=', '\0']), "hay una variable de entorno sin nombre válido.")?;
        }
        for t in self.texts() {
            for name in steps::names(t)? {
                need(
                    r.known(name) || !steps::surely(name),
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

/// Un resumen corto de una ruta, para dar nombre a algo suyo.
fn short(path: &Path) -> String {
    // Windows no distingue mayúsculas; en los demás son dos sitios.
    let name = path.to_string_lossy();
    let id = Sha256::digest(if cfg!(windows) { name.to_lowercase() } else { name.into_owned() });
    id.iter().take(5).map(|b| format!("{b:02x}")).collect()
}

/// Distingue esta carpeta de datos de las de otros Maestro, estén en este equipo o en otro con el que comparte un disco.
fn home_id() -> String {
    let home = steps::future(&store::home()).unwrap_or_else(|_| store::home());
    let machine = env::var("COMPUTERNAME").or_else(|_| fs::read_to_string("/etc/hostname")).unwrap_or_default();
    short(&home.join(machine.trim()))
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
    /// Aunque no se pueda leer lo demás: así se sabe cuál es, y nadie la confunde con otra.
    pub name: String,
    pub routine: Option<Routine>,
    pub error: Option<String>,
    /// Si se entiende pero algo en ella no vale, para corregirla en el editor en vez de darla por perdida.
    pub draft: Option<Routine>,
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
        .map(saved)
        .collect();
    list.sort_by_key(|s| (!s.memory.favorite, crate::plain(&s.name)));
    list
}

fn saved(id: String) -> Saved {
    let (routine, error) = match get(&id) {
        Ok(r) => (Some(r), None),
        Err(e) => (None, Some(e)),
    };
    let text = if routine.is_none() { store::read(&file(&id)) } else { String::new() };
    let written = || {
        let doc: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
        Some(doc["name"].as_str()?.trim().to_string()).filter(|n| !n.is_empty())
    };
    let name = routine.as_ref().map(|r| r.name.clone()).or_else(written).unwrap_or_else(|| id.clone());
    let draft = parse(&text).ok().map(|r| Routine { id: id.clone(), ..r });
    Saved { memory: memory(&id), name, routine, error, draft, id }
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
    if !path.exists() {
        return Err("Esa rutina ya no existe.".into());
    }
    let mut r = parse(&read_text(&path)?)?;
    r.check()?;
    r.id = id.into();
    Ok(r)
}

/// Lee un archivo que pudo escribir otro programa y, si no puede, dice qué hacer.
pub fn read_text(path: &Path) -> Result<String, String> {
    let name = crate::file_name(path);
    fs::read_to_string(path).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => format!("No encuentro {}.", path.display()),
        io::ErrorKind::InvalidData => format!(
            "«{name}» no está guardado en UTF-8. Ábrelo con un editor de texto, como el Bloc de notas, y guárdalo con esa codificación."
        ),
        _ => format!("No pude leer «{name}»: {e}"),
    })
}

/// Lee una rutina escrita como texto. Puede estar a medias: se comprueba al guardarla.
pub fn parse(text: &str) -> Result<Routine, String> {
    let text = text.trim_start_matches('\u{feff}');
    share::supported(text)?;
    let mut r: Routine = serde_json::from_str(text).map_err(share::explain)?;
    // El identificador es de este equipo. Uno que llegue escrito reemplazaría a la tuya y usaría sus secretos.
    r.id.clear();
    Ok(r.lean())
}

/// Tal como se guarda: con el número del formato y sin lo que está vacío.
pub fn text(r: &Routine) -> String {
    serde_json::to_string_pretty(&share::document(r, None)).unwrap_or_default()
}

/// Guarda una rutina nueva, sin `id`, o los cambios de una que ya existe. Devuelve su identificador.
pub fn save(r: Routine) -> Result<String, String> {
    save_renamed(r, &BTreeMap::new())
}

/// Como `save`, si al editarla alguna opción cambió de identificador: `renamed` lleva de cada una el de antes y el de
/// ahora. Lo que tenía guardado, contraseña incluida, se va con ella.
pub fn save_renamed(r: Routine, renamed: &BTreeMap<String, String>) -> Result<String, String> {
    let mut r = r.lean();
    r.name = r.name.trim().into();
    r.check()?;
    r.clashes()?;
    r.repo.as_deref().map_or(Ok(()), git::whole)?;
    if r.id.is_empty() {
        return create(r);
    }
    let id = r.id.clone();
    // Tal como estaba, para poder dejarlo igual si algo falla. Sin saber qué había, no se escribe encima.
    let before = fs::read(get_file(&id)?).map_err(|e| format!("No pude leer la rutina para cambiarla: {e}"))?;
    // Si no se entiende lo que había, no se sabe qué sobra: cada opción sigue siendo la misma.
    let old = std::str::from_utf8(&before).ok().and_then(|t| parse(t).ok());
    let secret = |id: &String| old.as_ref().is_none_or(|o| o.secret_ids().contains(id));
    // De qué opción de antes sale lo guardado de cada una de ahora.
    let from = |id: &String| match renamed.iter().find(|(_, now)| *now == id) {
        Some((was, _)) => Some(was.clone()),
        None => (!renamed.contains_key(id)).then(|| id.clone()),
    };
    let texts = old.as_ref().map(|o| veiled(o, &r, renamed)).unwrap_or_default();
    // Lo que está en marcha, se recoge o quedó por recoger cuenta con los nombres y los valores que tenía.
    if !(texts.is_empty() && renamed.is_empty()) {
        if !run::ours(true) {
            return Err(run::OTHER.into());
        }
        if active().iter().any(|v| v.routine == id) {
            return Err(
                "Está en marcha. Detenla antes de cambiar el identificador de una opción o de hacerla contraseña."
                    .into(),
            );
        }
        if run::collecting(&id) {
            return Err("Estoy recogiendo lo que dejó una ejecución anterior. Espera a que termine y guárdala.".into());
        }
    }
    if !texts.is_empty() && history().iter().any(|v| v.routine == id && v.can_clean) {
        return Err(
            "Una ejecución anterior dejó algo por recoger y puede necesitar lo que escribiste en esa opción. Recógela o descártala antes de hacerla contraseña."
                .into(),
        );
    }

    let wanted = r.secret_ids();
    let moves: Vec<(String, String)> =
        wanted.iter().filter_map(|c| Some((from(c).filter(secret)?, c.clone()))).collect();
    let stays = |c: &String| moves.iter().any(|(was, now)| was == c && now == c);
    // Las que ya no pide, las que cambian de nombre y las que quedaran de otra que se llamaba así y alguien borró a mano.
    let mut touched: Vec<String> = old.as_ref().map(|o| o.secret_ids()).unwrap_or_default();
    touched.extend(moves.iter().map(|(was, _)| was.clone()).chain(wanted));
    touched.retain(|c| !stays(c));
    touched.sort();
    touched.dedup();

    let _turn = REMEMBERING.lock().unwrap_or_else(PoisonError::into_inner);
    let kept = store::home().join(memory_file(&id));
    let remembered = match fs::read(&kept) {
        Ok(b) => Some(b),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("No pude leer lo que recordaba de esta rutina: {e}")),
    };
    let known: Memory = remembered.as_deref().and_then(|b| serde_json::from_slice(b).ok()).unwrap_or_default();
    let mut new = known.clone();
    new.each(|v| {
        let had = std::mem::take(v);
        let value = |c: &Control| had.get(&from(&c.id)?).cloned();
        let mine = r.controls.iter().filter(|c| old.is_none() || !from(&c.id).is_some_and(|w| secret(&w)));
        v.extend(mine.filter_map(|c| Some((c.id.clone(), value(c)?))));
    });
    new.keep_only(&r);
    let remember = |m: &Memory| store::write(&memory_file(&id), &serde_json::to_string_pretty(m).unwrap_or_default());
    // Las contraseñas, al final: si algo de lo anterior no se puede guardar, siguen donde estaban.
    // Y lo primero, quitar del historial lo que ahora es contraseña: si no se puede, mejor saberlo antes de darlo por hecho.
    if !texts.is_empty() {
        run::revise(&id, &BTreeMap::new(), &texts)?;
    }
    let done = store::write(&file(&id), &text(&r))
        .and_then(|()| if new == known { Ok(()) } else { remember(&new) })
        .and_then(|()| move_secrets(&id, &touched, &moves));
    if let Err(e) = done {
        let _ = store::replace(&store::home().join(file(&id)), &before);
        let _ = match remembered {
            None => fs::remove_file(kept),
            Some(b) => store::replace(&kept, &b),
        };
        return Err(e);
    }
    if !renamed.is_empty() {
        let _ = run::revise(&id, renamed, &BTreeSet::new());
    }
    Ok(id)
}

fn create(mut r: Routine) -> Result<String, String> {
    let base = slug(&r.name);
    // Ni el de otra, ni el de una que alguien borró a mano y dejó ejecuciones: las recogería con los pasos de esta.
    let past: BTreeSet<String> = history().into_iter().map(|v| v.routine).collect();
    let taken = |id: &str| store::home().join(file(id)).exists() || past.contains(id);
    r.id = (1..).map(|n| if n == 1 { base.clone() } else { format!("{base}-{n}") }).find(|i| !taken(i)).unwrap();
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
    // Antes que el archivo: después nadie sabría qué contraseñas buscar.
    let taken = take_secrets(id, &credentials(&path)).map_err(|e| {
        format!("No la eliminé, porque sus contraseñas se quedarían guardadas. {e} Ábrelo y vuelve a intentarlo.")
    })?;
    if let Err(e) = trash::delete(&path)
        && path.exists()
    {
        let lost = if give_secrets(id, &taken) { "" } else { LOST };
        return Err(format!("No pude enviarla a la Papelera: {e} {lost}").trim_end().into());
    }
    for e in envs().into_iter().filter(|e| e.routine == id) {
        let _ = drop_env(&e.name);
    }
    let _ = fs::remove_file(store::home().join(memory_file(id)));
    for n in 1.. {
        if fs::remove_file(store::home().join(aside_file(id, n))).is_err() {
            break;
        }
    }
    // Si no, otra rutina con el mismo nombre heredaría su historial.
    for v in past() {
        let _ = forget(&v.id);
    }
    Ok(())
}

/// Las contraseñas que puede tener guardadas el archivo de una rutina. Se buscan en el texto, porque también hay que
/// quitar las de una que ya no se puede leer. De más no importa: con ese nombre solo puede haber algo suyo.
fn credentials(path: &Path) -> Vec<String> {
    static ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""id"\s*:\s*"([a-z0-9_]+)""#).expect("regex fija"));
    let text = fs::read(path).unwrap_or_default();
    let text = String::from_utf8_lossy(&text);
    // Sin ninguna no hace falta el almacén, que en algunos sistemas ni existe.
    let any = text.contains(r#""secret""#);
    ID.captures_iter(&text).filter(|_| any).map(|c| c[1].to_string()).collect()
}

fn memory_file(id: &str) -> String {
    format!("{DIR}/memoria/{id}.json")
}

fn aside_file(id: &str, n: u32) -> String {
    format!("{DIR}/memoria/{id}.previa-{n}.json")
}

/// Antes de escribir encima de lo que se recuerda de una rutina. Si no se entiende, porque lo escribió un Maestro más
/// nuevo o alguien lo retocó, se aparta: ahí hay configuraciones y permisos que nadie ha pedido borrar.
fn keep_unread(id: &str) -> Result<(), String> {
    let at = store::home().join(memory_file(id));
    match fs::read_to_string(&at) {
        Ok(t) if t.trim().is_empty() || serde_json::from_str::<Memory>(&t).is_ok() => return Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) if e.kind() != io::ErrorKind::InvalidData => {
            return Err(format!("No pude leer lo que recordaba de esta rutina: {e}"));
        }
        _ => {}
    }
    let to = (1..).map(|n| store::home().join(aside_file(id, n))).find(|to| !to.exists()).unwrap();
    fs::rename(&at, to).map_err(|e| format!("No entiendo lo que recordaba de esta rutina y no pude apartarlo: {e}"))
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
    keep_unread(id)?;
    let mut m = memory(id);
    change(&mut m);
    if let Ok(r) = get(id) {
        m.keep_only(&r);
    }
    store::write(&memory_file(id), &serde_json::to_string_pretty(&m).map_err(|e| e.to_string())?)?;
    Ok(m)
}

/// Las que encajan con lo escrito, para la bandeja y los comandos: las que se llaman justo así o, si no hay ninguna, las
/// que lo llevan en el nombre o en su identificador. Si sale más de una, no se elige por nadie.
/// `id:ensayo` nombra una sola, aunque haya otra que se llame igual. Da el identificador y el nombre de cada una.
///
/// Las que no se pueden leer también cuentan: al ejecutarla se dirá por qué no, en vez de lanzar otra que se le parece.
pub fn matching(query: &str) -> Vec<(String, String)> {
    let q = crate::plain(query.trim());
    if q.is_empty() {
        return Vec::new();
    }
    let mut list = all();
    let whole = |s: &Saved| crate::plain(&s.name) == q || (s.routine.is_none() && s.id == slug(&q));
    if let Some(id) = q.strip_prefix("id:") {
        list.retain(|s| s.id == id.trim());
    } else if list.iter().any(whole) {
        list.retain(whole);
    } else {
        list.retain(|s| s.id == q || crate::plain(&s.name).contains(&q));
    }
    list.into_iter().map(|s| (s.id, s.name)).collect()
}

/// Las que se llaman exactamente así. Se consulta con cada tecla, así que solo se releen si algún archivo cambió.
pub fn exact(name: &str) -> Vec<(String, String)> {
    /// Cada archivo con su fecha y su tamaño: retocar uno a mano no cambia la fecha de la carpeta.
    type Files = Vec<(PathBuf, Option<SystemTime>, u64)>;
    static NAMES: Mutex<(Files, Vec<(String, String)>)> = Mutex::new((Vec::new(), Vec::new()));
    let q = crate::plain(name.trim());
    if !(2..=60).contains(&q.chars().count()) {
        return Vec::new();
    }
    let list = fs::read_dir(store::home().join(DIR)).into_iter().flatten().flatten();
    let files: Files = list
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| fs::metadata(e.path()).ok().map(|m| (e.path(), m.modified().ok(), m.len())))
        .collect();
    let ids: Vec<String> = {
        let mut names = NAMES.lock().unwrap_or_else(PoisonError::into_inner);
        if names.0 != files {
            *names = (files, all().into_iter().map(|s| (crate::plain(&s.name), s.id)).collect());
        }
        names.1.iter().filter(|(n, _)| *n == q).map(|(_, id)| id.clone()).collect()
    };
    // Lo leído puede ser de un instante antes de que le cambiaran el nombre.
    let now = ids.into_iter().filter(|id| get_file(id).is_ok()).map(saved);
    now.filter(|s| crate::plain(&s.name) == q).map(|s| (s.id, s.name)).collect()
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
    // De una que no vale también: al corregirla se puede perder alguna, y hay que poder avisar.
    let any = |_| get_file(id).map(|p| credentials(&p));
    let mut ids = get(id).map(|r| r.secret_ids()).or_else(any).unwrap_or_default();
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

/// Quita las contraseñas de `touched` y pone cada una de `moves` donde dice. O todo, o nada.
fn move_secrets(id: &str, touched: &[String], moves: &[(String, String)]) -> Result<(), String> {
    let taken = take_secrets(id, touched)?;
    let of = |was: &String| taken.iter().find(|(c, _)| c == was).map(|(_, v)| v.as_str());
    let moved: Vec<_> = moves.iter().filter_map(|(was, now)| Some((now, of(was)?))).collect();
    let Err(e) = moved.iter().try_for_each(|(now, v)| vault::set(id, now, Some(v))) else { return Ok(()) };
    for (now, _) in &moved {
        let _ = vault::set(id, now, None);
    }
    Err(if give_secrets(id, &taken) { e } else { format!("{e} {LOST}") })
}

/// Las pone donde estaban. Intenta todas aunque falle alguna.
fn give_secrets(id: &str, taken: &[(String, String)]) -> bool {
    taken.iter().filter(|(c, v)| vault::set(id, c, Some(v)).is_err()).count() == 0
}

/// Cómo se llama una contraseña en el almacén, que es uno para todo el sistema. Con otra carpeta de datos, la que diga
/// `MAESTRO_HOME`, lleva delante de cuál es: probar ahí una rutina no puede leer, cambiar ni borrar las de siempre.
#[cfg_attr(test, allow(dead_code))]
fn credential(home: Option<OsString>, id: &str, control: &str) -> String {
    let home = home.filter(|h| !h.is_empty()).map(PathBuf::from);
    let of = home.map(|h| format!("{}/", short(&steps::future(&h).unwrap_or(h))));
    format!("{}{id}/{control}", of.unwrap_or_default())
}

#[cfg(not(test))]
mod vault {
    const SERVICE: &str = "ErvingMiranda.Maestro.Rutinas";

    fn entry(id: &str, control: &str) -> keyring::Result<keyring::Entry> {
        let name = super::credential(std::env::var_os("MAESTRO_HOME"), id, control);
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
