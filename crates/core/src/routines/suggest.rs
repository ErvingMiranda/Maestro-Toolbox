//! Un primer borrador de rutina a partir de lo que hay en el disco. Solo mira: se revisa antes de guardar.

use super::{Kind, Routine, Step, git, steps};
use crate::{file_name, system};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
};

const PYTHON: &str = if cfg!(windows) { ".venv/Scripts/python.exe" } else { ".venv/bin/python" };

/// Un script, un documento o un proyecto.
pub fn suggest(path: &Path) -> Result<Routine, String> {
    let name = file_name(path);
    if path.is_file() {
        let folder = path.parent().map(PathBuf::from);
        let target = path.to_string_lossy().into_owned();
        let title = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        // Lo que se interpreta o se ejecuta es un paso que corre; lo demás se abre.
        let program = steps::needs(&target).is_some() || ["exe", "cmd", "bat", ""].contains(&&*system::ext(path));
        if !program {
            system::opens(path)?;
            let target = steps::literal(&target);
            let step = Step { label: format!("Abrir {name}"), kind: Kind::Open, target, ..Step::default() };
            return Ok(Routine { name: title, folder, steps: vec![step], ..Routine::default() });
        }
        let mut step = Step { label: format!("Ejecutar {name}"), limit: USED, ..Step::default() };
        let repo = git::root(path);
        step.cmd = vec![steps::literal(&match &repo {
            // Con la ruta completa se ejecutaría el original, aunque se eligiera otra versión.
            Some(root) => {
                step.dir = steps::literal(&below(root, path.parent().unwrap_or(root)));
                format!("./{name}")
            }
            None => target,
        })];
        let folder = folder.filter(|_| repo.is_none());
        return Ok(Routine { name: title, repo, folder, steps: vec![step], ..Routine::default() });
    }
    if !path.is_dir() {
        return Err(format!("No encuentro {}.", path.display()));
    }
    let repo = git::root(path);
    let sub = repo.as_ref().map(|root| below(root, path)).unwrap_or_default();
    let folder = repo.is_none().then(|| path.into());
    let mut r = Routine { name, repo, folder, ..Routine::default() };
    // El proyecto y, si dentro hay varios, como `frontend` y `backend`, cada uno de ellos.
    let mut parts: Vec<String> = fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| !n.starts_with('.') && !["node_modules", "target", "venv"].contains(&n.as_str()))
        .collect();
    parts.sort();
    for part in std::iter::once(String::new()).chain(parts) {
        if r.steps.is_empty() || !part.is_empty() {
            node(&mut r, path, &part);
            python(&mut r, path, &part);
            rust(&mut r, path, &part);
        }
    }
    // Se miró desde la carpeta elegida, y en la copia todo cuelga de la raíz del proyecto.
    for s in &mut r.steps {
        s.dir = steps::literal(&within(&sub, &s.dir));
        for p in s.inputs.iter_mut().chain(&mut s.outputs) {
            *p = within(&sub, p);
        }
    }
    let web = r.ports.keys().next().cloned();
    if let Some(port) = web {
        let target = format!("http://localhost:{{puerto.{port}}}/");
        r.steps.push(Step { label: "Abrir en el navegador".into(), kind: Kind::Open, target, ..Step::default() });
    }
    Ok(r)
}

fn words(text: &str) -> Vec<String> {
    text.split(' ').map(String::from).collect()
}

fn within(part: &str, name: &str) -> String {
    let both = if part.is_empty() || name.is_empty() { "" } else { "/" };
    format!("{part}{both}{name}")
}

/// El camino desde la raíz del proyecto, con `/` en todos los sistemas.
fn below(root: &Path, path: &Path) -> String {
    let parts = path.strip_prefix(root).unwrap_or(Path::new("")).components();
    parts.map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
}

fn of(what: &str, part: &str) -> String {
    if part.is_empty() { what.into() } else { format!("{what} de {part}") }
}

/// Doce horas: un programa que se usa no se cierra a la media hora, y se ve en el editor.
const USED: u64 = 12 * 60 * 60;

/// Un puerto con nombre propio para cada parte que sirve páginas.
fn port(r: &mut Routine, part: &str, usual: u16) -> String {
    let plain: String = crate::plain(part).chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let base = if plain.is_empty() { "web".into() } else { plain };
    // `api-web` y `api_web` se quedan en lo mismo, y cada uno necesita el suyo.
    let name = (1..).map(|n| if n == 1 { base.clone() } else { format!("{base}_{n}") });
    let name = name.into_iter().find(|n| !r.ports.contains_key(n)).unwrap_or_default();
    r.ports.insert(name.clone(), usual);
    format!("{{puerto.{name}}}")
}

fn node(r: &mut Routine, root: &Path, part: &str) {
    let dir = root.join(part);
    let Ok(text) = fs::read_to_string(dir.join("package.json")) else { return };
    let Ok(package) = serde_json::from_str::<Value>(&text) else { return };
    let Some(script) = ["dev", "start"].into_iter().find(|s| package["scripts"][s].is_string()) else { return };
    let known = [
        ("pnpm-lock.yaml", "pnpm", "pnpm install --frozen-lockfile"),
        ("yarn.lock", "yarn", "yarn install"),
        ("package-lock.json", "npm", "npm ci"),
    ];
    let lock = known.into_iter().find(|(f, ..)| dir.join(f).is_file());
    let (tool, install) = lock.map_or(("npm", "npm install"), |(_, t, i)| (t, i));
    let mut inputs = vec![within(part, "package.json")];
    inputs.extend(lock.map(|(f, ..)| within(part, f)));
    let mut outputs = vec![within(part, "node_modules")];
    // Con varios paquetes, cada uno puede tener también su `node_modules`, y no se sabe cuáles hasta instalar.
    // Conservar solo el de arriba los dejaría con otras versiones: se instala siempre.
    if several(&dir) {
        (inputs, outputs) = Default::default();
    }
    r.steps.push(Step {
        label: of("Instalar dependencias", part),
        cmd: words(install),
        dir: part.into(),
        inputs,
        outputs,
        ..Step::default()
    });
    let mut serve = Step {
        label: of("Servidor", part),
        kind: Kind::Serve,
        cmd: words(&format!("{tool} run {script}")),
        dir: part.into(),
        ..Step::default()
    };
    if package["scripts"][script].as_str().is_some_and(|s| s.starts_with("vite")) {
        let port = port(r, part, 5173);
        serve.cmd.extend((tool == "npm").then(|| "--".into()));
        serve.cmd.extend(["--port".into(), port.clone(), "--strictPort".into()]);
        serve.ready = format!("http://localhost:{port}/");
    } else {
        let port = port(r, part, 3000);
        serve.ready = format!("http://localhost:{port}/");
        serve.env.insert("PORT".into(), port);
    }
    r.steps.push(serve);
}

/// ¿Se instala junto con otros paquetes del mismo proyecto? Puede decirlo esa carpeta o cualquiera de encima.
fn several(dir: &Path) -> bool {
    for d in dir.ancestors() {
        let read = |f: &str| fs::read_to_string(d.join(f)).unwrap_or_default();
        let package = serde_json::from_str::<Value>(&read("package.json")).unwrap_or_default();
        if !package["workspaces"].is_null() || read("pnpm-workspace.yaml").lines().any(|l| l.starts_with("packages:")) {
            return true;
        }
        if d.join(".git").exists() {
            break;
        }
    }
    false
}

fn python(r: &mut Routine, root: &Path, part: &str) {
    let dir = root.join(part);
    let has = |f: &str| dir.join(f).is_file();
    let Some(main) = ["manage.py", "main.py", "app.py"].into_iter().find(|f| has(f)) else { return };
    let step =
        |label: &str, cmd: Vec<String>| Step { label: of(label, part), cmd, dir: part.into(), ..Step::default() };
    let outputs = vec![within(part, ".venv")];
    let python = if has("uv.lock") {
        let inputs = vec![within(part, "pyproject.toml"), within(part, "uv.lock")];
        r.steps.push(Step { inputs, outputs, ..step("Instalar dependencias", words("uv sync --locked")) });
        PYTHON
    } else if has("requirements.txt") {
        let inputs = vec![within(part, "requirements.txt")];
        let python = if cfg!(windows) { "python" } else { "python3" };
        let create = words(&format!("{python} -m venv .venv"));
        r.steps.push(Step { inputs: inputs.clone(), outputs: outputs.clone(), ..step("Crear el entorno", create) });
        let install = words(&format!("{PYTHON} -m pip install -r requirements.txt"));
        r.steps.push(Step { inputs, outputs, ..step("Instalar dependencias", install) });
        PYTHON
    } else if cfg!(windows) {
        "python"
    } else {
        "python3"
    };
    if main == "manage.py" {
        let port = port(r, part, 8000);
        let cmd = words(&format!("{python} manage.py runserver 127.0.0.1:{port} --noreload"));
        let ready = format!("http://127.0.0.1:{port}/");
        r.steps.push(Step { kind: Kind::Serve, ready, ..step("Servidor", cmd) });
    } else {
        r.steps.push(Step { limit: USED, ..step("Ejecutar", words(&format!("{python} {main}"))) });
    }
}

fn rust(r: &mut Routine, root: &Path, part: &str) {
    if root.join(part).join("Cargo.toml").is_file() {
        // En dos pasos: al detener el programa, el que queda a medias no es el que compila.
        let step = |label: &str, cmd: &str| Step {
            label: of(label, part),
            cmd: words(cmd),
            dir: part.into(),
            ..Step::default()
        };
        r.steps.push(Step { outputs: vec![within(part, "target")], ..step("Compilar", "cargo build") });
        r.steps.push(Step { limit: USED, ..step("Ejecutar", "cargo run") });
    }
}

#[test]
fn propone_pasos_que_se_pueden_guardar() {
    let dir = std::env::temp_dir().join(format!("maestro-sugerir-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let put = |f: &str, text: &str| {
        fs::create_dir_all(dir.join(f).parent().unwrap()).unwrap();
        fs::write(dir.join(f), text).unwrap();
    };
    put("tienda/frontend/package.json", r#"{"scripts":{"dev":"vite"}}"#);
    put("tienda/frontend/package-lock.json", "{}");
    put("tienda/api-web/manage.py", "");
    put("tienda/api-web/requirements.txt", "");
    put("tienda/node_modules/x/package.json", r#"{"scripts":{"dev":"no"}}"#);
    put("guion.py", "print(1)");
    put("apuntes.pdf", "");
    let r = suggest(&dir.join("tienda")).unwrap();
    r.check().unwrap();
    assert_eq!(r.ports.keys().collect::<Vec<_>>(), ["api_web", "frontend"]);
    let labels: Vec<&str> = r.steps.iter().map(|s| s.label.as_str()).collect();
    assert!(labels.contains(&"Crear el entorno de api-web") && labels.contains(&"Servidor de frontend"), "{labels:?}");
    let serve = r.steps.iter().find(|s| s.label == "Servidor de frontend").unwrap();
    assert_eq!(serve.cmd.join(" "), "npm run dev -- --port {puerto.frontend} --strictPort");
    assert_eq!((r.repo, r.folder), (None, Some(dir.join("tienda"))));
    let kind = |f: &str| suggest(&dir.join(f)).unwrap().steps[0].kind;
    assert_eq!((kind("guion.py"), kind("apuntes.pdf")), (Kind::Run, Kind::Open));
    // Lo que se compila va aparte de lo que se detiene: así se aprovecha la próxima vez.
    put("saludo/Cargo.toml", "");
    let r = suggest(&dir.join("saludo")).unwrap();
    let steps: Vec<_> = r.steps.iter().map(|s| (s.cmd.join(" "), s.outputs.join(" "))).collect();
    assert_eq!(steps, [("cargo build".into(), "target".into()), ("cargo run".to_string(), String::new())]);
    assert!(suggest(&dir.join("nada")).is_err());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn lo_que_propone_sirve_tambien_la_segunda_vez() {
    let dir = std::env::temp_dir().join(format!("maestro-sugerir-varios-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let put = |f: &str, text: &str| {
        fs::create_dir_all(dir.join(f).parent().unwrap()).unwrap();
        fs::write(dir.join(f), text).unwrap();
    };
    put("npm/package.json", r#"{"workspaces":["packages/*"],"scripts":{"dev":"vite"}}"#);
    put("pnpm/package.json", r#"{"scripts":{"dev":"vite"}}"#);
    put("pnpm/pnpm-workspace.yaml", "packages:\n  - packages/*\n");
    put("uno/package.json", r#"{"scripts":{"dev":"vite"}}"#);
    // También se usa para ajustes de un proyecto con un solo paquete.
    put("uno/pnpm-workspace.yaml", "onlyBuiltDependencies:\n  - esbuild\n");
    put("app/app.py", "");
    put("suelto.py", "");
    let steps = |f: &str| suggest(&dir.join(f)).unwrap().steps;
    for (what, saved) in [("npm", 0), ("pnpm", 0), ("uno", 1)] {
        let install = &steps(what)[0];
        assert_eq!((install.inputs.len(), install.outputs.len()), (saved, saved), "{what}");
    }
    // Sin nada que arrancar arriba, se propone cada parte, y todas se instalan en la carpeta de arriba.
    put("raiz/package.json", r#"{"workspaces":["web","api"]}"#);
    put("raiz/web/package.json", r#"{"scripts":{"dev":"vite"}}"#);
    put("raiz/api/package.json", r#"{"scripts":{"dev":"node ."}}"#);
    for what in ["raiz", "raiz/web"] {
        let steps = steps(what);
        let mut install = steps.iter().filter(|s| s.label.starts_with("Instalar"));
        assert!(steps.len() > 1 && install.all(|s| s.inputs.is_empty() && s.outputs.is_empty()), "{what}: {steps:#?}");
    }
    // Lo que haya fuera de su repositorio no llega a la copia.
    put("raiz/web/.git", "gitdir: x");
    assert_eq!(steps("raiz/web")[0].outputs.len(), 1);
    // Un programa que se usa no se cierra a la media hora.
    put("macro.docm", "");
    assert!(suggest(&dir.join("macro.docm")).unwrap_err().contains("docm"));
    for what in ["app", "suelto.py"] {
        assert_eq!(steps(what).pop().unwrap().limit, USED, "{what}");
    }
    fs::remove_dir_all(dir).unwrap();
}
