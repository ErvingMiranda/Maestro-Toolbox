//! Las rutinas de verdad: con procesos, repositorios temporales y datos inventados.
//! El programa que ejecutan los pasos es esta misma prueba, para no depender de nada instalado salvo Git.

use super::*;
use std::{
    env,
    io::{Read, Write},
    net::TcpListener,
    process::Command,
    thread,
    time::{Duration, Instant},
};

pub(super) mod vault {
    use std::{collections::BTreeMap, sync::Mutex};
    static ALL: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());
    /// Las que el almacén se niega a borrar.
    pub static STUCK: Mutex<Vec<String>> = Mutex::new(Vec::new());
    pub fn get(id: &str, control: &str) -> Option<String> {
        ALL.lock().unwrap().get(&format!("{id}/{control}")).cloned()
    }
    /// Las que el almacén no deja leer.
    pub static SEALED: Mutex<Vec<String>> = Mutex::new(Vec::new());
    pub fn read(id: &str, control: &str) -> Result<Option<String>, String> {
        if SEALED.lock().unwrap().contains(&format!("{id}/{control}")) {
            return Err("El almacén no deja leer.".into());
        }
        Ok(get(id, control))
    }
    /// Las que el almacén se niega a guardar.
    pub static FULL: Mutex<Vec<String>> = Mutex::new(Vec::new());
    pub fn set(id: &str, control: &str, value: Option<&str>) -> Result<(), String> {
        let key = format!("{id}/{control}");
        if if value.is_none() { &STUCK } else { &FULL }.lock().unwrap().contains(&key) {
            return Err("El almacén no contesta.".into());
        }
        match value {
            Some(v) => ALL.lock().unwrap().insert(key, v.into()),
            None => ALL.lock().unwrap().remove(&key),
        };
        Ok(())
    }
}

/// Lo que hacen los pasos de estas pruebas, según la variable HACER.
#[test]
#[ignore = "lo ejecutan las demás pruebas"]
fn ayudante() {
    let var = |k: &str| env::var(k).unwrap_or_default();
    match var("HACER").as_str() {
        "anotar" => {
            let mut f = fs::File::options().create(true).append(true).open(var("ARCHIVO")).unwrap();
            writeln!(f, "{}", var("TEXTO")).unwrap();
            println!("anotado {}", var("TEXTO"));
        }
        "puerto" => fs::write(var("ARCHIVO"), format!("{}\n{}", var("TEXTO"), var("MAESTRO_PUERTO_WEB"))).unwrap(),
        "fallar" => {
            println!("algo iba bien");
            eprintln!("error: falta la pieza ñ");
            std::process::exit(3);
        }
        // Anota lo que hay en un archivo, o lo que vale una variable.
        "ver" => {
            let said = match env::var(var("CUAL")) {
                Ok(v) => v,
                _ => fs::read_to_string(var("VER")).unwrap_or("(no está)".into()),
            };
            let mut f = fs::File::options().create(true).append(true).open(var("ARCHIVO")).unwrap();
            writeln!(f, "{}", said.trim_end()).unwrap();
        }
        // Anota todo lo que hay en una carpeta.
        "mirar" => {
            let mut f = fs::File::options().create(true).append(true).open(var("ARCHIVO")).unwrap();
            writeln!(f, "{}", inside(Path::new(&var("VER")))).unwrap();
        }
        "esperar" => thread::sleep(Duration::from_secs(60)),
        // Cada vez que arranca lo anota, y sigue el guion: `duerme 500|di listo|falla`, uno por arranque.
        "guion" => {
            let times = lines(Path::new(&var("ARCHIVO"))).len();
            writeln!(fs::File::options().create(true).append(true).open(var("ARCHIVO")).unwrap(), "x").unwrap();
            let script = var("GUION");
            let turn = script.split(';').nth(times).or(script.split(';').next_back()).unwrap().to_string();
            for act in turn.split('|') {
                match act.split_once(' ').unwrap_or((act, "")) {
                    ("duerme", ms) => thread::sleep(Duration::from_millis(ms.parse().unwrap())),
                    ("di", what) => println!("{what}"),
                    // Sin acabar la línea, como quien se queda esperando a que escribas.
                    ("deja", what) => {
                        print!("{what}");
                        std::io::stdout().flush().unwrap();
                    }
                    ("escribe", what) => {
                        let (file, text) = what.split_once('=').unwrap();
                        fs::create_dir_all(Path::new(file).parent().unwrap()).unwrap();
                        fs::write(file, text).unwrap();
                    }
                    ("suma", what) => {
                        let (file, text) = what.split_once('=').unwrap();
                        fs::create_dir_all(Path::new(file).parent().unwrap()).unwrap();
                        let was = fs::read_to_string(file).unwrap_or_default();
                        fs::write(file, was + text).unwrap();
                    }
                    // Como `git clone`: falla si la carpeta ya existe.
                    ("crea", dir) => fs::create_dir(dir).unwrap(),
                    // Deja un archivo con el nombre de lo que dice otro, como quien instala lo que pone una lista.
                    ("instala", what) => {
                        let (list, to) = what.split_once('=').unwrap();
                        fs::create_dir_all(to).unwrap();
                        fs::write(Path::new(to).join(fs::read_to_string(list).unwrap().trim()), "1").unwrap();
                    }
                    ("indice", file) => {
                        let seen = inside(Path::new(file).parent().unwrap());
                        fs::write(file, seen.replace(' ', "+")).unwrap();
                    }
                    ("falla", _) => std::process::exit(1),
                    _ => {}
                }
            }
        }
        // Los segundos que se le digan, y termina sin errores.
        "durar" => thread::sleep(Duration::from_millis(var("MS").parse().unwrap())),
        "caer" => {
            println!("me quedé sin memoria");
            thread::sleep(Duration::from_millis(2500));
            std::process::exit(5);
        }
        // Las primeras veces no arranca, y después tarda: como un equipo con mucho trabajo.
        "a-la-tercera" => {
            let times = lines(Path::new(&var("ARCHIVO"))).len();
            writeln!(fs::File::options().create(true).append(true).open(var("ARCHIVO")).unwrap(), "x").unwrap();
            if times < 2 {
                println!("no dio tiempo");
                if var("QUEDARSE") == "sí" {
                    // Cuando ya se dio por abierto.
                    thread::sleep(Duration::from_millis(1800));
                }
                std::process::exit(1);
            }
            if let Ok(port) = var("PUERTO").parse::<u16>() {
                thread::sleep(Duration::from_millis(1500));
                let l = TcpListener::bind(("127.0.0.1", port)).unwrap();
                for s in l.incoming() {
                    let mut s = s.unwrap();
                    let _ = s.read(&mut [0; 1024]);
                    // La primera página tarda más de lo que se suele esperar.
                    thread::sleep(Duration::from_millis(3500));
                    let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
                }
            }
            if var("QUEDARSE") == "sí" {
                thread::sleep(Duration::from_secs(60));
            }
        }
        "servir" => {
            // Un descendiente que solo muere si se cierra el árbol entero.
            #[expect(clippy::zombie_processes)]
            let child = Command::new(env::current_exe().unwrap()).args(HELPER).env("HACER", "esperar").spawn().unwrap();
            fs::write(var("ARCHIVO"), child.id().to_string()).unwrap();
            let l = TcpListener::bind(("127.0.0.1", var("PUERTO").parse().unwrap())).unwrap();
            for s in l.incoming() {
                let mut s = s.unwrap();
                let _ = s.read(&mut [0; 1024]);
                let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
            }
        }
        "entorno" => {
            println!("clave={} token={} cuaderno={}", var("CLAVE"), var("TOKEN_DE_ANA"), var("MAESTRO_CUADERNO"));
            println!("pase={}{}", var("PGPASSWORD"), var("MAESTRO_PASE"));
        }
        other => panic!("¿{other}?"),
    }
}

/// Los archivos de una carpeta, con lo que dice cada uno: `a=1 dentro/b=2`.
fn inside(dir: &Path) -> String {
    let mut all: Vec<String> = Vec::new();
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        match e.path().is_dir() {
            true => all.extend(inside(&e.path()).split_whitespace().map(|l| format!("{name}/{l}"))),
            false => all.push(format!("{name}={}", fs::read_to_string(e.path()).unwrap_or_default().trim())),
        }
    }
    all.sort();
    all.join(" ")
}

const HELPER: [&str; 4] = ["--ignored", "--exact", "routines::tests::ayudante", "--nocapture"];

fn step(label: &str, what: &str, more: &[(&str, &str)]) -> Step {
    let exe = env::current_exe().unwrap().to_string_lossy().into_owned();
    let env = [("HACER", what)].iter().chain(more).map(|(k, v)| (k.to_string(), v.to_string())).collect();
    Step {
        label: label.into(),
        cmd: [exe].into_iter().chain(HELPER.map(String::from)).collect(),
        env,
        ..Step::default()
    }
}

fn switch(id: &str, on: bool) -> Control {
    Control { id: id.into(), label: format!("Opción {id}"), default: on.to_string(), ..Control::default() }
}

fn place(name: &str) -> PathBuf {
    let dir = store::test_home().join("pruebas").join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn until(run: &str, what: &str, ok: impl Fn(&RunView) -> bool) -> RunView {
    let start = Instant::now();
    loop {
        let v = view(run).unwrap();
        if ok(&v) {
            return v;
        }
        assert!(start.elapsed().as_secs() < 60, "no llegó a «{what}»: {v:#?}\n{}", log(run, v.steps.len() - 1));
        thread::sleep(Duration::from_millis(20));
    }
}

fn finish(run: &str) -> RunView {
    until(run, "terminar", |v| v.state.over() && !active().iter().any(|a| a.id == run));
    // La vista de antes pudo tomarse mientras aún se cerraba.
    view(run).unwrap()
}

fn lines(p: &Path) -> Vec<String> {
    fs::read_to_string(p).unwrap_or_default().lines().map(String::from).collect()
}

#[test]
fn se_guarda_se_recuerda_y_explica_lo_que_falta() {
    store::test_home();
    let r = Routine {
        name: "Mañana de repaso ".into(),
        controls: vec![switch("musica", true)],
        steps: vec![Step { label: "Abrir".into(), kind: Kind::Open, target: "https://a.b".into(), ..Step::default() }],
        ..Routine::default()
    };
    let id = save(r.clone()).unwrap();
    assert_eq!(id, "manana-de-repaso");
    // Otra con el mismo nombre no pisa la primera, y lo que se comparte no lleva su identificador.
    let other = save(r.clone()).unwrap();
    assert_eq!(other, "manana-de-repaso-2");
    assert_eq!(get(&id).unwrap().name, "Mañana de repaso");
    assert_eq!(parse(&text(&get(&id).unwrap())).unwrap().id, "");
    remember(&id, |m| m.favorite = true).unwrap();
    assert!(memory(&id).favorite && !memory(&other).favorite);
    assert_eq!(matching("REPASO").len(), 2);
    assert!(matching("nada de eso").is_empty() && matching("  ").is_empty());

    let bad = |change: &dyn Fn(&mut Routine)| {
        let mut r = r.clone();
        change(&mut r);
        r.check().unwrap_err()
    };
    assert!(bad(&|r| r.steps.clear()).contains("al menos un paso"));
    assert!(bad(&|r| r.steps[0].target.clear()).contains("En el paso 1, «Abrir»"));
    assert!(bad(&|r| r.steps[0].target = "{musca}".into()).contains("no conozco {musca}"));
    let run = Step { label: "Instalar".into(), cmd: vec!["x".into()], ..Step::default() };
    let input = |p: &str| Step { inputs: vec![p.into()], ..run.clone() };
    assert!(bad(&|r| r.steps[0] = input("../fuera")).contains("dentro del proyecto"));
    assert!(bad(&|r| r.controls.push(switch("musica", false))).contains("dos opciones"));
    assert!(bad(&|r| r.controls[0].id = "datos".into()).contains("identificador propio"));
    assert!(bad(&|r| r.steps[0] = input("a.lock")).contains("qué deja preparado"));
    // Los restos de otro tipo de paso no cuentan: aquí `cmd` no se usa.
    let odd = Step { cmd: vec!["{nadie}".into()], inputs: vec!["../fuera".into()], ..r.steps[0].clone() };
    assert!(Routine { steps: vec![odd], ..r.clone() }.check().is_ok());
    assert!(parse(r#"{"name":"x","pasos":[]}"#).unwrap_err().contains("pasos"));
    // Una rutina que te pasan no puede hacerse pasar por una tuya.
    assert_eq!(parse(r#"{"id":"manana-de-repaso","name":"x"}"#).unwrap().id, "");
    assert!(get("../../fuera").is_err());
    // Un valor que ya no existe vuelve al de siempre.
    let values = r.values(&[("musica".to_string(), "quizá".to_string()), ("vieja".into(), "1".into())].into());
    assert_eq!(values, [("musica".to_string(), "true".to_string())].into());

    // Escribir su nombre en el inicio la ofrece, también después de cambiárselo.
    let found = |text: &str| matches!(crate::detect(text), crate::Thing::Routine { id: x, .. } if x == other);
    save(Routine { id: other.clone(), name: "Tarde de música".into(), ..r.clone() }).unwrap();
    assert!(found("tarde de musica") && !found("Mañana de repaso"));
    save(Routine { id: other.clone(), name: "Noche de cine".into(), ..r }).unwrap();
    assert!(found("Noche de cine") && !found("tarde de musica"));
    for name in ["x.exe", "x.bat", "x.sh", "x.lnk", "x.docm", "x"] {
        assert!(crate::system::open_path(Path::new(name)).is_err(), "{name}");
    }
    for name in ["x.odt", "x.DOC", "x.mp3", "x.zip", "x.pdf", "x.rs"] {
        assert!(crate::system::opens(Path::new(name)).is_ok(), "{name}");
    }
}

/// Lo que afecta a toda la ventana se prueba en un proceso aparte, para no estorbar a las demás pruebas.
#[test]
#[ignore = "lo ejecuta la siguiente"]
fn aparte() {
    let dir = place("aparte");
    let notes = dir.join("notas.txt");
    let note = step("Anotar", "anotar", &[("ARCHIVO", &notes.to_string_lossy()), ("TEXTO", "hecho")]);
    let id = save(Routine { name: "Aparte".into(), steps: vec![note], ..Routine::default() }).unwrap();
    // Otra ventana está ejecutando: aquí se puede mirar, pero nada más.
    let other = fs::File::create(store::home().join("rutinas/.en-uso")).unwrap();
    other.lock().unwrap();
    assert!(history().is_empty() && active().is_empty());
    for e in [start(&id, Setup::default()).map(drop), delete(&id), set_envs_root(Some(&dir)), drop_env("x")] {
        assert!(e.unwrap_err().contains("Otra ventana"));
    }
    drop(other);
    // Mirar no se la queda: si no, tener dos abiertas impediría ejecutar en ambas.
    history();
    fs::File::open(store::home().join("rutinas/.en-uso")).unwrap().try_lock().unwrap();

    let first = envs_root();
    set_envs_root(Some(&dir)).unwrap();
    assert!(envs_root().starts_with(&dir) && envs_root() != dir);
    assert_eq!(finish(&start(&id, Setup::default()).unwrap()).state, State::Done);
    assert!(set_envs_root(Some(&dir.join("no existe"))).is_err());
    set_envs_root(None).unwrap();
    assert_eq!((envs_root(), lines(&notes).len()), (first.clone(), 1));
    // Mientras cambia no empieza ninguna, y aunque el cambio falle, después sí.
    let busy: Result<(), String> = run::still(|| start(&id, Setup::default()).map(drop));
    assert!(busy.unwrap_err().contains("cambiando de sitio"));
    assert_eq!(finish(&start(&id, Setup::default()).unwrap()).state, State::Done);
    assert!(!dir.join("Entornos de Maestro").exists(), "se fue y no dejó nada");

    // Donde ya hay algo con ese nombre, solo se quita lo que puso Maestro.
    let (_, repo) = project("aparte-repo");
    let notes = repo.with_file_name("notas.txt");
    let own = save(routine("Con copias", &repo, &notes)).unwrap();
    let taken = dir.join("Entornos de Maestro");
    let mine = ["nota.txt", "con-copias-1.json", "ajena.json", "git/nota.txt", "git/mio.git/HEAD", "datos/nota.txt"];
    for f in mine {
        fs::create_dir_all(taken.join(f).parent().unwrap()).unwrap();
        fs::write(taken.join(f), "{}").unwrap();
    }
    let same = || mine.iter().all(|f| fs::read_to_string(taken.join(f)).is_ok_and(|t| t == "{}"));
    set_envs_root(Some(&dir)).unwrap();
    assert_eq!(finish(&start(&own, remote("develop")).unwrap()).state, State::Done);
    let e = envs().pop().unwrap();
    assert!(envs_root().join(&e.name).exists() && e.name != "con-copias-1" && same());
    // Escrita de otra forma es la misma, y no se suelta nada.
    set_envs_root(Some(&dir.join("."))).unwrap();
    assert!(envs_root().join(&e.name).exists() && envs().len() == 1);
    // Con algo por recoger ahí, no se mueve nada.
    let r = get(&own).unwrap();
    save(Routine { finally: vec![step("Cerrar", "fallar", &[])], ..r.clone() }).unwrap();
    let left = finish(&start(&own, remote("develop")).unwrap());
    assert!(left.can_clean && set_envs_root(None).unwrap_err().contains("algo por recoger"));
    forget(&left.id).unwrap();
    save(r).unwrap();
    // Un sitio que no sirve se dice antes de soltar lo de ahora.
    let file = place("aparte-archivo");
    fs::write(file.join("Entornos de Maestro"), "mío").unwrap();
    assert!(set_envs_root(Some(&file)).unwrap_err().contains("no es una carpeta"));
    assert!(envs_root() == taken && envs_root().join(&e.name).exists());
    assert_eq!(fs::read_to_string(file.join("Entornos de Maestro")).unwrap(), "mío");
    set_envs_root(None).unwrap();
    assert!(same() && envs_root() == first && !taken.join(&e.name).exists() && !e.mirror.exists());
    assert_eq!(fs::read_dir(taken.join("git")).unwrap().count(), 2, "su almacén no se quedó");
    // Volver a una que Maestro ya usó también vale.
    set_envs_root(Some(&dir)).unwrap();
    assert_eq!(finish(&start(&own, remote("develop")).unwrap()).version.unwrap().label, "develop");
    set_envs_root(None).unwrap();

    // Un disco que ya usa otro Maestro: cada uno en su carpeta, y al irse la del otro sigue entera.
    let shared = place("aparte-disco");
    let theirs = shared.join("Entornos de Maestro");
    fs::create_dir_all(theirs.join("con-copias-1")).unwrap();
    fs::write(theirs.join(".maestro-de"), "otro equipo").unwrap();
    let env = r#"{"name":"con-copias-1","routine":"con-copias"}"#;
    fs::write(theirs.join("con-copias-1.json"), env).unwrap();
    set_envs_root(Some(&shared)).unwrap();
    assert!(envs_root() == shared.join("Entornos de Maestro 2") && envs().is_empty(), "{:?}", envs_root());
    assert_eq!(finish(&start(&own, remote("develop")).unwrap()).state, State::Done);
    set_envs_root(None).unwrap();
    assert!(!shared.join("Entornos de Maestro 2").exists() && theirs.join("con-copias-1").is_dir());
    assert_eq!(fs::read_to_string(theirs.join("con-copias-1.json")).unwrap(), env);
    // Unos ajustes copiados de aquel apuntan a su carpeta: no se usa.
    store::write("rutinas/memoria/entornos.txt", &theirs.to_string_lossy()).unwrap();
    assert_eq!(envs_root(), first);
    fs::remove_file(store::home().join("rutinas/memoria/entornos.txt")).unwrap();
    assert!(same());

    // Una marca que se cortó al escribirla no es de nadie, y la de este equipo no depende de cómo se llame ahora.
    let cut = place("aparte-cortada");
    fs::create_dir_all(cut.join("Entornos de Maestro")).unwrap();
    fs::write(cut.join("Entornos de Maestro/.maestro-de"), "").unwrap();
    set_envs_root(Some(&cut)).unwrap();
    assert_eq!(envs_root(), cut.join("Entornos de Maestro"));
    let who = fs::read_to_string(first.with_file_name("equipo.txt")).unwrap();
    assert_eq!(fs::read_to_string(cut.join("Entornos de Maestro/.maestro-de")).unwrap(), who);
    set_envs_root(None).unwrap();
    fs::write(first.with_file_name("equipo.txt"), "el de siempre").unwrap();
    let renamed = place("aparte-renombrado").join("Entornos de Maestro");
    fs::create_dir_all(&renamed).unwrap();
    fs::write(renamed.join(".maestro-de"), "el de siempre").unwrap();
    store::write("rutinas/memoria/entornos.txt", &renamed.to_string_lossy()).unwrap();
    assert_eq!(envs_root(), renamed);

    // Con el disco de las copias desconectado, lo que no las usa funciona, y lo demás dice qué falta.
    let gone = place("aparte-sin-disco").join("desconectado").join("Entornos de Maestro");
    store::write("rutinas/memoria/entornos.txt", &gone.to_string_lossy()).unwrap();
    assert_eq!(finish(&start(&id, Setup::default()).unwrap()).state, State::Done);
    let v = finish(&start(&own, remote("develop")).unwrap());
    let why = v.problem.unwrap_or_default();
    assert!(v.state == State::Failed && why.contains("conéctalo") && !gone.exists(), "{why}");
    fs::remove_dir_all(store::home()).unwrap();
}

#[test]
fn una_sola_ventana_ejecuta_y_la_carpeta_se_puede_cambiar() {
    in_another_process("routines::tests::aparte");
}

fn in_another_process(test: &'static str) {
    let args = HELPER.map(|a| if a.ends_with("ayudante") { test } else { a });
    let log = env::temp_dir().join(format!("maestro-abierto-{}.txt", test.replace(':', "")));
    let _ = fs::remove_file(&log);
    let mut cmd = Command::new(env::current_exe().unwrap());
    let out = cmd.args(args).env_remove("MAESTRO_HOME").env("MAESTRO_UI_LOG", &log).output().unwrap();
    let _ = fs::remove_file(&log);
    assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
}

#[test]
fn sigue_las_opciones_y_no_deja_nada() {
    let dir = place("opciones");
    let (notes, original) = (dir.join("notas.txt"), dir.join("cuaderno.db"));
    fs::write(&original, "mis apuntes").unwrap();
    let note =
        |label: &str, text: &str| step(label, "anotar", &[("ARCHIVO", &notes.to_string_lossy()), ("TEXTO", text)]);
    let only = |s: Step, control: &str| Step { when: vec![When { control: control.into(), is: "true".into() }], ..s };
    let file = Control {
        id: "cuaderno".into(),
        label: "Mi cuaderno".into(),
        kind: ControlKind::File,
        default: original.to_string_lossy().into(),
        ..Control::default()
    };
    let r = Routine {
        name: "Con opciones".into(),
        folder: Some(dir.clone()),
        controls: vec![switch("demo", true), switch("extra", false), file],
        steps: vec![
            Step {
                label: "Copiar el cuaderno".into(),
                kind: Kind::Copy,
                from: "{cuaderno}".into(),
                to: "{datos}/copia.db".into(),
                ..Step::default()
            },
            step("Cambiar la copia", "anotar", &[("ARCHIVO", "{datos}/copia.db"), ("TEXTO", "experimento")]),
            only(note("Con demo", "demo"), "demo"),
            only(note("Con extra", "extra"), "extra"),
            Step { optional: true, ..step("Algo prescindible", "fallar", &[]) },
            note("Siempre", "{ejecucion}"),
        ],
        finally: vec![note("Al final", "final")],
        ..Routine::default()
    };
    let id = save(r).unwrap();
    let run = start(&id, Setup::default()).unwrap();
    let v = finish(&run);
    assert_eq!((v.state, &v.problem), (State::Done, &None), "{v:#?}");
    assert_eq!(lines(&notes), ["demo", &run, "final"]);
    let state = |label: &str| v.steps.iter().find(|s| s.label == label).unwrap().state;
    assert_eq!((state("Con demo"), state("Con extra")), (Mark::Done, Mark::Skipped));
    assert_eq!(state("Algo prescindible"), Mark::Failed);
    assert!(v.notes.iter().any(|n| n.contains("prescindible") && n.contains("código 3")), "{:?}", v.notes);
    assert_eq!(v.chosen[..2], [("Opción demo".into(), "sí".into()), ("Opción extra".into(), "no".into())]);
    // El original sigue igual y de la copia no queda nada.
    assert_eq!(fs::read_to_string(&original).unwrap(), "mis apuntes");
    assert!(!envs_root().join("datos").join(&run).exists() && !v.can_clean);
    // Repetirla no suma ni arrastra nada de la anterior, y no cambia lo que tenías elegido: eso lo guarda la ventana.
    let setup = Setup { values: [("demo".to_string(), "false".to_string())].into(), ..Setup::default() };
    let again = start(&id, setup).unwrap();
    assert_eq!(finish(&again).state, State::Done);
    assert!(memory(&id).last.values.is_empty());
    assert_eq!(lines(&notes), ["demo", &run, "final", &again, "final"]);
    assert_eq!(history().iter().filter(|v| v.routine == id).count(), 2);
    clear_history(&id);
    assert_eq!(history().iter().filter(|v| v.routine == id).count(), 0);
}

#[test]
fn explica_el_fallo_y_aun_asi_recoge() {
    let dir = place("fallo");
    let notes = dir.join("notas.txt");
    let r = Routine {
        name: "Que falla".into(),
        folder: Some(dir.clone()),
        steps: vec![step("Romperse", "fallar", &[]), step("No llega", "esperar", &[])],
        finally: vec![step("Recoger", "anotar", &[("ARCHIVO", &notes.to_string_lossy()), ("TEXTO", "recogido")])],
        ..Routine::default()
    };
    let id = save(r.clone()).unwrap();
    let run = start(&id, Setup::default()).unwrap();
    let v = finish(&run);
    assert_eq!(v.state, State::Failed);
    assert!(v.problem.as_deref().unwrap().contains("«Romperse»: terminó con el código 3"), "{v:#?}");
    assert_eq!((v.steps[2].state, lines(&notes)), (Mark::Pending, vec!["recogido".to_string()]));
    let said = log(&run, 1);
    assert!(said.contains("algo iba bien") && said.contains("falta la pieza ñ"), "{said}");
    // Si falta un programa, se dice antes de empezar y no hay nada que recoger.
    let missing = Step { label: "x".into(), cmd: vec!["programa-que-no-existe".into()], ..Step::default() };
    let id = save(Routine { name: "Sin programa".into(), steps: vec![r.steps[1].clone(), missing], ..r }).unwrap();
    let v = finish(&start(&id, Setup::default()).unwrap());
    assert!(v.problem.as_deref().unwrap().contains("programa-que-no-existe"), "{v:#?}");
    assert_eq!(lines(&notes).len(), 1);
    assert!(log("../../x", 0).is_empty() && view("nada").is_none());
}

fn alive(pid: &str) -> bool {
    let sys = sysinfo::System::new_all().unwrap();
    sys.process(sysinfo::Pid::from_u32(pid.trim().parse().unwrap())).is_some_and(|p| p.name() != "")
}

#[test]
fn detener_cierra_solo_lo_suyo() {
    let dir = place("servicio");
    // El puerto preferido lo tiene otro: se respeta y se usa uno distinto.
    let other = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let busy = other.local_addr().unwrap().port();
    let (pid, notes) = (dir.join("pid"), dir.join("notas.txt"));
    let serve = Step {
        kind: Kind::Serve,
        ready: "http://127.0.0.1:{puerto.web}/".into(),
        ..step("Servidor", "servir", &[("PUERTO", "{puerto.web}"), ("ARCHIVO", &pid.to_string_lossy())])
    };
    let r = Routine {
        name: "Servicio".into(),
        folder: Some(dir.clone()),
        ports: [("web".to_string(), busy)].into(),
        steps: vec![serve],
        finally: vec![step("Recoger", "anotar", &[("ARCHIVO", &notes.to_string_lossy()), ("TEXTO", "{ejecucion}")])],
        ..Routine::default()
    };
    let id = save(r).unwrap();
    let run = start(&id, Setup::default()).unwrap();
    let v = until(&run, "en marcha", |v| v.state == State::Ready);
    let port = v.ports["web"];
    assert!(port != busy && v.notes[0].contains(&busy.to_string()), "{v:#?}");
    assert!(alive(&fs::read_to_string(&pid).unwrap()));
    // Sin repositorio comparten carpeta, así que no hay dos a la vez.
    assert!(start(&id, Setup::default()).unwrap_err().contains("ya está en marcha"));
    assert!(delete(&id).unwrap_err().contains("Detenla"));

    // Como si Maestro se hubiera cerrado de golpe: lo anotado basta para recoger después.
    let gone = "abc123";
    let base = store::home().join("rutinas/historial");
    fs::create_dir_all(base.join(gone)).unwrap();
    for f in ["ejecucion.json", "pendiente.json"] {
        let text = fs::read_to_string(base.join(&run).join(f)).unwrap();
        fs::write(base.join(gone).join(f), text.replace(&run, gone)).unwrap();
    }
    fs::create_dir_all(envs_root().join("datos").join(gone)).unwrap();
    let cut = history().into_iter().find(|v| v.id == gone).unwrap();
    assert_eq!((cut.state, cut.can_clean, cut.steps[1].state), (State::Interrupted, true, Mark::Stopped));

    stop(&run);
    let v = finish(&run);
    assert_eq!((v.state, v.problem, v.steps[1].state), (State::Stopped, None, Mark::Stopped));
    assert!(TcpListener::bind(("127.0.0.1", port)).is_ok(), "el servidor sigue vivo");
    thread::sleep(Duration::from_millis(200));
    assert!(!alive(&fs::read_to_string(&pid).unwrap()), "quedó un descendiente");
    assert!(std::net::TcpStream::connect(("127.0.0.1", busy)).is_ok(), "el de otro sigue en su sitio");

    clear_history(&id);
    clean(gone).unwrap();
    let cut = view(gone).unwrap();
    assert_eq!((cut.state, cut.can_clean), (State::Interrupted, false));
    assert!(!envs_root().join("datos").join(gone).exists());
    assert_eq!(lines(&notes), [run.as_str(), gone]);
}

#[test]
fn un_servicio_caido_se_nombra_y_uno_prescindible_no_estorba() {
    let dir = place("caidos");
    let pid = dir.join("pid");
    let serve = |s: Step| Step { kind: Kind::Serve, ..s };
    let web = Step {
        ready: "http://127.0.0.1:{puerto.web}/?clave={clave}".into(),
        ..serve(step("Servidor", "servir", &[("PUERTO", "{puerto.web}"), ("ARCHIVO", &pid.to_string_lossy())]))
    };
    let secret = Control { id: "clave".into(), label: "Clave".into(), kind: ControlKind::Secret, ..Control::default() };
    let r = Routine {
        name: "Caídos".into(),
        folder: Some(dir.clone()),
        ports: [("web".to_string(), 0)].into(),
        controls: vec![secret],
        steps: vec![Step { optional: true, ..serve(step("Avisos", "caer", &[])) }, web],
        ..Routine::default()
    };
    let id = save(r.clone()).unwrap();
    set_secret(&id, "clave", Some("clave-de-ana")).unwrap();
    let run = start(&id, Setup::default()).unwrap();
    let v = until(&run, "seguir sin él", |v| {
        v.state.over() || v.state == State::Ready && v.notes.iter().any(|n| n.contains("prescindible"))
    });
    assert_eq!((v.state, state(&v, "Avisos"), state(&v, "Servidor")), (State::Ready, Mark::Failed, Mark::Ready));
    // El enlace funciona, pero la clave no se ve ni se guarda.
    assert!(v.links[0].target.ends_with("?clave=•••"), "{v:#?}");
    stop(&run);
    let v = finish(&run);
    let kept = fs::read_to_string(store::home().join("rutinas/historial").join(&run).join("ejecucion.json")).unwrap();
    assert!(v.links.is_empty() && !kept.contains("clave-de-ana"), "{kept}");

    let steps = vec![serve(step("Base de datos", "caer", &[])), step("Migrar", "esperar", &[])];
    let id = save(Routine { name: "Sin base".into(), controls: vec![], steps, ..r }).unwrap();
    let v = finish(&start(&id, Setup::default()).unwrap());
    let why = v.problem.as_deref().unwrap();
    assert!(why.contains("«Base de datos» se cerró con el código 5") && !why.contains("Migrar"), "{why}");
    assert_eq!(why.matches("sin memoria").count(), 1, "{why}");
    assert_eq!((v.state, state(&v, "Migrar")), (State::Failed, Mark::Stopped));
}

#[test]
fn repite_lo_que_falla_y_espera_a_lo_que_va_lento() {
    let dir = place("lento");
    let file = |n: &str| dir.join(n).to_string_lossy().into_owned();
    let run = |s: Step, name: &str| {
        let ports = BTreeMap::from([("web".to_string(), 0)]);
        let id = save(Routine { name: name.into(), ports, steps: vec![s], ..Routine::default() }).unwrap();
        start(&id, Setup::default()).unwrap()
    };
    let late = |n: &str, more: &[(&str, &str)]| {
        let env: Vec<_> = [("ARCHIVO", n)].into_iter().chain(more.iter().copied()).collect();
        step("Paso", "a-la-tercera", &env)
    };
    let (a, b, c, d, e) = (file("a"), file("b"), file("c"), file("d"), file("e"));
    let done = run(Step { retries: 2, ..late(&a, &[]) }, "Insiste");
    let short = run(Step { retries: 1, ..late(&b, &[]) }, "No insiste bastante");
    let serve = Step { kind: Kind::Serve, retries: 2, ..late(&c, &[("PUERTO", "{puerto.web}")]) };
    let web = run(Step { ready: "http://127.0.0.1:{puerto.web}/".into(), ..serve }, "Web lenta");
    let silent = run(Step { kind: Kind::Serve, retries: 2, ..late(&d, &[("QUEDARSE", "sí")]) }, "Sin dirección");
    let slow = run(Step { limit: 1, ..step("Paso", "esperar", &[("X", &e)]) }, "Sin paciencia");

    let v = finish(&done);
    assert_eq!((v.state, lines(Path::new(&a)).len()), (State::Done, 3), "{v:#?}");
    assert!(v.notes.iter().any(|n| n.contains("lo repito (2 de 2)") && n.contains("no dio tiempo")), "{:?}", v.notes);
    let v = finish(&short);
    assert_eq!((v.state, lines(Path::new(&b)).len()), (State::Failed, 2), "{v:#?}");
    let v = finish(&slow);
    assert!(v.problem.as_ref().is_some_and(|p| p.contains("minutos de paciencia")), "{v:#?}");
    until(&web, "responder", |v| v.state == State::Ready);
    until(&silent, "abrirse a la tercera", |_| lines(Path::new(&d)).len() == 3);
    let v = view(&silent).unwrap();
    assert!(!v.state.over() && v.notes.iter().any(|n| n.contains("lo abro otra vez (2 de 2)")), "{v:#?}");
    for r in [&web, &silent] {
        stop(r);
        assert_eq!(finish(r).state, State::Stopped);
    }
}

#[test]
fn lo_que_no_se_pudo_recoger_se_corrige_o_se_descarta() {
    let dir = place("pendientes");
    let notes = dir.join("notas.txt");
    let note = |label: &str| step(label, "anotar", &[("ARCHIVO", &notes.to_string_lossy()), ("TEXTO", label)]);
    let r = Routine {
        name: "Pendiente".into(),
        steps: vec![note("Hacer")],
        finally: vec![note("Primero"), step("Cerrar", "fallar", &[("CON", "{azar.clave}")])],
        ..Routine::default()
    };
    let id = save(r.clone()).unwrap();
    let data = |run: &str| envs_root().join("datos").join(run);
    let a = start(&id, Setup::default()).unwrap();
    let v = finish(&a);
    assert!(v.can_clean && data(&a).exists() && v.notes.iter().any(|n| n.contains("«Cerrar»")), "{v:#?}");
    // La siguiente avisa, pero no vuelve a intentar sola lo que ya falló.
    let b = start(&id, Setup::default()).unwrap();
    let v = finish(&b);
    assert!(v.notes.iter().any(|n| n.contains("una ejecución anterior")), "{:?}", v.notes);
    assert_eq!(lines(&notes), ["Hacer", "Primero", "Hacer", "Primero"]);
    let c = start(&id, Setup::default()).unwrap();
    finish(&c);
    // Al reintentar no se repite lo que salió bien, y vale lo corregido desde entonces.
    assert!(clean(&a).unwrap_err().contains("«Cerrar»"));
    assert_eq!(lines(&notes).len(), 6);
    assert!(delete(&id).unwrap_err().contains("descarta"));
    save(Routine { id: id.clone(), finally: vec![note("Corregido"), note("Primero")], ..r }).unwrap();
    clean(&a).unwrap();
    assert!(!view(&a).unwrap().can_clean && !data(&a).exists());
    assert_eq!(lines(&notes)[6..], ["Corregido"]);
    // Descartar olvida la ejecución y su carpeta, sin ejecutar nada.
    forget(&b).unwrap();
    assert!(view(&b).is_none() && !data(&b).exists() && forget("../x").is_err());
    // También si su carpeta no se deja borrar. Dice cuál es y no impide eliminar la rutina.
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let busy = fs::File::options()
            .create(true)
            .truncate(true)
            .write(true)
            .share_mode(0)
            .open(data(&c).join("abierto"))
            .unwrap();
        assert!(forget(&c).unwrap_err().contains(&c) && view(&c).is_none());
        drop(busy);
    }
    #[cfg(unix)]
    forget(&c).unwrap();
    assert_eq!(lines(&notes).len(), 7);
    delete(&id).unwrap();
    assert!(view(&a).is_none(), "otra con el mismo nombre heredaría su historial");
}

// --- Con Git ---

fn git(dir: &Path, args: &[&str]) -> String {
    // Sin `--no-optional-locks`, un simple `status` de la prueba ya cambiaría el índice que vigila.
    let who = ["--no-optional-locks", "-c", "user.name=Ana", "-c", "user.email=ana@example.com"];
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(who)
        .args(["-c", "core.autocrlf=false"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap().trim().into()
}

fn commit(dir: &Path, file: &str, text: &str, subject: &str) -> String {
    fs::write(dir.join(file), text).unwrap();
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-qm", subject]);
    git(dir, &["rev-parse", "HEAD"])
}

/// Un remoto con `develop`, `feat/x` y el Pull Request 7 de una copia ajena, y tu repositorio.
fn project(name: &str) -> (PathBuf, PathBuf) {
    let dir = place(name);
    let (origin, repo) = (dir.join("origin.git"), dir.join("app"));
    git(&dir, &["init", "-q", "--bare", "-b", "develop", "origin.git"]);
    git(&dir, &["clone", "-q", "origin.git", "app"]);
    git(&repo, &["checkout", "-qb", "develop"]);
    commit(&repo, "deps.lock", "uno", "Dependencias");
    commit(&repo, "version.txt", "develop", "Primera versión");
    git(&repo, &["push", "-q", "origin", "develop"]);
    git(&repo, &["checkout", "-qb", "feat/x"]);
    commit(&repo, "version.txt", "feat/x", "Prueba X");
    git(&repo, &["push", "-q", "origin", "feat/x"]);
    git(&repo, &["checkout", "-q", "--detach"]);
    commit(&repo, "deps.lock", "de fuera", "Cambio ajeno");
    git(&repo, &["push", "-q", "origin", "HEAD:refs/pull/7/head"]);
    git(&repo, &["checkout", "-q", "develop"]);
    git(&repo, &["remote", "set-head", "origin", "develop"]);
    (origin, repo)
}

/// Sin ese programa no se puede comprobar. En la integración continua tiene que estar: allí es un fallo.
fn absent(program: &str) {
    assert!(env::var_os("CI").is_none(), "falta {program}");
    eprintln!("Sin comprobar: falta {program}.");
}

/// Todo lo que un repositorio tuyo no debería ver cambiar.
fn fingerprint(repo: &Path) -> String {
    let ask = |args: &[&str]| git(repo, args);
    [
        ask(&["for-each-ref"]),
        ask(&["status", "--porcelain=v2", "--branch"]),
        ask(&["worktree", "list", "--porcelain"]),
        ask(&["stash", "list"]),
        ask(&["config", "--local", "--list"]),
        format!("{:?}", fs::metadata(repo.join(".git/index")).unwrap().modified().unwrap()),
    ]
    .join("\n--\n")
}

fn routine(name: &str, repo: &Path, notes: &Path) -> Routine {
    let install = Step {
        inputs: vec!["deps.lock".into()],
        outputs: vec!["instalado".into()],
        ..step("Instalar", "anotar", &[("ARCHIVO", "{carpeta}/instalado"), ("TEXTO", "deps")])
    };
    let show = Step {
        kind: Kind::Copy,
        label: "Mirar".into(),
        from: "version.txt".into(),
        to: "{datos}/v.txt".into(),
        ..Step::default()
    };
    let note = step("Anotar", "anotar", &[("ARCHIVO", &notes.to_string_lossy()), ("TEXTO", "{rama}")]);
    Routine { name: name.into(), repo: Some(repo.into()), steps: vec![install, show, note], ..Routine::default() }
}

fn remote(name: &str) -> Setup {
    Setup { source: Some(Source::Remote { name: name.into() }), ..Setup::default() }
}

fn state(v: &RunView, label: &str) -> Mark {
    v.steps.iter().find(|s| s.label == label).unwrap().state
}

#[test]
fn cada_version_en_su_copia_sin_tocar_tu_repositorio() {
    let (_, repo) = project("versiones");
    // Tu trabajo: una rama abierta en otro worktree, con cambios sin confirmar, y un stash.
    let tree = repo.with_file_name("otra-sesion");
    git(&repo, &["worktree", "add", "-q", "-b", "mia", &tree.to_string_lossy(), "develop"]);
    let ahead = commit(&tree, "version.txt", "mia", "Sin publicar");
    fs::write(tree.join("version.txt"), "mia, a medias").unwrap();
    fs::write(tree.join("nuevo.txt"), "sin añadir").unwrap();
    fs::write(repo.join("version.txt"), "guardado").unwrap();
    git(&repo, &["stash", "-q"]);
    let before = (fingerprint(&repo), git(&tree, &["status", "--porcelain=v2"]));

    let o = overview(&repo).unwrap();
    assert_eq!((o.main.as_deref(), o.stashes, o.changes, o.pending), (Some("develop"), 1, 0, None));
    let branch = |o: &Overview, n: &str| o.branches.iter().find(|b| b.name == n).unwrap().clone();
    let mine = branch(&o, "mia");
    assert_eq!(fs::canonicalize(mine.worktree.unwrap()).unwrap(), fs::canonicalize(&tree).unwrap());
    assert!(mine.remote.is_none() && branch(&o, "develop").current && branch(&o, "feat/x").remote.is_some());
    assert_eq!(changes(&repo, "mia").unwrap(), 2);

    let notes = repo.with_file_name("notas.txt");
    let id = save(routine("Versiones", &repo, &notes)).unwrap();
    let v = finish(&start(&id, remote("develop")).unwrap());
    assert_eq!((v.state, state(&v, "Instalar")), (State::Done, Mark::Done), "{v:#?}");
    assert_eq!(v.version.as_ref().unwrap().sha, git(&repo, &["rev-parse", "origin/develop"]));
    // Otra rama con las mismas dependencias: misma copia, sin volver a instalar.
    let v = finish(&start(&id, remote("feat/x")).unwrap());
    assert_eq!((v.state, state(&v, "Instalar")), (State::Done, Mark::Skipped), "{v:#?}");
    assert_eq!(envs().iter().filter(|e| e.routine == id).count(), 1);
    // La rama ocupada, tal como está ahora mismo en la otra sesión.
    let dirty = Setup { source: Some(Source::Local { name: "mia".into(), dirty: true }), ..Setup::default() };
    let v = finish(&start(&id, dirty).unwrap());
    let version = v.version.as_ref().unwrap();
    assert_eq!((v.state, version.changes, version.kind.as_str()), (State::Done, 2, "Local"), "{v:#?}");
    let env = envs().into_iter().find(|e| e.routine == id).unwrap();
    let at = |f: &str| fs::read_to_string(envs_root().join(&env.name).join(f)).unwrap();
    assert_eq!((at("version.txt"), at("nuevo.txt")), ("mia, a medias".into(), "sin añadir".into()));
    // Y sin los cambios, solo lo confirmado, avisando de lo que queda fuera.
    let clean = Setup { source: Some(Source::Local { name: "mia".into(), dirty: false }), ..Setup::default() };
    let v = finish(&start(&id, clean).unwrap());
    assert_eq!(v.version.as_ref().unwrap().sha, ahead);
    assert!(v.notes.iter().any(|n| n.contains("2 archivos sin confirmar")), "{:?}", v.notes);
    assert_eq!(at("version.txt"), "mia");
    assert!(!envs_root().join(&env.name).join("nuevo.txt").exists(), "quedó algo de la versión anterior");
    let v = finish(
        &start(&id, Setup { source: Some(Source::Commit { sha: ahead[..8].into() }), ..Setup::default() }).unwrap(),
    );
    assert_eq!((v.state, v.version.unwrap().external), (State::Done, false));
    assert_eq!(lines(&notes), ["develop", "feat/x", "mia", "mia", &ahead[..7]]);

    assert_eq!(before, (fingerprint(&repo), git(&tree, &["status", "--porcelain=v2"])));
    // Sin elegir ninguna es la de siempre, no la última que se probó.
    let v = finish(&start(&id, Setup::default()).unwrap());
    assert_eq!(v.version.unwrap().sha, git(&repo, &["rev-parse", "origin/develop"]));
    let gone = finish(&start(&id, remote("no-existe")).unwrap());
    assert!(gone.problem.unwrap().contains("«no-existe» ya no existe"));
    drop_env(&env.name).unwrap();
    assert!(!envs_root().join(&env.name).exists());
}

#[test]
fn una_copia_a_medias_se_recupera_sin_salirse_de_ella() {
    let (_, repo) = project("a-medias");
    git(&repo, &["checkout", "-qb", "feat/y"]);
    fs::create_dir_all(repo.join("extra")).unwrap();
    commit(&repo, "extra/version.txt", "de la rama", "Carpeta nueva");
    git(&repo, &["push", "-q", "origin", "feat/y"]);
    git(&repo, &["checkout", "-q", "develop"]);
    let notes = repo.with_file_name("notas.txt");
    let id = save(routine("A medias", &repo, &notes)).unwrap();
    assert_eq!(finish(&start(&id, remote("develop")).unwrap()).state, State::Done);
    let env = envs().into_iter().find(|e| e.routine == id).unwrap();
    let copy = envs_root().join(&env.name);

    // Git se cortó a mitad y dejó sus bloqueos: en la copia y en el almacén.
    let data = PathBuf::from(git(&copy, &["rev-parse", "--absolute-git-dir"]));
    fs::write(data.join("index.lock"), "").unwrap();
    fs::write(env.mirror.join("packed-refs.lock"), "").unwrap();
    fs::write(env.mirror.join("config.lock"), "").unwrap();
    // Y algo que se ejecutó dejó un enlace a una carpeta tuya donde la otra rama tiene la suya.
    let mine = place("a-medias-mia");
    fs::write(mine.join("version.txt"), "mía").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&mine, copy.join("extra")).unwrap();
    #[cfg(windows)]
    {
        let args = [Path::new("/c"), Path::new("mklink"), Path::new("/J"), &copy.join("extra"), &mine];
        assert!(Command::new("cmd").args(args).output().unwrap().status.success());
    }
    assert!(copy.join("extra/version.txt").is_file());

    let v = finish(&start(&id, remote("feat/y")).unwrap());
    assert_eq!((v.state, state(&v, "Instalar")), (State::Done, Mark::Skipped), "{v:#?}");
    assert_eq!(fs::read_to_string(copy.join("extra/version.txt")).unwrap(), "de la rama");
    assert_eq!(fs::read_to_string(mine.join("version.txt")).unwrap(), "mía");

    // Se cortó mientras Git creaba la copia, y después alguien la borró o no.
    for gone in [false, true] {
        fs::write(data.join("locked"), "initializing").unwrap();
        if gone {
            fs::remove_dir_all(&copy).unwrap();
        }
        let v = finish(&start(&id, remote("feat/y")).unwrap());
        assert_eq!((v.state, state(&v, "Instalar")), (State::Done, Mark::Done), "{v:#?}");
        assert!(!data.join("locked").exists() && copy.join("extra/version.txt").is_file());
    }

    // Detener también vale mientras se espera a que otra ventana suelte el proyecto.
    let turn = fs::File::options().write(true).open(env.mirror.with_extension("turno")).unwrap();
    turn.lock().unwrap();
    let run = start(&id, remote("develop")).unwrap();
    until(&run, "esperar su turno", |v| v.steps[1].state == Mark::Running);
    stop(&run);
    assert_eq!(finish(&run).state, State::Stopped);
    drop(turn);
    // Sin ninguna copia no queda nada del proyecto en el almacén, salvo que otra prueba esté en marcha.
    drop_env(&env.name).unwrap();
    assert!(!copy.exists() && env.mirror.parent().unwrap().is_dir());
    // Y si borrarlo se cortó a mitad, se rehace.
    let _ = fs::remove_file(env.mirror.join("HEAD"));
    fs::create_dir_all(env.mirror.join("objects/ab")).unwrap();
    fs::write(env.mirror.join("objects/ab/resto"), "").unwrap();
    let v = finish(&start(&id, remote("develop")).unwrap());
    assert_eq!(v.state, State::Done, "{v:#?}");
}

#[test]
fn dos_versiones_a_la_vez_y_solo_se_reinstala_si_cambia_algo() {
    let (origin, repo) = project("a-la-vez");
    let notes = repo.with_file_name("notas.txt");
    let mut r = routine("A la vez", &repo, &notes);
    r.steps.push(Step { kind: Kind::Serve, ..step("Quedarse", "esperar", &[]) });
    let id = save(r).unwrap();
    let (a, b) = (start(&id, remote("develop")).unwrap(), start(&id, remote("feat/x")).unwrap());
    let ready = |run: &str| until(run, "en marcha", |v| v.state == State::Ready || v.state.over());
    let (va, vb) = (ready(&a), ready(&b));
    assert_eq!((va.state, vb.state), (State::Ready, State::Ready), "{va:#?}{vb:#?}");
    let used: Vec<Env> = envs().into_iter().filter(|e| e.routine == id && e.busy).collect();
    assert_eq!(used.len(), 2);
    assert!(drop_env(&used[0].name).unwrap_err().contains("en uso"));
    stop(&a);
    assert_eq!(finish(&a).state, State::Stopped);
    assert_eq!(view(&b).unwrap().state, State::Ready, "detener una no detiene la otra");
    stop(&b);
    finish(&b);
    // Alguien publica un cambio de dependencias: la siguiente ejecución lo trae y reinstala desde cero.
    let other = repo.with_file_name("otra-persona");
    git(repo.parent().unwrap(), &["clone", "-q", &origin.to_string_lossy(), "otra-persona"]);
    let sha = commit(&other, "deps.lock", "dos", "Sube dependencias");
    git(&other, &["push", "-q", "origin", "develop"]);
    // Pegar un commit recién publicado: se consulta antes de darlo por desconocido o por ajeno.
    let pasted = Setup { source: Some(Source::Commit { sha: sha[..9].into() }), ..Setup::default() };
    let run = start(&id, pasted).unwrap();
    let v = ready(&run);
    assert_eq!((state(&v, "Instalar"), v.version.unwrap().external), (Mark::Done, false));
    stop(&run);
    finish(&run);
    let run = start(&id, remote("develop")).unwrap();
    let v = ready(&run);
    assert_eq!((v.version.as_ref().unwrap().sha.as_str(), state(&v, "Instalar")), (sha.as_str(), Mark::Skipped));
    let env = envs().into_iter().find(|e| e.routine == id && e.busy).unwrap();
    assert_eq!(lines(&envs_root().join(&env.name).join("instalado")), ["deps"]);
    refresh(&repo).unwrap();
    let o = overview(&repo).unwrap();
    let b = o.branches.iter().find(|b| b.name == "develop").unwrap();
    assert_eq!((b.ahead, b.behind, o.fetched.is_some()), (0, 1, true));
    stop(&run);
    finish(&run);
    // Cambiar los pasos de orden no obliga a instalar otra vez.
    let mut r = get(&id).unwrap();
    r.steps.swap(0, 1);
    save(r).unwrap();
    let run = start(&id, remote("develop")).unwrap();
    assert_eq!(state(&ready(&run), "Instalar"), Mark::Skipped);
    stop(&run);
    finish(&run);
}

#[test]
fn el_codigo_de_fuera_pide_permiso_y_no_recibe_tus_datos() {
    let (origin, repo) = project("de-fuera");
    let notes = repo.with_file_name("notas.txt");
    let book = repo.with_file_name("cuaderno.db");
    fs::write(&book, "privado").unwrap();
    let mut r = routine("De fuera", &repo, &notes);
    r.controls = vec![
        Control { id: "clave".into(), label: "Clave".into(), kind: ControlKind::Secret, ..Control::default() },
        Control {
            id: "cuaderno".into(),
            label: "Mi cuaderno".into(),
            kind: ControlKind::File,
            default: book.to_string_lossy().into(),
            personal: true,
            ..Control::default()
        },
        // No está marcada, pero acaba siendo la contraseña de la base.
        control("pase", ControlKind::Text, "inventado-5"),
    ];
    r.steps.push(step("Entorno", "entorno", &[("CLAVE", "{clave}"), ("PGPASSWORD", "{pase}")]));
    r.steps.push(Step {
        label: "Traer el cuaderno".into(),
        kind: Kind::Copy,
        from: "{cuaderno}".into(),
        to: "{datos}/cuaderno.db".into(),
        ..Step::default()
    });
    let id = save(r).unwrap();
    assert!(finish(&start(&id, remote("develop")).unwrap()).problem.unwrap().contains("Falta elegir «Clave»"));
    set_secret(&id, "clave", Some("secreto-de-ana")).unwrap();
    assert_eq!(secrets(&id), ["clave"]);
    // SAFETY: solo esta prueba usa esta variable.
    unsafe { env::set_var("TOKEN_DE_ANA", "ghp_inventado") };

    // En una rama del proyecto, la clave llega al programa pero no se escribe en ningún sitio.
    let run = start(&id, remote("develop")).unwrap();
    let v = finish(&run);
    let said = log(&run, 5);
    assert_eq!((v.state, state(&v, "Traer el cuaderno")), (State::Done, Mark::Done), "{v:#?}");
    assert!(said.contains("clave=••• token=ghp_inventado") && said.contains("cuaderno.db"), "{said}");
    assert!(said.contains("pase=inventado-5inventado-5"), "{said}");
    let folder = store::home().join("rutinas/historial").join(&run);
    let all: String = fs::read_dir(folder).unwrap().map(|f| fs::read_to_string(f.unwrap().path()).unwrap()).collect();
    assert!(
        !all.contains("secreto-de-ana")
            && !fs::read_to_string(store::home().join(file(&id))).unwrap().contains("ana\"")
    );

    let pull = || Setup { source: Some(Source::Pull { number: 7 }), ..Setup::default() };
    let run = start(&id, pull()).unwrap();
    let v = until(&run, "preguntar", |v| v.state == State::Asking);
    let version = v.version.as_ref().unwrap();
    assert!(version.external && version.sha == git(&origin, &["rev-parse", "refs/pull/7/head"]), "{v:#?}");
    assert!(
        v.question.is_some() && v.notes.iter().any(|n| n.contains("«Clave», «Mi cuaderno», «Opción pase»")),
        "{v:#?}"
    );
    let count = lines(&notes).len();
    answer(&run, false);
    let v = finish(&run);
    assert_eq!((v.state, lines(&notes).len(), memory(&id).trusted.len()), (State::Stopped, count, 0));

    let run = start(&id, pull()).unwrap();
    until(&run, "preguntar", |v| v.state == State::Asking);
    answer(&run, true);
    let v = finish(&run);
    assert_eq!((v.state, state(&v, "Traer el cuaderno")), (State::Done, Mark::Skipped), "{v:#?}");
    // Lo suyo queda en otra copia: ni hereda lo que instalaste ni te deja lo que él instaló.
    let mut kinds: Vec<bool> = envs().into_iter().filter(|e| e.routine == id).map(|e| e.external).collect();
    kinds.sort();
    assert_eq!((kinds, state(&v, "Instalar")), (vec![false, true], Mark::Done));
    let said = log(&run, 5);
    assert!(said.contains("\nclave= token= cuaderno=\npase=\n"), "{said}");
    // Con el mismo commit elegido por su número tampoco se cuela: no está en ninguna rama tuya.
    remember(&id, |m| m.trusted.clear()).unwrap();
    let sha = git(&origin, &["rev-parse", "refs/pull/7/head"]);
    let run = start(&id, Setup { source: Some(Source::Commit { sha }), ..Setup::default() }).unwrap();
    until(&run, "preguntar por el commit", |v| v.state == State::Asking);
    answer(&run, true);
    assert_eq!(finish(&run).state, State::Done);
    assert!(log(&run, 5).contains("\nclave= token= cuaderno=\npase=\n"));
    // El permiso vale para ese commit exacto, y solo para ese.
    assert_eq!(finish(&start(&id, pull()).unwrap()).state, State::Done);
    let other = repo.with_file_name("ajeno");
    git(repo.parent().unwrap(), &["clone", "-q", &origin.to_string_lossy(), "ajeno"]);
    commit(&other, "deps.lock", "otra cosa", "Cambio posterior");
    git(&other, &["push", "-qf", "origin", "HEAD:refs/pull/7/head"]);
    let run = start(&id, pull()).unwrap();
    until(&run, "preguntar otra vez", |v| v.state == State::Asking);
    stop(&run);
    assert_eq!(finish(&run).state, State::Stopped);
    assert_eq!(fs::read_to_string(&book).unwrap(), "privado");
}

#[test]
fn la_copia_con_algo_por_recoger_no_cambia_de_version() {
    let (_, repo) = project("pendiente-en-copia");
    let report = repo.with_file_name("informe.txt");
    let close = Step {
        kind: Kind::Copy,
        label: "Guardar el informe".into(),
        from: "version.txt".into(),
        to: report.to_string_lossy().into(),
        ..Step::default()
    };
    let r = Routine { finally: vec![close], ..routine("Con cierre", &repo, &repo.with_file_name("notas.txt")) };
    let id = save(r).unwrap();
    let go = |branch: &str| finish(&start(&id, remote(branch)).unwrap());
    let mine = || envs().into_iter().filter(|e| e.routine == id).collect::<Vec<_>>();
    // El último paso no puede hacerse todavía: el sitio está ocupado.
    let leave = || {
        fs::write(&report, "ocupado").unwrap();
        let v = go("develop");
        assert!(v.can_clean && v.state == State::Unfinished, "{v:#?}");
        fs::remove_file(&report).unwrap();
        v
    };
    let a = leave();
    let kept = mine().pop().unwrap();
    assert!(kept.held && !kept.busy && kept.sha == a.version.as_ref().unwrap().sha);

    // Ni otra rama, ni la misma, ni la limpieza de las que sobran, ni borrarla a mano.
    for branch in ["feat/x", "develop", "feat/x"] {
        assert_eq!(go(branch).state, State::Done);
        fs::remove_file(&report).unwrap();
    }
    assert_eq!(mine().iter().find(|e| e.name == kept.name).unwrap().sha, kept.sha);
    assert!(mine().len() == 2, "{:#?}", mine());
    assert!(drop_env(&kept.name).unwrap_err().contains("por recoger"));
    clean(&a.id).unwrap();
    assert_eq!(lines(&report), ["develop"]);
    assert!(mine().iter().all(|e| !e.held));
    fs::remove_file(&report).unwrap();

    // Se cortó de golpe: no queda nada en memoria, solo lo anotado. Se recoge en su versión antes de preparar otra.
    let crash = |v: &RunView| {
        let past = store::home().join("rutinas/historial").join(&v.id);
        for (file, from, to) in [
            ("pendiente.json", "\"tried\":true", "\"tried\":false"),
            ("ejecucion.json", "\"state\":\"unfinished\",\"started\"", "\"state\":\"running\",\"started\""),
        ] {
            let text = fs::read_to_string(past.join(file)).unwrap();
            assert!(text.contains(from), "{text}");
            fs::write(past.join(file), text.replacen(from, to, 1)).unwrap();
        }
    };
    let b = leave();
    crash(&b);
    assert_eq!(view(&b.id).unwrap().state, State::Interrupted);
    assert!(mine().iter().any(|e| e.held));
    // La siguiente recoge aquella, y al terminar encuentra el sitio ocupado por su informe.
    let c = go("feat/x");
    assert_eq!((lines(&report), view(&b.id).unwrap().can_clean, c.can_clean), (vec!["develop".into()], false, true));
    fs::remove_file(&report).unwrap();

    // Si algo de fuera cambió la copia, no se hacen ahí los pasos de otra versión. Descartarla la suelta.
    let held = mine().into_iter().find(|e| e.held).unwrap();
    super::envs::save(&Env { sha: b.version.unwrap().sha, ..held.clone() }).unwrap();
    assert!(clean(&c.id).unwrap_err().contains("otra versión") && !report.exists());
    forget(&c.id).unwrap();
    assert!(mine().iter().all(|e| !e.held));
    drop_env(&held.name).unwrap();
}

#[test]
fn un_secreto_corto_no_se_lee_en_ningun_sitio() {
    let dir = place("secretos-cortos");
    let secret =
        |id: &str| Control { id: id.into(), label: "Clave".into(), kind: ControlKind::Secret, ..Control::default() };
    let mut r = Routine {
        name: "Secretos cortos".into(),
        folder: Some(dir.clone()),
        controls: vec![secret("clave")],
        steps: vec![
            step("Decir", "entorno", &[("CLAVE", "{clave}")]),
            Step {
                dir: "{clave}".into(),
                cmd: [&step("", "", &[]).cmd[..], &["{clave}".into()]].concat(),
                retries: 1,
                optional: true,
                ..step("Fallar", "fallar", &[])
            },
            Step {
                kind: Kind::Copy,
                label: "Copiar".into(),
                from: "{clave}/nada".into(),
                to: "{datos}/x".into(),
                ..Step::default()
            },
        ],
        finally: vec![step("Cerrar", "fallar", &[("X", "{clave}")])],
        ..Routine::default()
    };
    // El nombre de la carpeta es el secreto, para que aparezca también donde se dice dónde se trabaja.
    fs::create_dir(dir.join("z9v")).unwrap();
    let id = save(r.clone()).unwrap();
    set_secret(&id, "clave", Some("z9v")).unwrap();
    let v = finish(&start(&id, Setup::default()).unwrap());
    assert_eq!((v.state, v.can_clean), (State::Failed, true), "{v:#?}");
    assert!(v.problem.as_ref().unwrap().contains("•••"), "{v:#?}");
    let past = store::home().join("rutinas/historial").join(&v.id);
    let files: Vec<PathBuf> = fs::read_dir(past).unwrap().map(|e| e.unwrap().path()).collect();
    assert!(files.len() >= 5, "{files:?}");
    for f in files {
        assert!(!fs::read_to_string(&f).unwrap().contains("z9v"), "{}", f.display());
    }
    assert!(log(&v.id, 1).contains("clave=•••"));
    forget(&v.id).unwrap();

    // Uno que es parte de «Detenida.» no impide detenerla, y una opción que vale lo mismo sigue llegando.
    let same = Control { id: "letra".into(), label: "Letra".into(), kind: ControlKind::Text, ..Control::default() };
    r.controls.push(Control { default: "e".into(), ..same });
    r.steps = vec![step("Esperar", "esperar", &[("X", "{clave}")])];
    r.finally = vec![Step {
        when: vec![When { control: "letra".into(), is: "e".into() }],
        ..step("Anotar", "anotar", &[("ARCHIVO", &dir.join("fin.txt").to_string_lossy()), ("TEXTO", "{letra}")])
    }];
    let id = save(r).unwrap();
    set_secret(&id, "clave", Some("e")).unwrap();
    let run = start(&id, Setup::default()).unwrap();
    until(&run, "esperar", |v| v.steps[1].state == Mark::Running);
    stop(&run);
    let v = finish(&run);
    assert_eq!((v.state, v.steps[1].state, v.can_clean), (State::Stopped, Mark::Stopped, false), "{v:#?}");
    assert_eq!(lines(&dir.join("fin.txt")), ["e"]);
}

#[test]
fn un_paso_se_repite_si_cambia_algo_de_lo_que_usa() {
    let (_, repo) = project("huella");
    git(&repo, &["checkout", "-qb", "feat/y"]);
    commit(&repo, "version.txt", "feat/y", "Prueba Y");
    git(&repo, &["push", "-q", "origin", "feat/y"]);
    git(&repo, &["checkout", "-q", "develop"]);
    let mut r = routine("Huella", &repo, &repo.with_file_name("notas.txt"));
    r.controls = vec![switch("demo", false)];
    let cached = |label: &str, file: &str, text: &str| Step {
        inputs: vec!["deps.lock".into()],
        outputs: vec![file.into()],
        ..step(label, "anotar", &[("ARCHIVO", &format!("{{carpeta}}/{file}")), ("TEXTO", text)])
    };
    let mut loose = cached("Variable", "variable", "x");
    // Un script no lleva marcadores: lee lo mismo de sus variables.
    loose.cmd.push("MAESTRO_DEMO".into());
    r.steps = vec![
        cached("Rama", "rama", "{rama}"),
        cached("Commit", "commit", "{commit}"),
        cached("Fijo", "fijo", "x"),
        cached("Opción", "opcion", "{demo}"),
        loose,
        cached("Momento", "momento", "{ejecucion}"),
    ];
    let id = save(r).unwrap();
    let go = |branch: &str, demo: &str| {
        let values = [("demo".to_string(), demo.to_string())].into();
        let v = finish(&start(&id, Setup { values, ..remote(branch) }).unwrap());
        assert_eq!(v.state, State::Done, "{v:#?}");
        let sha = v.version.as_ref().unwrap().sha.clone();
        let env = envs().into_iter().find(|e| e.routine == id && e.sha == sha).unwrap();
        let at = envs_root().join(&env.name);
        // Lo que hay es siempre de esta versión.
        let found = [lines(&at.join("rama")), lines(&at.join("commit")), lines(&at.join("opcion"))].concat();
        assert_eq!(found, [branch.to_string(), sha, demo.to_string()]);
        ["Rama", "Commit", "Fijo", "Opción", "Variable", "Momento"].map(|s| state(&v, s))
    };
    use Mark::{Done, Skipped};
    go("develop", "false");
    // Lo que cambia en cada ejecución nunca se da por hecho.
    assert_eq!(go("develop", "false"), [Skipped, Skipped, Skipped, Skipped, Skipped, Done]);
    go("feat/x", "false");
    // La tercera aprovecha la copia de la primera: solo se repite lo que nombra la versión.
    assert_eq!(go("feat/y", "false"), [Done, Done, Skipped, Skipped, Skipped, Done]);
    assert_eq!(envs().iter().filter(|e| e.routine == id).count(), 2);
    assert_eq!(go("feat/y", "true"), [Skipped, Skipped, Skipped, Done, Done, Done]);
}

#[test]
fn un_servicio_nunca_se_da_por_hecho() {
    let (_, repo) = project("servicio-con-restos");
    let mut r = routine("Con restos", &repo, &repo.with_file_name("notas.txt"));
    // Era un paso de ejecutar y pasó a ser un servicio: conserva los campos de antes.
    r.steps.truncate(1);
    let (inputs, outputs) = (r.steps[0].inputs.clone(), r.steps[0].outputs.clone());
    r.steps.push(Step { kind: Kind::Serve, inputs, outputs, ..step("Servidor", "esperar", &[]) });
    let id = save(r).unwrap();
    for (n, install) in [Mark::Done, Mark::Skipped].into_iter().enumerate() {
        let run = start(&id, remote("develop")).unwrap();
        let v = until(&run, "en marcha", |v| v.state == State::Ready || v.state.over());
        assert_eq!((v.state, state(&v, "Instalar")), (State::Ready, install), "vuelta {n}: {v:#?}");
        assert_eq!(state(&v, "Servidor"), Mark::Ready);
        stop(&run);
        finish(&run);
    }
    // Al compartirla no viajan.
    let shared = parse(&export(&id, true, &[]).unwrap().text).unwrap();
    assert!(shared.steps[1].inputs.is_empty() && !shared.steps[0].inputs.is_empty());
}

#[test]
fn un_servicio_que_se_despide_antes_de_tiempo_no_vale() {
    let dir = place("despedida");
    let mark = dir.join("resultado.txt");
    let serve = Step { kind: Kind::Serve, ..step("Servicio", "durar", &[("MS", "1900")]) };
    let after = step("Depende de él", "anotar", &[("ARCHIVO", &mark.to_string_lossy()), ("TEXTO", "hecho")]);
    let r = Routine {
        name: "Despedida".into(),
        steps: vec![serve.clone(), step("Espera", "durar", &[("MS", "20000")]), after.clone()],
        ..Routine::default()
    };
    let id = save(r.clone()).unwrap();
    // Otro servicio que tarda en estar listo tampoco lo disimula.
    let ready = Step { kind: Kind::Serve, ready: "127.0.0.1:1".into(), ..step("Otro", "esperar", &[]) };
    let two =
        save(Routine { name: "Dos".into(), steps: vec![serve.clone(), ready, after.clone()], ..r.clone() }).unwrap();
    // Uno prescindible sí puede irse.
    let free = Step { optional: true, ..serve.clone() };
    let wait = step("Espera", "durar", &[("MS", "2500")]);
    let easy = save(Routine { name: "Prescindible".into(), steps: vec![free, wait, after], ..r.clone() }).unwrap();
    // Y con todo listo, irse es cerrar la ventana.
    let last = save(Routine { name: "Ventana".into(), steps: vec![serve], ..r }).unwrap();
    let runs = [&id, &two, &last].map(|id| start(id, Setup::default()).unwrap());
    for run in &runs[..2] {
        let v = finish(run);
        assert_eq!(
            (v.state, v.steps[1].state, v.steps[3].state),
            (State::Failed, Mark::Failed, Mark::Pending),
            "{v:#?}"
        );
        assert!(v.problem.unwrap().contains("«Servicio» se cerró sin errores, pero antes"));
    }
    assert!(!mark.exists());
    let v = finish(&runs[2]);
    assert_eq!((v.state, v.steps[1].state), (State::Done, Mark::Done), "{v:#?}");
    let v = finish(&start(&easy, Setup::default()).unwrap());
    assert_eq!((v.state, lines(&mark)), (State::Done, vec!["hecho".to_string()]), "{v:#?}");
    assert!(v.notes.iter().any(|n| n.contains("prescindible")), "{:?}", v.notes);
}

#[test]
fn cerrar_una_ventana_no_cierra_las_demas() {
    place("dos-ventanas");
    let window = |label: &str, ms: &str| Step { kind: Kind::Serve, ..step(label, "durar", &[("MS", ms)]) };
    let steps = vec![window("Editor", "4000"), window("Navegador", "4500")];
    let id = save(Routine { name: "Dos ventanas".into(), steps, ..Routine::default() }).unwrap();
    let v = finish(&start(&id, Setup::default()).unwrap());
    // La segunda se cerró sola más tarde: si la hubiera cerrado Maestro al irse la primera, diría que la detuvo.
    assert_eq!((v.state, v.steps[1].state, v.steps[2].state), (State::Done, Mark::Done, Mark::Done), "{v:#?}");
}

#[test]
fn un_fallo_no_se_explica_con_lo_que_no_dijo() {
    let (_, repo) = project("callado");
    // La segunda vez no escribe nada: ni la orden ni la carpeta son algo que haya dicho.
    let cmd = ["git", "rev-parse", "--verify", "--quiet", "no-existe"].map(String::from).to_vec();
    let quiet = Step { label: "Callado".into(), cmd, retries: 1, ..Step::default() };
    let r = Routine { name: "Callado".into(), folder: Some(repo), steps: vec![quiet], ..Routine::default() };
    let v = finish(&start(&save(r).unwrap(), Setup::default()).unwrap());
    let why = v.problem.unwrap();
    assert!(why.contains("terminó con el código 1") && !why.contains("Lo último que dijo"), "{why}");
}

#[test]
fn lo_que_esta_dentro_de_un_proyecto_se_propone_en_una_copia() {
    let (_, repo) = project("dentro");
    let put = |f: &str, text: &str| {
        fs::create_dir_all(repo.join(f).parent().unwrap()).unwrap();
        fs::write(repo.join(f), text).unwrap();
    };
    put(".gitignore", "suelto/\n");
    put("apps/{web}/package.json", r#"{"scripts":{"dev":"vite"}}"#);
    put("suelto/package.json", r#"{"scripts":{"dev":"vite"}}"#);
    put("tareas/{rama}/mirar.py", "import os\nprint('en', os.getcwd(), open('dato.txt').read())\n");
    put("tareas/{rama}/dato.txt", "confirmado");
    put("apuntes.pdf", "");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "Partes"]);
    put("tareas/{rama}/dato.txt", "a medias");

    let r = suggest(&repo.join("apps/{web}")).unwrap();
    r.check().unwrap();
    assert_eq!((&r.repo, &r.folder), (&Some(repo.clone()), &None));
    assert_eq!((r.name.as_str(), r.steps[0].cmd.join(" ").as_str()), ("{web}", "npm install"));
    // El campo de la carpeta admite marcadores; los de los archivos, no.
    assert_eq!(r.steps[0].dir, "apps/{{web}}");
    assert_eq!(
        (&r.steps[0].inputs[0], &r.steps[0].outputs[0]),
        (&"apps/{web}/package.json".into(), &"apps/{web}/node_modules".into())
    );
    assert_eq!(r.steps[1].dir, "apps/{{web}}");
    // También desde un worktree, donde `.git` es un archivo.
    let tree = repo.with_file_name("otra-carpeta");
    git(&repo, &["worktree", "add", "-q", "--detach", &tree.to_string_lossy()]);
    assert_eq!(suggest(&tree.join("apps")).unwrap().repo, Some(tree));
    // Lo que Git ignora no estaría en la copia, y un documento es el tuyo.
    let loose = suggest(&repo.join("suelto")).unwrap();
    assert_eq!((loose.repo, loose.folder), (None, Some(repo.join("suelto"))));
    let doc = suggest(&repo.join("apuntes.pdf")).unwrap();
    assert_eq!((doc.repo, doc.steps[0].kind), (None, Kind::Open));

    // El script propuesto se ejecuta desde su carpeta, en la versión elegida y no en lo que tienes a medias.
    let r = suggest(&repo.join("tareas/{rama}/mirar.py")).unwrap();
    assert_eq!((&r.repo, r.steps[0].kind, &r.folder), (&Some(repo.clone()), Kind::Run, &None));
    if steps::locate(if cfg!(windows) { "python" } else { "python3" }, None).is_none() {
        return absent("Python");
    }
    let id = save(r).unwrap();
    let here = Setup { source: Some(Source::Local { name: "develop".into(), dirty: false }), ..Setup::default() };
    let v = finish(&start(&id, here).unwrap());
    assert_eq!(v.state, State::Done, "{v:#?} {}", log(&v.id, 2));
    let said = log(&v.id, 2);
    assert!(said.contains("confirmado") && !said.contains("a medias"), "{said}");
    // Fuera de un proyecto, la ruta entera, con sus llaves tal cual.
    let out = place("fuera-{carpeta}").join("{hoy}.py");
    fs::write(&out, "print('hola {hoy}')").unwrap();
    let r = suggest(&out).unwrap();
    assert_eq!((r.steps[0].kind, &r.repo), (Kind::Run, &None));
    let v = finish(&start(&save(r).unwrap(), Setup::default()).unwrap());
    assert!(v.state == State::Done && log(&v.id, 1).contains("hola {hoy}"), "{v:#?}");
}

/// Un servicio que sigue ese guion, cómo acabó o quedó, y las veces que arrancó.
fn scripted(name: &str, script: &str, more: Step) -> (String, PathBuf) {
    let file = place(name).join("arranques");
    let env = [("ARCHIVO", &*file.to_string_lossy()), ("GUION", script)];
    let base = step("Servicio", "guion", &env);
    let s = Step { kind: Kind::Serve, cmd: base.cmd, env: base.env, label: base.label, ..more };
    let id = save(Routine { name: name.into(), steps: vec![s], ..Routine::default() }).unwrap();
    (start(&id, Setup::default()).unwrap(), file)
}

#[test]
fn los_reintentos_se_cuentan_por_paso_en_todas_sus_fases() {
    // Falla nada más empezar, y la segunda vez cuando ya se había dado por abierto.
    let (one, a) = scripted("Fases", "falla;duerme 2000|falla", Step { retries: 1, ..Step::default() });
    let (three, b) =
        scripted("Fases largas", "falla;duerme 1700|falla;falla;falla", Step { retries: 3, ..Step::default() });
    let v = finish(&one);
    assert_eq!((v.state, lines(&a).len()), (State::Failed, 2), "{:?}", v.notes);
    let v = finish(&three);
    assert_eq!((v.state, lines(&b).len()), (State::Failed, 4), "{:?}", v.notes);
    for n in 1..=3 {
        assert_eq!(v.notes.iter().filter(|t| t.contains(&format!("({n} de 3)"))).count(), 1, "{:?}", v.notes);
    }
}

#[test]
fn detener_cancela_el_reintento_pendiente() {
    let (run, file) = scripted("Cancelado", "falla", Step { retries: 5, ..Step::default() });
    until(&run, "anotar el primer fallo", |v| !v.notes.is_empty());
    stop(&run);
    assert_eq!(finish(&run).state, State::Stopped);
    let times = lines(&file).len();
    thread::sleep(Duration::from_millis(2500));
    assert_eq!((times, lines(&file).len()), (1, 1));
}

#[test]
fn sin_aviso_su_paciencia_dice_hasta_cuando_no_habia_arrancado() {
    let late = |limit| Step { retries: 1, limit, ..Step::default() };
    let (inside, a) = scripted("Dentro del plazo", "duerme 2500|falla", late(8));
    let (outside, b) = scripted("Fuera del plazo", "duerme 3500|falla", late(1));
    assert_eq!((finish(&inside).state, lines(&a).len()), (State::Failed, 2));
    let v = finish(&outside);
    assert_eq!((v.state, lines(&b).len()), (State::Failed, 1), "{:?}", v.notes);
}

#[test]
fn un_servicio_puede_decir_que_esta_listo() {
    let sign = |retries, limit| Step { ready: "dice:ya puedes entrar".into(), retries, limit, ..Step::default() };
    // Se rinde sin haber avisado, más tarde que cualquier segundo de cortesía, y a la segunda arranca.
    let (slow, a) = scripted("Avisa tarde", "duerme 2500|falla;di Bien, ya puedes entrar.|duerme 60000", sign(1, 30));
    // Avisó: lo que pase después es de quien lo usa.
    let (used, b) = scripted("Falla en uso", "di ya puedes entrar|duerme 1500|falla", sign(3, 30));
    let (closed, c) = scripted("Se cierra", "di ya puedes entrar|duerme 1500", sign(3, 30));
    // Avisa y se cae enseguida, antes de que nadie lo mire.
    let (quick, f) = scripted("Avisa y cae", "di ya puedes entrar|falla", sign(3, 30));
    let (mute, d) = scripted("No avisa", "di hola|duerme 60000", sign(1, 1));

    until(&slow, "avisar a la segunda", |v| v.state == State::Ready);
    assert_eq!(lines(&a).len(), 2);
    let v = finish(&used);
    assert_eq!((v.state, lines(&b).len()), (State::Failed, 1), "{v:#?}");
    assert_eq!((finish(&quick).state, lines(&f).len()), (State::Failed, 1));
    assert_eq!((finish(&closed).state, lines(&c).len()), (State::Done, 1));
    let v = finish(&mute);
    assert_eq!((v.state, lines(&d).len()), (State::Failed, 2), "{v:#?}");
    assert!(v.problem.as_ref().is_some_and(|p| p.contains("no dijo «ya puedes entrar»")), "{v:#?}");
    stop(&slow);
    assert_eq!(finish(&slow).state, State::Stopped);

    // Lo que quedó de cuando el paso era un servicio no estorba.
    let old = Step { ready: "dice:{puerto.nada}".into(), ..step("x", "durar", &[("MS", "1")]) };
    let id = save(Routine { name: "Restos".into(), steps: vec![old], ..Routine::default() }).unwrap();
    assert_eq!(finish(&start(&id, Setup::default()).unwrap()).state, State::Done);
    let empty = Step { ready: "dice: ".into(), kind: Kind::Serve, ..step("x", "esperar", &[]) };
    assert!(save(Routine { name: "Sin texto".into(), steps: vec![empty], ..Routine::default() }).is_err());
}

/// Una rutina con dos contraseñas y un permiso, y otra que quiere ocupar su sitio.
fn rivals(name: &str) -> (String, Routine) {
    let secret =
        |id: &str| Control { id: id.into(), label: id.into(), kind: ControlKind::Secret, ..Control::default() };
    let open =
        Step { kind: Kind::Open, label: "Abrir".into(), target: "https://example.org".into(), ..Step::default() };
    let r = Routine {
        name: name.into(),
        controls: vec![secret("a"), secret("b")],
        steps: vec![open],
        ..Routine::default()
    };
    let id = save(r.clone()).unwrap();
    set_secret(&id, "a", Some("inventada-1")).unwrap();
    set_secret(&id, "b", Some("inventada-2")).unwrap();
    remember(&id, |m| (m.trusted, m.favorite) = (vec!["abc".into()], true)).unwrap();
    (id, Routine { about: "la nueva".into(), ..r })
}
fn intact(id: &str, why: &str) {
    let m = memory(id);
    assert_eq!((get(id).unwrap().about.as_str(), m.trusted.len(), m.favorite), ("", 1, true), "{why}");
    let kept = ["a", "b"].map(|c| vault::get(id, c));
    assert_eq!(kept, [Some("inventada-1".to_string()), Some("inventada-2".to_string())], "{why}");
    let left = fs::read_dir(store::home().join(DIR)).unwrap().flatten().map(|e| e.file_name().into_string().unwrap());
    let left: Vec<_> =
        left.filter(|n| n.starts_with(id) && *n != format!("{id}.json") && !n.ends_with(".tmp")).collect();
    assert!(left.is_empty(), "{why}: {left:?}");
}

#[test]
fn un_reemplazo_que_falla_no_pierde_nada() {
    place("reemplazos");
    let (id, new) = rivals("Reemplazo que falla");
    let swap = || super::share::receive(new.clone(), None, &BTreeMap::new(), Some(&id));
    // Con una carpeta en el sitio del archivo temporal, escribir falla en los tres sistemas.
    let blocked = |name: String| store::home().join(format!("{name}.{}.tmp", std::process::id()));
    for (what, at) in [
        ("preparar la nueva", blocked(format!("{}.nueva", file(&id)))),
        ("preparar la previa", blocked(format!("{}.previa", file(&id)))),
    ] {
        fs::create_dir(&at).unwrap();
        assert!(swap().is_err(), "{what}");
        fs::remove_dir(&at).unwrap();
        intact(&id, what);
    }
    // Borrar la segunda contraseña falla cuando la primera ya no está.
    vault::STUCK.lock().unwrap().push(format!("{id}/b"));
    let e = swap().unwrap_err();
    assert!(e.contains("dejé la anterior como estaba"), "{e}");
    vault::STUCK.lock().unwrap().retain(|k| !k.starts_with(&id));
    intact(&id, "borrar una contraseña");
    // La que no se puede leer no se borra: no habría forma de devolverla.
    vault::SEALED.lock().unwrap().push(format!("{id}/b"));
    assert!(swap().is_err());
    vault::SEALED.lock().unwrap().retain(|k| !k.starts_with(&id));
    intact(&id, "leer una contraseña");

    // Y si no falla nada, la nueva empieza sin permisos ni contraseñas.
    assert_eq!(swap().unwrap(), id);
    let m = memory(&id);
    assert_eq!((get(&id).unwrap().about.as_str(), m.trusted.len(), m.favorite), ("la nueva", 0, true));
    assert!(secrets(&id).is_empty());
}

#[test]
fn si_no_se_puede_escribir_la_memoria_el_reemplazo_se_deshace() {
    place("reemplazo-memoria");
    let (id, new) = rivals("Reemplazo sin memoria");
    let at = store::home().join(format!("{}.{}.tmp", memory_file(&id), std::process::id()));
    fs::create_dir(&at).unwrap();
    let e = super::share::receive(new.clone(), None, &BTreeMap::new(), Some(&id)).unwrap_err();
    assert!(e.contains("dejé la anterior como estaba"), "{e}");
    // Una que llega aparte tampoco se queda a medias.
    let before = all().len();
    let free = store::home().join(format!("{}.{}.tmp", memory_file(&format!("{id}-2")), std::process::id()));
    fs::create_dir(&free).unwrap();
    assert!(super::share::receive(new, None, &BTreeMap::new(), None).is_err());
    fs::remove_dir(&at).unwrap();
    fs::remove_dir(&free).unwrap();
    assert!(!store::home().join(file(&format!("{id}-2"))).exists(), "{before}");
    let kept = ["a", "b"].map(|c| vault::get(&id, c).is_some());
    assert_eq!((get(&id).unwrap().about.as_str(), kept), ("", [true, true]));
}

#[cfg(windows)]
#[test]
fn si_la_papelera_la_rechaza_la_rutina_sigue_entera() {
    use std::os::windows::fs::OpenOptionsExt;
    place("reemplazo-papelera");
    let (id, new) = rivals("Reemplazo en uso");
    let hold = fs::OpenOptions::new().read(true).share_mode(1).open(get_file(&id).unwrap()).unwrap();
    let e = super::share::receive(new, None, &BTreeMap::new(), Some(&id)).unwrap_err();
    drop(hold);
    assert!(e.contains("no cambié nada"), "{e}");
    intact(&id, "la Papelera");
}

#[test]
fn guardar_no_olvida_ni_hereda_contrasenas() {
    place("guardar-secretos");
    let (id, new) = rivals("Guardado");
    // Quitar una opción secreta cuando no se puede escribir.
    let mut less = Routine { id: id.clone(), ..new };
    less.controls.pop();
    let at = store::home().join(format!("{}.{}.tmp", file(&id), std::process::id()));
    fs::create_dir(&at).unwrap();
    assert!(save(less.clone()).is_err());
    fs::remove_dir(&at).unwrap();
    intact(&id, "guardar");
    // Quitar las dos, y que la segunda no se deje borrar: tampoco se pierde la primera.
    vault::STUCK.lock().unwrap().push(format!("{id}/b"));
    assert!(save(Routine { controls: Vec::new(), ..less.clone() }).is_err());
    vault::STUCK.lock().unwrap().retain(|k| !k.starts_with(&id));
    intact(&id, "borrar la segunda");
    save(less.clone()).unwrap();
    assert_eq!((vault::get(&id, "a").is_some(), vault::get(&id, "b")), (true, None));
    // Alguien borra el archivo a mano, y otra ocupa su nombre.
    fs::remove_file(get_file(&id).unwrap()).unwrap();
    assert_eq!(save(Routine { id: String::new(), ..less }).unwrap(), id);
    assert!(secrets(&id).is_empty() && memory(&id).trusted.is_empty());
    // Aunque la opción que la pedía llegue después, al editarla.
    let bare = Routine { id: id.clone(), controls: Vec::new(), ..get(&id).unwrap() };
    save(bare.clone()).unwrap();
    vault::set(&id, "b", Some("de otra")).unwrap();
    let b = Control { id: "b".into(), label: "b".into(), kind: ControlKind::Secret, ..Control::default() };
    save(Routine { controls: vec![b], ..bare.clone() }).unwrap();
    assert!(secrets(&id).is_empty());

    // Se dañó el archivo mientras se editaba: guardarla la arregla, no olvida lo que había.
    set_secret(&id, "b", Some("inventada-3")).unwrap();
    let whole = get(&id).unwrap();
    fs::write(get_file(&id).unwrap(), "{roto").unwrap();
    save(whole).unwrap();
    assert_eq!(vault::get(&id, "b").as_deref(), Some("inventada-3"));

    // Con el almacén cerrado no se ejecuta como si no tuviera contraseña.
    vault::SEALED.lock().unwrap().push(format!("{id}/b"));
    let e = start(&id, Setup::default()).unwrap_err();
    vault::SEALED.lock().unwrap().retain(|k| !k.starts_with(&id));
    assert!(e.contains("no deja leer"), "{e}");
}

// --- Lo que se escribe, lo que se guarda y lo que se ejecuta ---

fn control(id: &str, kind: ControlKind, default: &str) -> Control {
    Control { id: id.into(), label: format!("Opción {id}"), kind, default: default.into(), ..Control::default() }
}

fn with(values: &[(&str, &str)]) -> Setup {
    Setup { values: values.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), ..Setup::default() }
}

#[test]
fn un_identificador_puede_empezar_por_numero() {
    let file = place("numero").join("resultado");
    let text = r"{64_ejercicios} {65_otros} \d{3}";
    let r = Routine {
        name: "Con número".into(),
        controls: vec![control("64_ejercicios", ControlKind::Text, "examen")],
        steps: vec![step("Anotar", "anotar", &[("ARCHIVO", &file.to_string_lossy()), ("TEXTO", text)])],
        ..Routine::default()
    };
    let id = save(r.clone()).unwrap();
    assert_eq!(finish(&start(&id, Setup::default()).unwrap()).state, State::Done);
    assert_eq!(lines(&file), [r"examen {65_otros} \d{3}"]);
    // Uno que es todo números nunca es un marcador: al escribirlo como tal, se dice.
    let mut only = r.clone();
    only.controls[0].id = "64".into();
    assert!(save(only.clone()).is_ok());
    only.steps[0].env.insert("TEXTO".into(), "{64}".into());
    assert!(save(only.clone()).unwrap_err().contains("alguna letra"));
    only.steps[0].env.insert("TEXTO".into(), "{{64}}".into());
    save(only).unwrap();
    // Al compartirla sigue siendo un marcador, y lo que solo lo parece, un texto: aquí, una contraseña.
    let mut shared = r;
    shared.steps[0].env = [("API_TOKEN", "{64_ejercicios}"), ("DB_PASSWORD", "{9abc}")]
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .into();
    let e = export(&save(shared).unwrap(), true, &[]).unwrap();
    assert!(e.text.contains(r#""API_TOKEN": "{64_ejercicios}""#) && !e.text.contains("9abc"), "{}", e.text);
}

#[test]
fn una_contrasena_escrita_en_un_archivo_no_se_guarda() {
    place("escrita");
    let raw = r#"{"name":"Traída","controls":[{"id":"llave","kind":"secret","label":"Llave","default":"ficticia-a"}],
        "steps":[{"label":"Prueba","cmd":["git","--version"]}],
        "memory":{"last":{"values":{"llave":"ficticia-b"}},"presets":[{"name":"P","setup":{"values":{"llave":"ficticia-c"}}}]}}"#;
    let clean = raw.replace("ficticia-a", "").replace("ficticia-b", "").replace("ficticia-c", "");
    assert!(validate(raw).unwrap_err().contains("«Llave»") && validate(&clean).is_ok());
    let a = arrive(raw).unwrap();
    assert!(a.notes.iter().any(|n| n.contains("«Llave»")) && a.problem.is_none(), "{:?}", a.notes);
    assert!(arrive(&clean).unwrap().notes.is_empty());
    let none = |id: &str| {
        let all = store::read(&file(id)) + &store::read(&memory_file(id));
        assert!(!all.contains("ficticia-") && secrets(id).is_empty(), "{all}");
    };
    let new = receive(a.routine.clone(), a.memory.clone(), &BTreeMap::new(), None).unwrap();
    none(&new);
    assert_eq!(memory(&new).presets.len(), 1);
    // Mandado tal cual, sin pasar por la revisión, y en lugar de otra donde esa opción era un texto.
    let mut direct = a.routine;
    direct.controls[0].default = "ficticia-d".into();
    let mut old = direct.clone();
    old.controls[0].kind = ControlKind::Text;
    let old = save(Routine { name: "La de antes".into(), ..old }).unwrap();
    remember(&old, |m| m.last = with(&[("llave", "ficticia-e")])).unwrap();
    none(&receive(direct.clone(), None, &BTreeMap::new(), Some(&old)).unwrap());
    // Ni al guardarla, ni al adaptarla, ni al recordar lo elegido.
    let id = save(direct).unwrap();
    adapted(&id, &[("@llave".to_string(), "ficticia-f".to_string())].into()).unwrap();
    remember(&id, |m| m.last = with(&[("llave", "ficticia-g")])).unwrap();
    none(&id);
    // Una guardada así por una versión anterior se abre, y ya no la lleva.
    fs::write(get_file(&id).unwrap(), raw).unwrap();
    assert_eq!(get(&id).unwrap().controls[0].default, "");
}

#[test]
fn al_cambiar_de_tipo_solo_cuenta_lo_que_se_usa() {
    let dir = place("tipos");
    let (from, to) = (dir.join("original"), dir.join("copia"));
    fs::write(&from, "ejemplo").unwrap();
    let was = Step {
        cmd: vec!["programa-que-no-esta".into()],
        script: "nada".into(),
        ready: "dice: ".into(),
        env: [("X".to_string(), "{nadie}".to_string())].into(),
        inputs: vec!["../fuera".into()],
        ..Step::default()
    };
    let copy = |label: &str, to: &Path| Step {
        label: label.into(),
        kind: Kind::Copy,
        from: from.to_string_lossy().into(),
        to: to.to_string_lossy().into(),
        ..was.clone()
    };
    let open = Step { label: "Abrir".into(), kind: Kind::Open, target: "{datos}/no-hay".into(), ..was.clone() };
    let r = Routine {
        name: "Antes eran otra cosa".into(),
        steps: vec![copy("Copiar", &to), Step { optional: true, ..open }],
        finally: vec![copy("Guardar", &dir.join("otra"))],
        ..Routine::default()
    };
    assert!(arrive(&serde_json::to_string(&r).unwrap()).unwrap().missing.is_empty());
    let id = save(r.clone()).unwrap();
    // También una que ya estaba guardada con esos restos.
    for _ in 0..2 {
        let v = finish(&start(&id, Setup::default()).unwrap());
        assert_eq!((v.state, to.is_file(), dir.join("otra").is_file()), (State::Done, true, true), "{v:#?}");
        fs::remove_file(&to).unwrap();
        fs::remove_file(dir.join("otra")).unwrap();
        fs::write(get_file(&id).unwrap(), serde_json::to_string(&Routine { id: String::new(), ..r.clone() }).unwrap())
            .unwrap();
    }
}

#[test]
fn un_nombre_nunca_ejecuta_otra_rutina() {
    use crate::{Thing, detect};
    place("nombres");
    let make = |id: &str, name: &str| {
        save(Routine { id: id.into(), name: name.into(), steps: vec![step("x", "fallar", &[])], ..Routine::default() })
            .unwrap()
    };
    // «Ensayo» cambia de nombre y otra ocupa el suyo: el identificador antiguo ya no decide.
    let old = make("", "Ensayo zq");
    make(&old, "Rutina anterior zq");
    let new = make("", "Ensayo zq");
    let one = |t: &str| match detect(t) {
        Thing::Routine { id, .. } => id,
        other => panic!("{t}: {other:?}"),
    };
    for t in ["Ensayo zq", "rutina Ensayo zq", "ejecutar ÉNSAYO ZQ", &format!("rutina id:{new}")] {
        assert_eq!(one(t), new, "{t}");
    }
    assert_eq!((one("rutina anterior zq"), one(&format!("rutina id:{old}"))), (old.clone(), old.clone()));
    // Si encaja más de una, se pregunta cuál en lugar de ejecutar cualquiera.
    let third = make("", "énsayo zq");
    for t in ["Ensayo zq", "rutina ensayo zq", "rutina zq"] {
        let Thing::WhichRoutine(list) = detect(t) else { panic!("{t}: {:?}", detect(t)) };
        assert!(list.iter().any(|(id, _)| *id == new) && list.iter().any(|(id, _)| *id == third));
        let said = crate::run(&Thing::WhichRoutine(list)).unwrap_err();
        assert!(said.contains(&format!("rutina id:{new}")), "{said}");
    }
    let said = crate::say::routines(&all(), &[], 0);
    assert!(said.contains(&format!("(id:{third})")) && !said.contains(&format!("(id:{old})")), "{said}");
    assert!(matches!(detect("rutina id:zz"), Thing::Unknown(..)));
}

#[test]
fn si_no_se_pudo_recoger_no_termino_bien() {
    let notes = place("a-medias-final").join("notas.txt");
    let note = |t: &str| step(t, "anotar", &[("ARCHIVO", &notes.to_string_lossy()), ("TEXTO", t)]);
    let bad = |optional| Step { optional, ..step("Cerrar", "fallar", &[]) };
    let make = |name: &str, s: Step, last: Step| {
        save(Routine { name: name.into(), steps: vec![s], finally: vec![last], ..Routine::default() }).unwrap()
    };
    let id = make("Final que falla", note("hacer"), bad(false));
    let go = |id: &str| finish(&start(id, Setup::default()).unwrap());
    let (v, other) = (go(&id), go(&id));
    assert_eq!((v.state, &v.problem, v.can_clean), (State::Unfinished, &None, true), "{v:#?}");
    let said = crate::say::routines(&all(), &history(), v.started);
    assert!(said.contains("terminó, pero quedó algo por recoger"), "{said}");
    // Las que se guardaron antes como terminadas dicen lo mismo.
    let at = store::home().join("rutinas/historial").join(&v.id).join("ejecucion.json");
    fs::write(&at, fs::read_to_string(&at).unwrap().replace("unfinished", "done")).unwrap();
    assert_eq!(view(&v.id).unwrap().state, State::Unfinished);
    // Al recogerlo sí terminó bien, y al descartarla se olvida.
    assert!(clean(&v.id).is_err() && view(&v.id).unwrap().state == State::Unfinished);
    save(Routine { finally: vec![note("cerrar")], ..get(&id).unwrap() }).unwrap();
    clean(&v.id).unwrap();
    let after = view(&v.id).unwrap();
    assert_eq!((after.state, after.can_clean), (State::Done, false));
    forget(&other.id).unwrap();
    assert!(view(&other.id).is_none());
    // Uno prescindible no cuenta, y lo que falló antes se sigue diciendo.
    assert_eq!(go(&make("Final prescindible", note("hacer"), bad(true))).state, State::Done);
    let v = go(&make("Falla dos veces", step("Romperse", "fallar", &[]), bad(false)));
    assert_eq!((v.state, v.can_clean), (State::Failed, true));
    assert!(v.problem.unwrap().contains("«Romperse»") && v.notes.iter().any(|n| n.contains("«Cerrar»")));
}

#[test]
fn lo_que_se_rehace_a_medias_no_se_da_por_hecho() {
    let (_, repo) = project("rehacer");
    let dir = repo.parent().unwrap().to_path_buf();
    let make = |label: &str, inputs: &[&str], output: &str, script: &str| Step {
        inputs: inputs.iter().map(|s| s.to_string()).collect(),
        outputs: vec![output.into()],
        ..step(label, "guion", &[("ARCHIVO", &dir.join(label).to_string_lossy()), ("GUION", script)])
    };
    // Los dos escriben en la misma carpeta, como dos instalaciones en un mismo `.venv`.
    let turns =
        "escribe dep/b=entero;escribe dep/b=parcial|falla;escribe dep/b=parcial|duerme 60000;escribe dep/b=entero";
    let steps = vec![
        // Donde da igual, también se reconoce escrita con mayúscula.
        make("primero", &["deps.lock"], if cfg!(target_os = "linux") { "dep" } else { "Dep" }, "escribe dep/a=uno"),
        make("segundo", &["deps.lock"], "dep/b", turns),
    ];
    let id = save(Routine { name: "Rehacer".into(), repo: Some(repo), steps, ..Routine::default() }).unwrap();
    let go = || start(&id, remote("develop")).unwrap();
    let marks = |v: &RunView| ["primero", "segundo"].map(|l| state(v, l));
    let v = finish(&go());
    assert_eq!((v.state, marks(&v)), (State::Done, [Mark::Done; 2]), "{v:#?}");
    let made = envs_root().join(&envs().into_iter().find(|e| e.routine == id).unwrap().name).join("dep/b");
    let read = || fs::read_to_string(&made).unwrap_or_default();
    assert_eq!(marks(&finish(&go())), [Mark::Skipped; 2]);
    // Falta lo que dejó, y al rehacerlo falla: la siguiente vez no se da por bueno. Lo de al lado, que es de otro, sí.
    fs::remove_file(&made).unwrap();
    let v = finish(&go());
    assert_eq!((v.state, marks(&v), read()), (State::Failed, [Mark::Skipped, Mark::Failed], "parcial".into()));
    // Y si se detiene a mitad, tampoco.
    fs::remove_file(&made).unwrap();
    let run = go();
    until(&run, "escribir a medias", |_| read() == "parcial");
    stop(&run);
    let v = finish(&run);
    assert_eq!((v.state, marks(&v)), (State::Stopped, [Mark::Skipped, Mark::Stopped]));
    let v = finish(&go());
    assert_eq!((marks(&v), read()), ([Mark::Skipped, Mark::Done], "entero".into()), "{v:#?}");
    assert_eq!(marks(&finish(&go())), [Mark::Skipped; 2]);
}

#[test]
fn una_opcion_y_un_puerto_no_llegan_con_el_mismo_nombre() {
    let dir = place("tapar");
    let file = dir.join("nota");
    let r = Routine {
        name: "Se tapan".into(),
        ports: [("web".to_string(), 0)].into(),
        controls: vec![control("puerto_web", ControlKind::Text, "manual")],
        steps: vec![step("Anotar", "puerto", &[("ARCHIVO", &file.to_string_lossy()), ("TEXTO", "{puerto.web}")])],
        ..Routine::default()
    };
    assert!(save(r.clone()).unwrap_err().contains("MAESTRO_PUERTO_WEB"));
    assert!(arrive(&text(&r)).unwrap().problem.unwrap().contains("MAESTRO_PUERTO_WEB"));
    // Una guardada antes se sigue ejecutando, y manda el puerto: es el que se comprueba.
    let mut old = r;
    old.controls[0].id = "otra".into();
    let id = save(old).unwrap();
    let path = get_file(&id).unwrap();
    fs::write(&path, fs::read_to_string(&path).unwrap().replace("\"otra\"", "\"puerto_web\"")).unwrap();
    assert_eq!(finish(&start(&id, Setup::default()).unwrap()).state, State::Done);
    let said = lines(&file);
    assert!(said[0] == said[1] && said[0].parse::<u16>().is_ok(), "{said:?}");

    // Lo que se propone tampoco los mezcla: ni carpetas con casi el mismo nombre, ni dos servidores en una.
    for (at, f) in [("api-web", "manage.py"), ("api_web", "manage.py"), ("web", "manage.py"), ("web", "package.json")] {
        fs::create_dir_all(dir.join(at)).unwrap();
        fs::write(dir.join(at).join(f), r#"{"scripts":{"dev":"vite"}}"#).unwrap();
    }
    let r = suggest(&dir).unwrap();
    let mut ready: Vec<_> = r.steps.iter().filter(|s| s.kind == Kind::Serve).map(|s| s.ready.clone()).collect();
    ready.sort();
    ready.dedup();
    assert_eq!((ready.len(), r.ports.len()), (4, 4), "{ready:?}");
    r.clashes().unwrap();
}

#[test]
fn reabrir_un_servicio_espera_como_la_primera_vez() {
    let one = |optional| Step { retries: 1, optional, ..Step::default() };
    // La segunda vez se cierra enseguida, sin error y con él; después arranca; y es prescindible.
    let (soon, a) = scripted("Reabre y se cierra", "duerme 1650|falla;di adiós", one(false));
    let (fine, b) = scripted("Reabre bien", "duerme 1650|falla;duerme 60000", one(false));
    let (spare, c) = scripted("Reabre prescindible", "duerme 1650|falla;falla", one(true));
    let (halted, d) = scripted("Reabre y se detiene", "duerme 1650|falla", one(false));
    // Lo que depende de él no sigue hasta que está abierto otra vez, y si no lo está, no se hace.
    let dir = place("reabrir-con-otro");
    let (times, marker) = (dir.join("veces"), dir.join("siguiente"));
    let script = [("ARCHIVO", &*times.to_string_lossy()), ("GUION", "duerme 1800|falla;duerme 100|falla")];
    let steps = vec![
        Step { kind: Kind::Serve, retries: 1, ..step("Servicio", "guion", &script) },
        step("Preparar", "durar", &[("MS", "2000")]),
        step("Depende", "anotar", &[("ARCHIVO", &marker.to_string_lossy()), ("TEXTO", "no debería")]),
    ];
    let id = save(Routine { name: "Reabrir con otro".into(), steps, ..Routine::default() }).unwrap();
    let needed = start(&id, Setup::default()).unwrap();

    // Detenerlo en la pausa es haberlo detenido, no un fallo.
    until(&halted, "la pausa", |v| v.notes.iter().any(|n| n.contains("lo abro otra vez")));
    stop(&halted);
    let v = finish(&halted);
    assert_eq!((v.state, v.problem, lines(&d).len()), (State::Stopped, None, 1));
    let v = finish(&soon);
    assert_eq!((v.state, state(&v, "Servicio"), lines(&a).len()), (State::Failed, Mark::Failed, 2), "{v:#?}");
    let v = finish(&spare);
    assert_eq!((v.state, lines(&c).len()), (State::Done, 2), "{v:#?}");
    let v = finish(&needed);
    assert_eq!((v.state, lines(&times).len(), marker.exists()), (State::Failed, 2, false), "{v:#?}");
    let v = until(&fine, "abrirse otra vez", |v| lines(&b).len() == 2 && state(v, "Servicio") == Mark::Ready);
    assert_eq!((v.state, v.steps[1].ended), (State::Ready, None), "{v:#?}");
    stop(&fine);
    assert_eq!(finish(&fine).state, State::Stopped);
}

#[test]
fn cambiar_un_identificador_se_lleva_lo_suyo() {
    let notes = place("renombrar").join("notas.txt");
    let env = [("ARCHIVO", &*notes.to_string_lossy()), ("TEXTO", "{cuenta} {clave}")];
    let r = Routine {
        name: "Renombrar".into(),
        controls: vec![control("cuenta", ControlKind::Text, "nadie"), control("clave", ControlKind::Secret, "")],
        steps: vec![step("Entrar", "anotar", &env)],
        finally: vec![step("Salir", "fallar", &[("DE", "{cuenta}")])],
        ..Routine::default()
    };
    let id = save(r).unwrap();
    set_secret(&id, "clave", Some("inventada-1")).unwrap();
    let keep = Preset { name: "La de Ana".into(), setup: with(&[("cuenta", "ana")]) };
    remember(&id, |m| {
        m.presets.push(keep);
        m.last = with(&[("cuenta", "ana")]);
    })
    .unwrap();
    let run = finish(&start(&id, with(&[("cuenta", "ana")])).unwrap()).id;
    // Los dos nombres cambian, y también cómo se recoge.
    let mut r = get(&id).unwrap();
    let swap = |t: &str| t.replace("{cuenta}", "{quien}").replace("{clave}", "{cuenta}");
    (r.controls[0].id, r.controls[1].id) = ("quien".into(), "cuenta".into());
    r.steps[0].env.insert("TEXTO".into(), swap("{cuenta} {clave}"));
    r.finally = vec![step("Salir", "anotar", &[("ARCHIVO", &notes.to_string_lossy()), ("TEXTO", "adiós {quien}")])];
    let names: BTreeMap<String, String> =
        [("cuenta", "quien"), ("clave", "cuenta")].map(|(a, b)| (a.into(), b.into())).into();
    // Si el almacén no deja, todo queda como estaba.
    let before = (store::read(&file(&id)), store::read(&memory_file(&id)));
    vault::STUCK.lock().unwrap().push(format!("{id}/clave"));
    assert!(save_renamed(r.clone(), &names).is_err());
    vault::STUCK.lock().unwrap().retain(|k| !k.starts_with(&id));
    assert_eq!((store::read(&file(&id)), store::read(&memory_file(&id))), before);
    assert_eq!(vault::get(&id, "clave").as_deref(), Some("inventada-1"));
    // Tampoco se pierde si se niega después, al guardarla con el nombre nuevo. Y si no hay forma, se dice.
    let full = |keys: &[&str]| {
        vault::FULL.lock().unwrap().extend(keys.iter().map(|k| format!("{id}/{k}")));
        let e = save_renamed(r.clone(), &names).unwrap_err();
        vault::FULL.lock().unwrap().retain(|k| !k.starts_with(&id));
        assert_eq!((store::read(&file(&id)), store::read(&memory_file(&id))), before);
        (e.contains(LOST), vault::get(&id, "clave"), vault::get(&id, "cuenta"))
    };
    assert_eq!(full(&["cuenta"]), (false, Some("inventada-1".into()), None));
    assert_eq!(full(&["cuenta", "clave"]), (true, None, None));
    set_secret(&id, "clave", Some("inventada-1")).unwrap();
    save_renamed(r.clone(), &names).unwrap();
    assert_eq!((vault::get(&id, "clave"), vault::get(&id, "cuenta").as_deref()), (None, Some("inventada-1")));
    let m = memory(&id);
    assert_eq!((&m.last, &m.presets[0].setup), (&with(&[("quien", "ana")]), &with(&[("quien", "ana")])));
    assert_eq!(view(&run).unwrap().setup, with(&[("quien", "ana")]));
    clean(&run).unwrap();
    assert_eq!(lines(&notes), ["ana inventada-1", "adiós ana"]);
    assert_eq!(finish(&start(&id, m.last).unwrap()).state, State::Done);
    assert_eq!(lines(&notes)[2..], ["ana inventada-1", "adiós ana"]);
    // Se intercambian los nombres de dos, y una nueva ocupa el que otra dejó libre: no hereda nada.
    let mut r = get(&id).unwrap();
    r.controls.push(control("pin", ControlKind::Secret, ""));
    save(r.clone()).unwrap();
    set_secret(&id, "pin", Some("inventada-2")).unwrap();
    (r.controls[1].id, r.controls[2].id) = ("pin".into(), "cuenta".into());
    save_renamed(r.clone(), &[("pin".into(), "cuenta".into()), ("cuenta".into(), "pin".into())].into()).unwrap();
    let both = || ["cuenta", "pin"].map(|c| vault::get(&id, c).unwrap_or_default());
    assert_eq!(both(), ["inventada-2", "inventada-1"]);
    r.controls[1].id = "vieja".into();
    r.controls.push(control("pin", ControlKind::Secret, ""));
    save_renamed(r.clone(), &[("pin".into(), "vieja".into())].into()).unwrap();
    assert_eq!(
        (both(), vault::get(&id, "vieja").as_deref()),
        (["inventada-2".into(), String::new()], Some("inventada-1"))
    );
    // Quitar una a propósito sigue quitando su contraseña.
    r.controls.retain(|c| c.id != "vieja");
    save(r).unwrap();
    assert_eq!((vault::get(&id, "vieja"), both()), (None, ["inventada-2".into(), String::new()]));
}

#[test]
fn un_texto_que_se_hace_contrasena_no_queda_a_la_vista() {
    let notes = place("convertir").join("notas.txt");
    let env = [("ARCHIVO", &*notes.to_string_lossy()), ("TEXTO", "va {dato}")];
    let r = Routine {
        name: "Convertir".into(),
        controls: vec![control("dato", ControlKind::Text, "ficticio-0")],
        steps: vec![step("Usar", "anotar", &env)],
        finally: vec![step("Cerrar", "fallar", &[])],
        ..Routine::default()
    };
    let id = save(r).unwrap();
    let keep = Preset { name: "Guardada".into(), setup: with(&[("dato", "ficticio-2")]) };
    remember(&id, |m| m.presets.push(keep)).unwrap();
    let run = finish(&start(&id, with(&[("dato", "ficticio-1")])).unwrap()).id;
    assert!(log(&run, 1).contains("ficticio-1"));
    let mut r = get(&id).unwrap();
    r.controls[0].kind = ControlKind::Secret;
    // Para recoger lo que dejó puede hacer falta ese dato: primero, eso.
    assert!(save(r.clone()).unwrap_err().contains("por recoger"));
    save(Routine { finally: Vec::new(), ..get(&id).unwrap() }).unwrap();
    clean(&run).unwrap();
    save(Routine { finally: Vec::new(), ..r }).unwrap();
    let past = store::home().join("rutinas/historial").join(&run);
    let all: String = fs::read_dir(past).unwrap().map(|f| fs::read_to_string(f.unwrap().path()).unwrap()).collect();
    let all = all + &store::read(&file(&id)) + &store::read(&memory_file(&id));
    assert!(!all.contains("ficticio-") && all.contains("•••"), "{all}");
    assert_eq!((view(&run).unwrap().state, secrets(&id)), (State::Done, Vec::<String>::new()));
}

#[test]
fn un_texto_que_acaba_en_una_contrasena_no_viaja() {
    place("alimenta");
    let go = |name: &str, body: &str| {
        let raw = format!(
            r#"{{"name":"{name}","controls":[{{"id":"dato","label":"Dato","kind":"text","default":"Ejemplo4763"}},
            {{"id":"sitio","label":"Sitio","kind":"text","default":"servidor-comun"}}],{body}}}"#
        );
        let id = save(parse(&raw).unwrap_or_else(|e| panic!("{name}: {e}"))).unwrap();
        let named = |v: &str| Preset { name: "Otra".into(), setup: with(&[("dato", v)]) };
        remember(&id, |m| (m.last, m.presets) = (with(&[("dato", "Ejemplo9057")]), vec![named("Ejemplo1212")]))
            .unwrap();
        id
    };
    let one = |step: &str| format!(r#""steps":[{step}]"#);
    let env = |e: &str| one(&format!(r#"{{"label":"P","cmd":["programa"],"env":{{{e}}}}}"#));
    let cmd = |c: &str| one(&format!(r#"{{"label":"P","cmd":[{c}]}}"#));
    let script = |p: &str, s: &str| one(&format!(r#"{{"label":"P","cmd":["{p}"],"script":{}}}"#, serde_json::json!(s)));
    let taken = [
        ("Variable", env(r#""DB_PASSWORD":"{dato}","DB_HOST":"{sitio}""#)),
        ("Dirección", env(r#""DATABASE_URL":"postgres://ana:{dato}@{sitio}/bd""#)),
        ("Cabecera", cmd(r#""curl","-H","Authorization: Bearer {dato}","{sitio}""#)),
        ("Argumento", cmd(r#""programa","--token","{dato}","--host","{sitio}""#)),
        ("Pegado", cmd(r#""programa","--token={dato}","--host={sitio}""#)),
        ("Consola", cmd(r#""bash","-c","mysql -h {sitio} -p$MAESTRO_DATO""#)),
        ("PowerShell", script("powershell", "$env:PGPASSWORD = $env:MAESTRO_DATO\npsql -h $env:MAESTRO_SITIO")),
        (
            "Python",
            script(
                "python",
                "import os\nconectar(host=os.environ['MAESTRO_SITIO'], password=os.environ['MAESTRO_DATO'])",
            ),
        ),
        (
            "Node",
            script("node", "const password = process.env.MAESTRO_DATO;\nabrir(process.env.MAESTRO_SITIO, password)"),
        ),
        (
            "Un salto",
            one(
                r#"{"label":"P","cmd":["python"],"env":{"ENTRADA":"{dato}"},"script":"import os\nclave = os.getenv('ENTRADA')"}"#,
            ),
        ),
        (
            "Al final",
            format!(
                r#"{},"finally":[{{"label":"F","cmd":["programa"],"env":{{"API_TOKEN":"{{dato}}"}}}}]"#,
                cmd(r#""x","{sitio}""#)
            ),
        ),
    ];
    for (name, body) in &taken {
        let id = go(name, body);
        for backup in [false, true] {
            let e = export(&id, backup, &[]).unwrap();
            assert!(!e.text.contains("Ejemplo"), "{name}, respaldo {backup}: {}", e.text);
            assert!(e.text.contains("servidor-comun") && e.taken.len() == 1, "{name}: {:?} {}", e.taken, e.text);
            // Llega como una contraseña que cada persona escribe, y el resto funciona igual.
            let a = arrive(&e.text).unwrap();
            assert_eq!((a.routine.controls[0].kind, a.problem), (ControlKind::Secret, None), "{name}");
            assert_eq!(a.routine.steps[0].cmd, get(&id).unwrap().steps[0].cmd, "{name}");
        }
        // Si no lo era, se deja: todos sus valores, no solo uno.
        let e = export(&id, true, &[0]).unwrap();
        assert!(["4763", "9057", "1212"].iter().all(|v| e.text.contains(v)) && e.taken[0].kept, "{name}: {}", e.text);
    }
    // Lo que no llega a una contraseña viaja como siempre, aunque diga dónde está una.
    let fine = [
        ("Corriente", env(r#""DB_USER":"{dato}","DB_HOST":"{sitio}""#)),
        ("Escrito", env(r#""DB_PASSWORD":"{{dato}}""#).replace("{{dato}}", "$OTRA")),
    ];
    for (name, body) in &fine {
        assert!(export(&go(name, body), false, &[]).unwrap().text.contains("Ejemplo4763"), "{name}");
    }
    let mut r = get(&go("Dónde está", &env(r#""TOKEN_FILE":"{dato}""#))).unwrap();
    r.controls[0].default = "secretos/token.txt".into();
    save(r.clone()).unwrap();
    assert!(export(&r.id, false, &[]).unwrap().text.contains("secretos/token.txt"));
    // En una lista no se puede quitar, así que se avisa.
    let options = vec![Choice { value: "Ejemplo1".into(), label: "Una".into() }];
    r.controls[0] = Control { options, ..control("dato", ControlKind::Choice, "Ejemplo1") };
    r.steps[0].env = [("DB_PASSWORD".to_string(), "{dato}".to_string())].into();
    save(r.clone()).unwrap();
    let notes = export(&r.id, false, &[]).unwrap().notes;
    assert!(notes.iter().any(|n| n.contains("se usa como contraseña")), "{notes:?}");
}

// --- Pasos y versiones ---

/// Un repositorio sin remoto, con dos commits en `main`.
fn alone(name: &str) -> (PathBuf, PathBuf) {
    let dir = place(name);
    let repo = dir.join("app");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    commit(&repo, "deps.lock", "uno", "Dependencias");
    commit(&repo, "version.txt", "v1", "Primera");
    (dir, repo)
}
fn local(name: &str, dirty: bool) -> Setup {
    Setup { source: Some(Source::Local { name: name.into(), dirty }), ..Setup::default() }
}
fn see(label: &str, notes: &Path, what: &str) -> Step {
    step(label, "ver", &[("ARCHIVO", &notes.to_string_lossy()), ("VER", what)])
}

#[test]
fn dos_instalaciones_en_el_mismo_sitio_no_se_confunden() {
    let (dir, repo) = alone("alternas");
    let (notes, times) = (dir.join("notas.txt"), dir.join("veces"));
    let install = |label: &str, script: &str| Step {
        inputs: vec!["deps.lock".into()],
        outputs: vec!["deps".into()],
        ..step(label, "guion", &[("ARCHIVO", &times.to_string_lossy()), ("GUION", script)])
    };
    let only = |s: Step, is: &str| Step { when: vec![When { control: "demo".into(), is: is.into() }], ..s };
    // Una u otra según la opción: al volver a la primera, lo que hay es de la segunda.
    let r = Routine {
        name: "Alternas".into(),
        repo: Some(repo.clone()),
        controls: vec![switch("demo", false)],
        steps: vec![
            only(install("Todo", "escribe deps/tipo=todo"), "false"),
            only(install("Lo mínimo", "escribe deps/tipo=minimo"), "true"),
            see("Usar", &notes, "deps/tipo"),
        ],
        ..Routine::default()
    };
    let id = save(r).unwrap();
    for demo in ["false", "true", "false"] {
        let v = finish(&start(&id, Setup { values: with(&[("demo", demo)]).values, ..local("main", false) }).unwrap());
        assert_eq!(v.state, State::Done, "{v:#?}");
    }
    assert_eq!(lines(&notes), ["todo", "minimo", "todo"]);

    // Una detrás de otra, como crear un `.venv` e instalar en él: rehacer la primera obliga a repetir la segunda.
    let notes = dir.join("otras.txt");
    let steps = |python: &str| {
        vec![
            install("Crear", &format!("escribe deps/python={python}")),
            install("Instalar", "escribe deps/paquete=puesto"),
            see("Usar", &notes, "deps/paquete"),
        ]
    };
    let r = Routine { name: "Encadenadas".into(), repo: Some(repo), steps: steps("3.12"), ..Routine::default() };
    let id = save(r.clone()).unwrap();
    let go = || {
        let v = finish(&start(&id, local("main", false)).unwrap());
        [state(&v, "Crear"), state(&v, "Instalar")]
    };
    assert_eq!((go(), go()), ([Mark::Done; 2], [Mark::Skipped; 2]));
    save(Routine { id: id.clone(), steps: steps("3.13"), ..r }).unwrap();
    assert_eq!((go(), go()), ([Mark::Done; 2], [Mark::Skipped; 2]));
    assert_eq!(lines(&notes), ["puesto"; 4]);
}

#[test]
fn lo_que_trae_otro_paso_tambien_cuenta() {
    let (dir, repo) = alone("entrada-traida");
    let (notes, mine) = (dir.join("notas.txt"), dir.join("mis-datos.txt"));
    let bring = |to: &str| Step {
        kind: Kind::Copy,
        label: "Traer".into(),
        from: mine.to_string_lossy().into(),
        to: to.into(),
        ..Step::default()
    };
    let work = |input: &str| Step {
        inputs: vec![input.into()],
        outputs: vec!["salida".into()],
        ..see("Procesar", Path::new("salida"), input)
    };
    // Un archivo que no está en la versión: ahí dentro nada dice que cambió.
    let steps = vec![bring("entrada.txt"), work("entrada.txt"), see("Usar", &notes, "salida")];
    let r = Routine { name: "Procesar".into(), repo: Some(repo), steps, ..Routine::default() };
    let id = save(r).unwrap();
    for text in ["enero", "febrero", "febrero"] {
        fs::write(&mine, text).unwrap();
        let v = finish(&start(&id, local("main", false)).unwrap());
        assert_eq!((v.state, state(&v, "Procesar")), (State::Done, Mark::Done), "{v:#?}");
    }
    assert_eq!(lines(&notes), ["enero", "febrero", "febrero"]);
}

#[test]
fn una_rama_local_se_ejecuta_como_esta_ahora() {
    let (dir, repo) = alone("rama-local");
    let notes = dir.join("notas.txt");
    let make = |name: &str, repo: &Path| {
        let steps = vec![see("Usar", &notes, "version.txt")];
        save(Routine { name: name.into(), repo: Some(repo.into()), steps, ..Routine::default() }).unwrap()
    };
    let id = make("Rama local", &repo);
    let go = |id: &str, name: &str| finish(&start(id, local(name, false)).unwrap());
    // `fix` pasa a ser `fix/login`, que en Git no puede convivir con la anterior.
    git(&repo, &["branch", "fix"]);
    assert_eq!(go(&id, "fix").state, State::Done);
    git(&repo, &["branch", "-m", "fix", "fix/login"]);
    let v = go(&id, "fix/login");
    assert_eq!((v.state, v.version.unwrap().label.as_str()), (State::Done, "fix/login"), "{:?}", v.problem);
    assert!(go(&id, "fix").problem.unwrap().contains("No encuentro la rama «fix»"));

    // Un clon con solo lo último: al traer otra cosa cambia su raíz, y Git la rechaza sin fallar.
    let url = format!("file:///{}", repo.to_string_lossy().trim_start_matches('/').replace('\\', "/"));
    git(&dir, &["clone", "-q", "--depth", "1", &url, "mio"]);
    let mine = dir.join("mio");
    let shallow = make("Superficial", &mine);
    assert_eq!(go(&shallow, "main").state, State::Done);
    commit(&repo, "version.txt", "v2", "Segunda");
    commit(&repo, "version.txt", "v3", "Tercera");
    git(&mine, &["fetch", "-q", "--depth", "1"]);
    git(&mine, &["reset", "-q", "--hard", "origin/main"]);
    let v = go(&shallow, "main");
    assert_eq!(v.version.unwrap().sha, git(&mine, &["rev-parse", "main"]));
    assert_eq!(lines(&notes), ["v1", "v1", "v1", "v3"]);
}

#[test]
fn detener_al_preparar_la_version_no_es_un_fallo() {
    let (_, repo) = project("detener-version");
    let sha = git(&repo, &["rev-parse", "HEAD"]);
    let r = super::git::Repo::open(&repo).unwrap();
    let on = std::sync::atomic::AtomicBool::new(true);
    for source in [
        Source::Local { name: "develop".into(), dirty: false },
        Source::Remote { name: "develop".into() },
        Source::Pull { number: 7 },
        Source::Commit { sha },
    ] {
        // Ni «no encuentro la rama» ni «uso lo último que descargué».
        assert_eq!(r.resolve(&source, Some(&on)).unwrap_err(), super::steps::STOPPED, "{source:?}");
        r.resolve(&source, None).unwrap();
    }
}

#[test]
fn lo_que_no_llega_a_la_copia_se_dice() {
    let (dir, repo) = alone("faltan-cosas");
    let notes = dir.join("notas.txt");
    commit(&repo, ".gitignore", "*.local\n", "Ignorar");
    // Ignorado y añadido a propósito: va con los cambios sin confirmar.
    fs::write(repo.join("conf [a].local"), "ajuste").unwrap();
    fs::write(repo.join("otro.local"), "no se pidió").unwrap();
    git(&repo, &["add", "-f", "conf [a].local"]);
    let steps = vec![see("a", &notes, "conf [a].local"), see("b", &notes, "otro.local")];
    let id = save(Routine { name: "Forzado".into(), repo: Some(repo.clone()), steps, ..Routine::default() }).unwrap();
    let before = fingerprint(&repo);
    let v = finish(&start(&id, local("main", true)).unwrap());
    assert_eq!((v.state, v.notes.len(), lines(&notes)), (State::Done, 0, vec!["ajuste".into(), "(no está)".into()]));
    assert_eq!(before, fingerprint(&repo));

    // Los cambios se fueron contigo a otra rama.
    git(&repo, &["switch", "-qc", "otra"]);
    let v = finish(&start(&id, local("main", true)).unwrap());
    assert!(v.notes.iter().any(|n| n.contains("no está abierta en ninguna carpeta")), "{:?}", v.notes);
    // Un proyecto con otros dentro: esos no se traen.
    commit(&repo, ".gitmodules", "[submodule \"lib\"]\n\tpath = lib\n\turl = ../lib\n", "Submódulo");
    let v = finish(&start(&id, local("otra", false)).unwrap());
    assert!(v.notes.iter().any(|n| n.contains("submódulos")), "{:?}", v.notes);
}

// --- Recoger ---

#[test]
fn recoger_y_ejecutar_no_se_cruzan() {
    let dir = place("cruce");
    let (notes, flag) = (dir.join("notas.txt"), dir.join("puede"));
    let note = |label: &str| {
        step(label, "anotar", &[("ARCHIVO", &notes.to_string_lossy()), ("TEXTO", &format!("{label} {{ejecucion}}"))])
    };
    // Hasta que exista la carpeta los pasos finales fallan, como apagar contenedores con Docker cerrado.
    let late = |s: Step| Step { dir: flag.to_string_lossy().into(), ..s };
    let r = Routine {
        name: "Cruce".into(),
        folder: Some(dir.clone()),
        steps: vec![note("encender"), Step { kind: Kind::Serve, ..step("Servidor", "esperar", &[]) }],
        finally: vec![late(step("Despacio", "durar", &[("MS", "1500")])), late(note("apagar"))],
        ..Routine::default()
    };
    let id = save(r).unwrap();
    let go = || {
        let run = start(&id, Setup::default()).unwrap();
        until(&run, "estar en marcha", |v| v.state == State::Ready || v.state.over());
        run
    };
    let a = go();
    stop(&a);
    let v = finish(&a);
    assert_eq!((v.state, v.can_clean, v.notes.len()), (State::Stopped, true, 1), "{v:#?}");
    // Con otra en marcha, recoger la primera apagaría lo de la segunda.
    let b = go();
    fs::create_dir(&flag).unwrap();
    assert!(clean(&a).unwrap_err().contains("en marcha otra vez"));
    stop(&b);
    assert!(!finish(&b).can_clean);
    // Y al revés: la que empieza mientras se recoge espera a que se termine de apagar.
    let collects = {
        let a = a.clone();
        thread::spawn(move || clean(&a))
    };
    let began = Instant::now();
    while !run::collecting(&id) {
        assert!(began.elapsed().as_secs() < 20);
        thread::sleep(Duration::from_millis(5));
    }
    assert!(cleaning(), "cerrar Maestro ahora la dejaría a medias");
    let c = go();
    collects.join().unwrap().unwrap();
    let said = |what: &str, run: &str| format!("{what} {run}");
    assert_eq!(
        lines(&notes),
        [said("encender", &a), said("encender", &b), said("apagar", &b), said("apagar", &a), said("encender", &c)]
    );
    // Recogida: ya no dice que quedó algo.
    let v = view(&a).unwrap();
    assert_eq!((v.state, v.can_clean, v.notes.len()), (State::Stopped, false, 0), "{v:#?}");
    stop(&c);
    finish(&c);
}

#[test]
fn al_recoger_no_se_inventan_valores_ni_se_hereda_lo_de_otra() {
    let dir = place("valores");
    let notes = dir.join("notas.txt");
    let last = |id: &str, folder: &str| Step {
        dir: folder.into(),
        ..step("Borrar", "anotar", &[("ARCHIVO", &notes.to_string_lossy()), ("TEXTO", &format!("borrar {{{id}}}"))])
    };
    let r = |id: &str, folder: &str| Routine {
        name: "Contenedores".into(),
        folder: Some(dir.clone()),
        controls: vec![control(id, ControlKind::Text, "el-compartido")],
        steps: vec![step("Crear", "durar", &[("MS", "1")])],
        finally: vec![last(id, folder)],
        ..Routine::default()
    };
    let id = save(r("uno", "falta")).unwrap();
    let run = finish(&start(&id, with(&[("uno", "el-de-hoy")])).unwrap()).id;
    // Editada como texto, la opción es otra: no se sabe cuánto valía, y el valor inicial borraría el compartido.
    save(Routine { id: id.clone(), ..r("dos", "") }).unwrap();
    let e = clean(&run).unwrap_err();
    assert!(e.contains("«Opción dos»") && lines(&notes).is_empty(), "{e}");
    // Alguien borra el archivo a mano y crea otra que se llama igual: lo pendiente no es suyo.
    fs::remove_file(get_file(&id).unwrap()).unwrap();
    let other = save(r("uno", "")).unwrap();
    assert_ne!(other, id);
    assert_eq!(finish(&start(&other, Setup::default()).unwrap()).state, State::Done);
    assert_eq!((lines(&notes), view(&run).unwrap().can_clean), (vec!["borrar el-compartido".into()], true));
    forget(&run).unwrap();
}

/// Tal como lo escribía Maestro antes de esta versión. Si un campo nuevo no se puede echar en falta, esto deja de leerse.
#[test]
fn un_historial_de_antes_se_lee_se_recoge_y_se_descarta() {
    let dir = place("historial-antiguo");
    let id =
        save(Routine { name: "De antes".into(), steps: vec![step("x", "durar", &[])], ..Routine::default() }).unwrap();
    let at = |run: &str| store::home().join("rutinas/historial").join(run);
    let put = |run: &str, view: &str| {
        fs::create_dir_all(at(run)).unwrap();
        fs::write(at(run).join("ejecucion.json"), view).unwrap();
        let (notes, exe) = (dir.join("notas.txt"), env::current_exe().unwrap());
        let left = serde_json::json!({
            "routine": {"name": "De antes", "folder": dir, "steps": [{"label": "x", "cmd": ["x"]}], "finally": [{
                "label": "Cerrar",
                "cmd": [exe, HELPER[0], HELPER[1], HELPER[2], HELPER[3]],
                "env": {"HACER": "anotar", "ARCHIVO": notes, "TEXTO": "cerrado {modo}"},
            }]},
            "vars": {"modo": "demo", "carpeta": dir, "datos": dir.join("datos"), "ejecucion": run},
            "dir": dir, "data": dir.join("datos"), "external": false, "began": true, "tried": true,
        });
        fs::write(at(run).join("pendiente.json"), left.to_string()).unwrap();
    };
    let step = |label: &str, state: &str, last: bool| {
        format!(
            r#"{{"label":"{label}","kind":"run","state":"{state}","detail":"","started":1,"ended":2,"last":{last}}}"#
        )
    };
    let steps = [step("Comprobar", "done", false), step("x", "done", false), step("Cerrar", "failed", true)].join(",");
    let view_of = |run: &str| {
        format!(
            r#"{{"id":"{run}","routine":"{id}","name":"De antes","icon":"","state":"done","started":1,"ended":2,"version":null,
            "setup":{{"source":null,"values":{{"modo":"demo"}}}},"chosen":[["Modo","demo"]],"ports":{{}},"steps":[{steps}],
            "notes":["No pude recogerlo todo. «Cerrar» no terminó bien"],"links":[],"problem":null,"question":null}}"#
        )
    };
    let [old, broken] = ["19700101-000001-a", "19700101-000002-b"];
    put(old, &view_of(old));
    put(broken, "{ esto no se entiende");
    let v = view(old).expect("una ejecución guardada antes se lee");
    assert_eq!((v.state, v.can_clean), (State::Unfinished, true));
    // Si se cortó mientras se recogía, el paso no sigue «en curso».
    fs::write(at(old).join("ejecucion.json"), view_of(old).replace("\"failed\"", "\"running\"")).unwrap();
    assert_eq!(view(old).unwrap().steps[2].state, Mark::Stopped);
    save(Routine { controls: vec![control("modo", ControlKind::Text, "otro")], ..get(&id).unwrap() }).unwrap();
    clean(old).unwrap_or_else(|e| panic!("{e}"));
    let v = view(old).unwrap();
    assert_eq!((v.state, v.can_clean, v.notes.len()), (State::Done, false, 0), "{v:#?}");
    // Una que no se entiende no se puede recoger, pero sí quitar.
    assert!(view(broken).is_none() && clean(broken).is_err());
    forget(broken).unwrap();
    assert!(!at(broken).exists() && forget("no-existe").is_err() && forget("../memoria").is_err());
}

// --- Leer, guardar y eliminar ---

#[test]
fn una_que_no_se_entiende_no_da_paso_a_otra_ni_deja_contrasenas() {
    use crate::{Thing, detect};
    place("ilegibles");
    let one = |name: &str| {
        let controls = vec![control("clave", ControlKind::Secret, ""), control("sitio", ControlKind::Text, "")];
        save(Routine { name: name.into(), controls, steps: vec![step("a", "fallar", &[])], ..Routine::default() })
            .unwrap()
    };
    let (id, other) = (one("Zurdo qy"), one("Zurdo qy que lo borra todo"));
    set_secret(&id, "clave", Some("inventada-1")).unwrap();
    let path = get_file(&id).unwrap();
    let whole = fs::read_to_string(&path).unwrap();
    let odd = whole.replacen("\"steps\"", "\"del_futuro\": 1, \"steps\"", 1);
    for (text, name) in [(odd.as_str(), "Zurdo qy"), (&whole[..whole.len() - 9], &*id), ("", &*id)] {
        // En el mismo segundo la carpeta puede no parecer cambiada: se cambia algo en ella.
        fs::write(&path, text).unwrap();
        for t in ["rutina Zurdo qy", &format!("rutina {id}"), &format!("rutina id:{id}")] {
            let Thing::Routine { id: found, name: said, .. } = detect(t) else { panic!("{t}: {:?}", detect(t)) };
            assert_eq!((&*found, &*said), (&*id, name), "{t}");
        }
        assert!(start(&id, Setup::default()).is_err());
    }
    // Eliminarla sin poder quitar su contraseña la dejaría guardada para siempre.
    for text in [&whole, &odd, &whole[..whole.len() - 9].to_string()] {
        fs::write(&path, text).unwrap();
        vault::STUCK.lock().unwrap().push(format!("{id}/clave"));
        let e = delete(&id).unwrap_err();
        vault::STUCK.lock().unwrap().retain(|k| !k.starts_with(&id));
        assert!(e.contains("No la eliminé") && path.exists(), "{e}");
        assert_eq!(vault::get(&id, "clave").as_deref(), Some("inventada-1"));
    }
    delete(&id).unwrap();
    assert_eq!((path.exists(), vault::get(&id, "clave")), (false, None));
    // Sin contraseñas no hace falta el almacén.
    let mut r = get(&other).unwrap();
    r.controls.remove(0);
    save(r).unwrap();
    vault::SEALED.lock().unwrap().push(format!("{other}/sitio"));
    delete(&other).unwrap();
    vault::SEALED.lock().unwrap().retain(|k| !k.starts_with(&other));
}

#[test]
fn lo_que_recordaba_y_no_se_entiende_se_aparta() {
    place("memoria-rara");
    let r =
        Routine { name: "Memoria rara".into(), steps: vec![step("a", "durar", &[("MS", "1")])], ..Routine::default() };
    let id = save(r).unwrap();
    let at = store::home().join(memory_file(&id));
    let odd = r#"{"favorite":true,"last":{"source":{"from":"etiqueta","name":"v2"}},"presets":[{"name":"Casa"}]}"#;
    fs::create_dir_all(at.parent().unwrap()).unwrap();
    for n in 1..=2 {
        fs::write(&at, odd).unwrap();
        // Ejecutarla no toca lo que recuerda.
        assert_eq!(finish(&start(&id, Setup::default()).unwrap()).state, State::Done);
        assert_eq!(fs::read_to_string(&at).unwrap(), odd);
        remember(&id, |m| m.favorite = true).unwrap();
        assert!(memory(&id).favorite && memory(&id).presets.is_empty());
        assert_eq!(store::read(&aside_file(&id, n)), odd);
    }
    // Si ni se puede leer, no se escribe encima.
    fs::remove_file(&at).unwrap();
    fs::create_dir(&at).unwrap();
    assert!(remember(&id, |m| m.favorite = false).unwrap_err().contains("No pude leer"));
    fs::remove_dir(&at).unwrap();
}

#[test]
fn una_condicion_que_nunca_se_cumple_no_se_guarda() {
    place("condiciones");
    let list = Control {
        options: ["dev", "prod"].map(|v| Choice { value: v.into(), label: v.to_uppercase() }).into(),
        ..control("entorno", ControlKind::Choice, "")
    };
    let r = |control: &str, is: &str| Routine {
        name: "Condiciones".into(),
        controls: vec![switch("copia", true), list.clone(), super::tests::control("clave", ControlKind::Secret, "")],
        steps: vec![Step {
            when: vec![When { control: control.into(), is: is.into() }],
            ..step("Copiar", "durar", &[("MS", "1")])
        }],
        ..Routine::default()
    };
    for (control, is) in [("copia", "sí"), ("copia", ""), ("entorno", "pruebas"), ("clave", "inventada")] {
        let bad = r(control, is);
        // Se puede leer, para no perder una que ya estaba guardada así, pero no guardar ni dar por buena.
        assert!(parse(&text(&bad)).is_ok() && bad.check().is_ok(), "{control}");
        for e in [save(bad.clone()).unwrap_err(), arrive(&text(&bad)).unwrap().problem.unwrap()] {
            assert!(e.contains("«Copiar»"), "{e}");
        }
    }
    let id = save(r("entorno", "prod")).unwrap();
    // Una configuración con un valor que ya no está en la lista no cambia de sitio sin decirlo.
    set_secret(&id, "clave", Some("inventada")).unwrap();
    let v = finish(&start(&id, with(&[("entorno", "pruebas")])).unwrap());
    assert!(v.notes.iter().any(|n| n.contains("«pruebas»") && n.contains("«DEV»")), "{:?}", v.notes);
    // Un valor inicial que no sirve se quita y se dice.
    let odd = text(&r("copia", "true")).replace(r#""default": "true""#, r#""default": "sí""#);
    let a = arrive(&odd).unwrap();
    assert!(a.notes.iter().any(|n| n.contains("«sí»") && n.contains("«Opción copia»")), "{:?}", a.notes);
    assert_eq!(a.routine.controls[0].default, "");
}

#[test]
fn una_contrasena_en_una_condicion_no_viaja() {
    place("condicion-secreta");
    let when = |control: &str, is: &str| vec![When { control: control.into(), is: is.into() }];
    let mut r = Routine {
        name: "Condición secreta".into(),
        controls: vec![control("clave", ControlKind::Secret, ""), control("pin", ControlKind::Text, "")],
        steps: vec![
            Step { when: when("pin", "4821"), ..step("a", "durar", &[]) },
            Step { when: when("pin", ""), ..step("b", "durar", &[]) },
        ],
        ..Routine::default()
    };
    let id = save(r.clone()).unwrap();
    // Una guardada antes, con la contraseña comparada a la vista.
    let path = get_file(&id).unwrap();
    r.steps[1].when = when("clave", "Inventada77");
    fs::write(&path, text(&r)).unwrap();
    let e = export(&id, false, &[]).unwrap();
    assert!(!e.text.contains("4821") && !e.text.contains("Inventada77"), "{}", e.text);
    assert!(e.notes.iter().any(|n| n.contains("tendrá que corregirla")), "{:?}", e.notes);
}

#[test]
fn una_opcion_no_le_cambia_la_casa_a_maestro() {
    let notes = place("casa").join("notas.txt");
    let ask = |what: &str| step(what, "ver", &[("ARCHIVO", &notes.to_string_lossy()), ("CUAL", what)]);
    let r = Routine {
        name: "Con casa".into(),
        controls: vec![control("home", ControlKind::Text, "otro sitio"), control("sitio", ControlKind::Text, "aquí")],
        steps: vec![
            ask("MAESTRO_HOME"),
            ask("MAESTRO_SITIO"),
            step("Marcador", "anotar", &[("ARCHIVO", &notes.to_string_lossy()), ("TEXTO", "{home}")]),
        ],
        ..Routine::default()
    };
    let v = finish(&start(&save(r).unwrap(), Setup::default()).unwrap());
    assert_eq!(v.state, State::Done, "{v:#?}");
    let mine = env::var("MAESTRO_HOME").unwrap_or("(no está)".into());
    assert_eq!(lines(&notes), [&*mine, "aquí", "otro sitio"]);
}

#[test]
fn otra_carpeta_de_datos_usa_otras_contrasenas() {
    let dir = place("casas");
    // La de siempre conserva el nombre con el que ya se guardaron.
    assert_eq!(credential(None, "web", "clave"), "web/clave");
    assert_eq!(credential(Some("".into()), "web", "clave"), "web/clave");
    let of = |p: PathBuf| credential(Some(p.into()), "web", "clave");
    assert!(of(dir.join("a")).ends_with("/web/clave") && of(dir.join("a")) != of(dir.join("b")));
    // Escrita de otra forma, y antes o después de existir, es la misma.
    let before = of(dir.join("a"));
    fs::create_dir(dir.join("a")).unwrap();
    assert_eq!(
        (of(dir.join("a")), of(dir.join("a").join(".")), of(dir.join("a/../a"))),
        (before.clone(), before.clone(), before)
    );
}

#[test]
fn quitar_una_opcion_y_dar_su_nombre_a_otra_no_las_confunde() {
    let notes = place("rotar").join("notas.txt");
    let env = [("ARCHIVO", &*notes.to_string_lossy()), ("TEXTO", "{token_nuevo} {sitio_nuevo}")];
    let names = ["token", "token_nuevo"].map(|c| control(c, ControlKind::Secret, ""));
    let places = ["sitio", "sitio_nuevo"].map(|c| control(c, ControlKind::Text, ""));
    let r = Routine {
        name: "Rotar".into(),
        controls: names.into_iter().chain(places).collect(),
        steps: vec![step("Usar", "anotar", &env)],
        ..Routine::default()
    };
    let id = save(r).unwrap();
    set_secret(&id, "token", Some("revocado")).unwrap();
    set_secret(&id, "token_nuevo", Some("vigente")).unwrap();
    remember(&id, |m| m.last = with(&[("sitio", "viejo"), ("sitio_nuevo", "bueno")])).unwrap();
    let mut r = get(&id).unwrap();
    r.controls = vec![control("token", ControlKind::Secret, ""), control("sitio", ControlKind::Text, "")];
    r.steps[0].env.insert("TEXTO".into(), "{token} {sitio}".into());
    let map = [("token", ""), ("sitio", ""), ("token_nuevo", "token"), ("sitio_nuevo", "sitio")];
    save_renamed(r.clone(), &map.map(|(a, b)| (a.to_string(), b.to_string())).into()).unwrap();
    assert_eq!((vault::get(&id, "token").as_deref(), vault::get(&id, "token_nuevo")), (Some("vigente"), None));
    assert_eq!(finish(&start(&id, memory(&id).last).unwrap()).state, State::Done);
    assert_eq!(lines(&notes), ["vigente bueno"]);
    // Quitar una y añadir otra que se llama igual: la nueva empieza vacía.
    save_renamed(r, &[("token".to_string(), String::new()), ("sitio".into(), String::new())].into()).unwrap();
    assert_eq!((vault::get(&id, "token"), memory(&id).last.values.len()), (None, 0));
}

// --- Lo que encontró la revisión independiente ---

/// Todo lo que queda escrito de una ejecución.
fn written(run: &str) -> String {
    let past = store::home().join("rutinas/historial").join(run);
    fs::read_dir(past).unwrap().map(|f| fs::read_to_string(f.unwrap().path()).unwrap_or_default()).collect()
}

#[test]
fn una_contrasena_dentro_de_un_texto_mas_largo_no_viaja() {
    place("alimenta-dentro");
    let make = |name: &str, s: Step| {
        let controls = vec![
            control("dato", ControlKind::Text, "Ejemplo4763"),
            control("sitio", ControlKind::Text, "servidor-comun"),
        ];
        get(&save(Routine { name: name.into(), controls, steps: vec![s], ..Routine::default() }).unwrap()).unwrap()
    };
    let script = |program: &str, text: &str| Step {
        label: "P".into(),
        cmd: vec![program.into()],
        script: text.into(),
        ..Step::default()
    };
    let taken = [
        ("python", r#"abrir(f"postgres://ana:{os.environ['MAESTRO_DATO']}@{os.environ['MAESTRO_SITIO']}/bd")"#),
        ("python", r#"abrir("postgres://ana:" + os.getenv("MAESTRO_DATO") + "@" + os.getenv("MAESTRO_SITIO"))"#),
        ("node", "abrir(`postgres://ana:${process.env.MAESTRO_DATO}@${process.env.MAESTRO_SITIO}/bd`)"),
        ("powershell", r#"abrir "postgres://ana:$($env:MAESTRO_DATO)@$($env:MAESTRO_SITIO)/bd""#),
    ];
    for (n, (program, text)) in taken.iter().enumerate() {
        let r = make(&format!("Dentro {n}"), script(program, text));
        assert_eq!(share::secretive(&r), ["dato"], "{text}");
        let e = export(&r.id, false, &[]).unwrap();
        assert!(!e.text.contains("Ejemplo4763") && e.text.contains("servidor-comun"), "{text}: {}", e.text);
    }
    // Puesta con un formato no se puede seguir: se avisa, y al código de fuera no se le da.
    let r = make("Formato", script("python", "d = os.environ['MAESTRO_DATO']\nabrir('postgres://ana:%s@casa' % d)"));
    assert_eq!(share::secretive(&r), ["dato"]);
    let notes = export(&r.id, false, &[]).unwrap().notes;
    assert!(notes.iter().any(|n| n.contains("Aquí se usan contraseñas")), "{notes:?}");
    // Con el marcador de una contraseña no hay duda, y lo demás de ese paso sigue siendo tuyo.
    let cmd = |c: &[&str]| c.iter().map(|c| c.to_string()).collect::<Vec<_>>();
    let mut r = make("Bien puesta", Step { label: "P".into(), cmd: cmd(&["programa"]), ..Step::default() });
    r.controls.push(control("clave", ControlKind::Secret, ""));
    r.steps[0].cmd = cmd(&["programa", "postgres://ana:{clave}@casa", "{sitio}"]);
    save(r.clone()).unwrap();
    assert_eq!((share::secretive(&r), export(&r.id, false, &[]).unwrap().notes), (Vec::<String>::new(), Vec::new()));
}

#[test]
fn una_credencial_de_verdad_no_viaja_aunque_solo_sea_uno_de_sus_valores() {
    place("inconfundible");
    let known = format!("ghp_{}", "aB3dE5gH7jK9".repeat(3));
    // En una que se llama como una contraseña, y en otra que acaba siendo una.
    for (id, name) in [("token", "TOKEN"), ("dato", "DB_PASSWORD")] {
        let env = [(name.to_string(), format!("{{{id}}}"))].into();
        let steps = vec![Step { label: "P".into(), cmd: vec!["programa".into()], env, ..Step::default() }];
        let controls = vec![control(id, ControlKind::Text, "demo")];
        let r = save(Routine { name: format!("Inconfundible {id}"), controls, steps, ..Routine::default() }).unwrap();
        remember(&r, |m| m.last = with(&[(id, &known)])).unwrap();
        for keep in [vec![], vec![0], vec![0, 1, 2]] {
            let e = export(&r, true, &keep).unwrap();
            assert!(!e.text.contains(&known), "{id} {keep:?}: {}", e.text);
        }
    }
    // Una condición sobre un texto que acaba en una contraseña también la dice, aunque el texto empiece vacío.
    let env = [("DB_PASSWORD".to_string(), "{dato}".to_string())].into();
    let when = vec![When { control: "dato".into(), is: "Ejemplo4763".into() }];
    let steps = vec![Step { label: "P".into(), cmd: vec!["programa".into()], env, when, ..Step::default() }];
    let controls = vec![control("dato", ControlKind::Text, "")];
    let r = save(Routine { name: "Condición".into(), controls, steps, ..Routine::default() }).unwrap();
    let e = export(&r, false, &[]).unwrap();
    assert!(!e.text.contains("Ejemplo4763") && !e.taken.is_empty(), "{}", e.text);
}

#[test]
fn lo_que_valia_se_olvida_venga_de_donde_venga() {
    let notes = place("olvidar").join("notas.txt");
    let options =
        ["ficticio-1", "ficticio-2"].map(|v| Choice { value: v.into(), label: v.replace("ficticio", "opción") });
    let env = [("ARCHIVO", &*notes.to_string_lossy()), ("TEXTO", "va {dato}")];
    let make = |name: &str, c: Control| Routine {
        name: name.into(),
        controls: vec![c],
        steps: vec![step("Usar", "anotar", &env)],
        ..Routine::default()
    };
    let list = Control { options: options.to_vec(), ..control("dato", ControlKind::Choice, "ficticio-1") };
    let kinds = [
        ("Lista", list),
        ("Carpeta", control("dato", ControlKind::Folder, "")),
        ("Texto", control("dato", ControlKind::Text, "")),
    ];
    for (name, c) in kinds {
        for replace in [false, true] {
            let r = make(&format!("Olvidar {name} {replace}"), c.clone());
            let id = save(r.clone()).unwrap();
            let run = finish(&start(&id, with(&[("dato", "ficticio-2")])).unwrap()).id;
            assert!(written(&run).contains("ficticio-2"));
            let new = Routine { id: id.clone(), controls: vec![control("dato", ControlKind::Secret, "")], ..r };
            if replace {
                // La versión nueva llega en un archivo, y con otro nombre para la opción.
                let mut new = new;
                new.controls[0].id = "clave".into();
                new.steps[0].env.insert("TEXTO".into(), "va {clave}".into());
                let names = [("dato".to_string(), "clave".to_string())].into();
                share::receive_renamed(new, None, &BTreeMap::new(), Some(&id), &names).unwrap();
            } else {
                save(new).unwrap();
            }
            let left = written(&run) + &store::read(&memory_file(&id));
            assert!(!left.contains("ficticio-2"), "{name} {replace}: {left}");
        }
    }
}

#[test]
fn corregir_una_que_dejo_algo_no_repite_ni_mezcla() {
    let notes = place("corregir").join("notas.txt");
    let note =
        |label: &str, text: &str| step(label, "anotar", &[("ARCHIVO", &notes.to_string_lossy()), ("TEXTO", text)]);
    let r = Routine {
        name: "Corregir".into(),
        controls: vec![control("sitio", ControlKind::Text, "defecto"), control("clave", ControlKind::Secret, "")],
        steps: vec![step("Crear", "durar", &[("MS", "1")])],
        finally: vec![
            note("Enviar", "envío {sitio}"),
            Step { env: [("PASE".to_string(), "{clave}".to_string())].into(), ..step("Cerrar", "fallar", &[]) },
        ],
        ..Routine::default()
    };
    let id = save(r).unwrap();
    set_secret(&id, "clave", Some("inventada-1")).unwrap();
    let run = finish(&start(&id, with(&[("sitio", "x")])).unwrap()).id;
    assert_eq!(lines(&notes), ["envío x"]);
    // Cambiar el nombre de una opción no hace que se envíe otra vez lo que ya se envió.
    let mut r = get(&id).unwrap();
    r.controls[0].id = "lugar".into();
    r.finally[0] = note("Enviar", "envío {lugar}");
    save_renamed(r.clone(), &[("sitio".to_string(), "lugar".to_string())].into()).unwrap();
    assert!(clean(&run).is_err());
    assert_eq!(lines(&notes), ["envío x"]);
    // Sin la contraseña que necesita el paso que falta, no se hace a medias.
    let env = [("ARCHIVO", &*notes.to_string_lossy()), ("TEXTO", "clave {clave}")];
    r.finally[1] = Step { label: "Cerrar".into(), ..step("Cerrar", "anotar", &env) };
    save(r.clone()).unwrap();
    set_secret(&id, "clave", None).unwrap();
    assert!(clean(&run).unwrap_err().contains("Opción clave"));
    assert!(view(&run).unwrap().can_clean && lines(&notes).len() == 1);
    set_secret(&id, "clave", Some("inventada-1")).unwrap();
    // Y mientras se recoge no se le cambian los nombres.
    r.finally.push(step("Despacio", "durar", &[("MS", "1500")]));
    save(r.clone()).unwrap();
    let cleaning = {
        let run = run.clone();
        thread::spawn(move || clean(&run))
    };
    let began = Instant::now();
    while !run::collecting(&id) {
        assert!(began.elapsed().as_secs() < 20);
        thread::sleep(Duration::from_millis(5));
    }
    r.controls[0].id = "otro".into();
    r.finally[0] = note("Enviar", "envío {otro}");
    let names = [("lugar".to_string(), "otro".to_string())].into();
    assert!(save_renamed(r.clone(), &names).unwrap_err().contains("recogiendo"));
    cleaning.join().unwrap().unwrap();
    save_renamed(r, &names).unwrap();
    assert_eq!(lines(&notes), ["envío x", "clave inventada-1"]);
    assert_eq!(view(&run).unwrap().setup, with(&[("otro", "x")]));
}

#[test]
fn recoger_a_medias_con_los_pasos_corregidos_no_da_nada_por_hecho() {
    let dir = place("recoger-cortado");
    let (notes, off) = (dir.join("notas.txt"), dir.join("apagado"));
    let note = step("Avisar", "anotar", &[("ARCHIVO", &notes.to_string_lossy()), ("TEXTO", "aviso")]);
    let script = format!("duerme 2500|escribe {}=sí", off.join("ya").to_string_lossy());
    let slow = step("Apagar", "guion", &[("ARCHIVO", &dir.join("veces").to_string_lossy()), ("GUION", &script)]);
    let r = Routine {
        name: "Recoger cortado".into(),
        folder: Some(dir.clone()),
        steps: vec![step("Crear", "durar", &[("MS", "1")])],
        finally: vec![Step { dir: "falta".into(), ..slow.clone() }],
        ..Routine::default()
    };
    let id = save(r.clone()).unwrap();
    let old = finish(&start(&id, Setup::default()).unwrap()).id;
    // Como si Maestro se hubiera cortado antes de intentar recogerla.
    let file = store::home().join("rutinas/historial").join(&old).join("pendiente.json");
    let text = fs::read_to_string(&file).unwrap();
    fs::write(&file, text.replace("\"tried\":true", "\"tried\":false").replace("\"dir\":\"falta\",", "")).unwrap();
    // Se añade otro paso delante. La siguiente ejecución empieza por recoger la anterior, y se detiene a mitad.
    save(Routine { id: id.clone(), finally: vec![note, slow], ..r }).unwrap();
    let next = start(&id, Setup::default()).unwrap();
    until(&next, "recoger", |_| lines(&dir.join("veces")).len() == 1);
    stop(&next);
    finish(&next);
    let _ = clean(&old);
    assert!(off.join("ya").exists(), "{:#?}", view(&old));
}

#[test]
fn quien_escribe_encima_obliga_a_rehacer() {
    let (dir, repo) = alone("encima");
    let make = |label: &str, inputs: bool, script: &str| Step {
        inputs: if inputs { vec!["deps.lock".into()] } else { Vec::new() },
        outputs: vec!["deps".into()],
        ..step(label, "guion", &[("ARCHIVO", &dir.join("veces").to_string_lossy()), ("GUION", script)])
    };
    let only = |s: Step| Step { when: vec![When { control: "pide".into(), is: "true".into() }], ..s };
    let (crear, instalar) =
        (|v: &str| format!("escribe deps/python={v}|escribe deps/paquete=vacío"), "escribe deps/paquete=puesto");
    let go = |name: &str, steps: Vec<Step>, turns: &[&str]| {
        let notes = dir.join(format!("{name}.txt"));
        let steps = steps.into_iter().chain([see("Usar", &notes, "deps/paquete")]).collect();
        let r = Routine {
            name: name.into(),
            repo: Some(repo.clone()),
            controls: vec![switch("pide", false)],
            steps,
            ..Routine::default()
        };
        let id = save(r).unwrap();
        for t in turns {
            let v = finish(&start(&id, Setup { values: with(&[("pide", t)]).values, ..local("main", false) }).unwrap());
            assert_eq!(v.state, State::Done, "{v:#?}");
        }
        (id, lines(&notes))
    };
    // Uno que se repite siempre y vacía la carpeta, o que la vacía solo cuando se pide.
    let (id, said) = go(
        "Vaciar siempre",
        vec![make("Crear", false, &crear("3.12")), make("Instalar", true, instalar)],
        &["false"; 2],
    );
    assert_eq!(said, ["puesto"; 2]);
    let mut r = get(&id).unwrap();
    r.steps[0].env.insert("GUION".into(), crear("3.13"));
    save(r).unwrap();
    assert_eq!(finish(&start(&id, local("main", false)).unwrap()).state, State::Done);
    assert_eq!(lines(&dir.join("Vaciar siempre.txt")), ["puesto"; 3]);
    let steps = vec![only(make("Crear", false, &crear("3"))), make("Instalar", true, instalar)];
    assert_eq!(go("Vaciar si se pide", steps, &["false", "true"]).1, ["puesto"; 2]);
    // Lo que puso encima una opción que ya se apagó, sepa Maestro o no de qué depende.
    for inputs in [true, false] {
        let steps = vec![make("Instalar", true, instalar), only(make("Beta", inputs, "escribe deps/paquete=beta"))];
        assert_eq!(go(&format!("Encima {inputs}"), steps, &["true", "false", "false"]).1, ["beta", "puesto", "puesto"]);
    }
    // Un archivo de `inputs` que no existe no deja enterarse de los cambios, y hay que decirlo.
    let bad = Step { inputs: vec!["Deps.lok".into()], ..make("Instalar", true, instalar) };
    let id = go("Mal escrito", vec![bad], &["false"]).0;
    let v = finish(&start(&id, local("main", false)).unwrap());
    assert!(v.notes.iter().any(|n| n.contains("«Deps.lok»") && n.contains("«Instalar»")), "{:?}", v.notes);
}

#[test]
fn los_servicios_no_se_estorban() {
    let dir = place("estorbar");
    let go = |name: &str, steps: Vec<Step>| {
        let r = Routine { name: name.into(), folder: Some(dir.clone()), steps, ..Routine::default() };
        start(&save(r).unwrap(), Setup::default()).unwrap()
    };
    let serve = |label: &str, script: &str, more: Step| {
        let base = step(label, "guion", &[("ARCHIVO", &dir.join(label).to_string_lossy()), ("GUION", script)]);
        Step { kind: Kind::Serve, cmd: base.cmd, env: base.env, label: base.label, ..more }
    };
    let again = |limit| Step { retries: 1, limit, ..Step::default() };
    let times = |label: &str| lines(&dir.join(label)).len();
    // Cerrar una ventana mientras se reabre otro servicio sigue siendo cerrar una ventana.
    let closes = Step { kind: Kind::Serve, ..step("Ventana", "durar", &[("MS", "4500")]) };
    let a = go("Se cierra una ventana", vec![serve("A", "duerme 3000|falla;duerme 60000", again(0)), closes]);
    // Lo que tarda en volver uno no se descuenta de la paciencia del que está arrancando.
    let says = Step { ready: "dice:listo".into(), limit: 4, ..Step::default() };
    let slow = serve("C", "duerme 2500|di listo|duerme 60000", says);
    let b = go("Se gasta la paciencia", vec![serve("B", "duerme 2500|falla;duerme 60000", again(0)), slow]);
    // Uno que cae pronto y se descubre tarde, porque una copia no los vigila, se reabre igual.
    let big = dir.join("grande");
    fs::create_dir(&big).unwrap();
    // Los bastantes para que copiarlos dure más de tres segundos, sea como sea el disco.
    let start = Instant::now();
    let mut files = 0;
    while files < 1500 || start.elapsed().as_millis() < 3500 {
        fs::write(big.join(files.to_string()), "x").unwrap();
        files += 1;
    }
    let copy =
        Step { kind: Kind::Copy, label: "Copiar".into(), from: "grande".into(), to: "copia".into(), ..Step::default() };
    let c = go("Se descubre tarde", vec![serve("D", "duerme 1800|falla;duerme 60000", again(3)), copy]);
    let up = |run: &str, ok: &dyn Fn(&RunView) -> bool| {
        let v = until(run, "seguir en marcha", |v| v.state.over() || (v.state == State::Ready && ok(v)));
        assert_eq!(v.state, State::Ready, "{v:#?}");
        stop(run);
        finish(run);
    };
    up(&a, &|v| state(v, "Ventana") == Mark::Done && state(v, "A") == Mark::Ready && times("A") == 2);
    up(&b, &|_| times("B") == 2);
    up(&c, &|_| times("D") == 2);
}

#[test]
fn el_registro_no_ensena_media_contrasena_ni_confunde_la_orden() {
    let dir = place("registro");
    let repo = dir.join("app");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    // En una sola línea larguísima, como un JSON sin saltos, el corte puede caer en mitad de la contraseña.
    let script = format!("di {}{{clave}} fin", "x".repeat(7980));
    let long = step("Volcar", "guion", &[("ARCHIVO", &dir.join("v").to_string_lossy()), ("GUION", &script)]);
    // Y el corte de una letra de dos bytes no estropea el resto: `é` empieza justo en el último que cabe.
    let odd = step(
        "Acentos",
        "guion",
        &[("ARCHIVO", &dir.join("w").to_string_lossy()), ("GUION", &format!("di é{}é", "x".repeat(7997)))],
    );
    let cmd = ["git", "rev-parse", "--verify", "--quiet", "no\nexiste"].map(String::from).to_vec();
    let quiet = Step { label: "Callado".into(), cmd, ..Step::default() };
    let r = Routine {
        name: "Registro".into(),
        folder: Some(repo),
        controls: vec![control("clave", ControlKind::Secret, "")],
        steps: vec![long, odd, quiet],
        ..Routine::default()
    };
    let id = save(r).unwrap();
    set_secret(&id, "clave", Some("ClaveMuyPrivada-1234567890")).unwrap();
    let v = finish(&start(&id, Setup::default()).unwrap());
    let said = log(&v.id, 1);
    assert!(said.contains("xxx") && !said.contains("Clave"), "{}", said.lines().last().unwrap_or_default().len());
    let said = log(&v.id, 2);
    assert!(
        said.contains("éxxx") && !said.contains('Ã'),
        "{:?}",
        said.chars().filter(|c| !c.is_ascii()).collect::<String>()
    );
    // Lo que se cita como lo último que dijo es suyo, no un trozo de la orden.
    let why = v.problem.unwrap();
    assert!(why.contains("«Callado»") && !why.contains("Lo último que dijo"), "{why}");
}

#[test]
fn lo_que_anadiste_y_luego_renombraste_tambien_llega() {
    let (dir, repo) = alone("renombrado");
    let notes = dir.join("notas.txt");
    commit(&repo, "base.local", "ajuste largo para que se reconozca\nuno\ndos\n", "Ajuste");
    commit(&repo, ".gitignore", "*.local\n", "Ignorar");
    git(&repo, &["mv", "base.local", "nuevo.local"]);
    let steps = vec![see("Usar", &notes, "nuevo.local"), see("El de antes", &notes, "base.local")];
    let r = Routine { name: "Renombrado".into(), repo: Some(repo), steps, ..Routine::default() };
    assert_eq!(finish(&start(&save(r).unwrap(), local("main", true)).unwrap()).state, State::Done);
    let said = lines(&notes);
    assert!(said[0].starts_with("ajuste") && said.last().unwrap() == "(no está)", "{said:?}");
}

#[test]
fn lo_que_retocas_a_mano_se_ve_y_se_protege() {
    place("a-mano");
    let named = |name: &str| {
        let env = [("K".to_string(), "{clave}".to_string())].into();
        let steps = vec![Step { label: "P".into(), cmd: vec!["git".into()], env, ..Step::default() }];
        save(Routine {
            name: name.into(),
            controls: vec![control("clave", ControlKind::Secret, "")],
            steps,
            ..Routine::default()
        })
        .unwrap()
    };
    let (a, b) = (named("Retocada zq"), named("Otra zq"));
    assert_eq!(exact("retocada zq").len(), 1);
    // Cambiar el nombre dentro del archivo no toca la fecha de la carpeta.
    let path = get_file(&b).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    fs::write(&path, text.replace("Otra zq", "Retocada zq")).unwrap();
    assert_eq!(exact("retocada zq").len(), 2);
    // Una que dejó de valer sigue diciendo qué contraseñas guarda: al corregirla se podría perder una.
    set_secret(&a, "clave", Some("inventada")).unwrap();
    let path = get_file(&a).unwrap();
    fs::write(&path, fs::read_to_string(&path).unwrap().replace(r#""git""#, r#""git", "{nadie}""#)).unwrap();
    assert!(get(&a).is_err());
    assert_eq!(secrets(&a), ["clave"]);
}

#[test]
fn no_se_guarda_lo_que_haria_otra_cosa_sin_decirlo() {
    place("avisar");
    let copy = |to: &str| Step {
        kind: Kind::Copy,
        label: "Copiar".into(),
        from: "a".into(),
        to: to.into(),
        ..Step::default()
    };
    let r = |to: &str| Routine {
        name: "Mayúscula".into(),
        controls: vec![control("destino", ControlKind::Folder, "")],
        steps: vec![copy(to)],
        ..Routine::default()
    };
    // Con mayúscula no es un marcador: se copiaría en una carpeta llamada `{Destino}`.
    assert!(save(r("{Destino}/a")).unwrap_err().contains("{destino}"));
    for fine in ["{destino}/a", "{{Destino}}/a", "{Otra}/a"] {
        save(r(fine)).unwrap();
    }
    // Dos opciones de una lista que valen lo mismo son la primera, se elija la que se elija.
    let list = |options: &str| {
        format!(
            r#"{{"maestro":1,"name":"Lista","controls":[{{"id":"entorno","label":"Entorno","kind":"choice","options":[{options}]}}],"steps":[{{"label":"P","cmd":["git","{{entorno}}"]}}]}}"#
        )
    };
    let two = arrive(&list(r#"{"label":"Pruebas"},{"label":"Producción"}"#)).unwrap();
    assert!(two.problem.as_ref().unwrap().contains("«Entorno»"), "{:?}", two.problem);
    assert!(share::receive(two.routine, None, &BTreeMap::new(), None).is_err());
    assert!(save(parse(&list(r#"{"value":"x","label":"A"},{"value":"x","label":"B"}"#)).unwrap()).is_err());
    // Con una sola se puede guardar, pero quizá no era eso. Si el vacío está escrito, es a propósito.
    let one = arrive(&list(r#"{"value":"p","label":"Pruebas"},{"label":"Producción"}"#)).unwrap();
    assert!(one.problem.is_none() && one.notes.iter().any(|n| n.contains("«Producción»")), "{:?}", one.notes);
    let blank = arrive(&list(r#"{"value":"p","label":"Pruebas"},{"value":"","label":"Todas"}"#)).unwrap();
    assert!(blank.problem.is_none() && blank.notes.is_empty(), "{:?}", blank.notes);
}

#[test]
fn lo_que_se_contesta_al_importar_es_lo_que_se_usa() {
    let dir = place("contestar");
    let (old, new) = (dir.join("vieja"), dir.join("nueva"));
    [&old, &new].iter().for_each(|d| fs::create_dir(d).unwrap());
    let r = Routine {
        name: "Contestar".into(),
        folder: Some(dir.clone()),
        controls: vec![control("destino", ControlKind::Folder, ""), switch("borrar", true)],
        steps: vec![
            Step { kind: Kind::Open, label: "Abrir".into(), target: "{destino}".into(), ..Step::default() },
            Step {
                when: vec![When { control: "borrar".into(), is: "true".into() }],
                ..step("Borrar", "durar", &[("MS", "1")])
            },
        ],
        ..Routine::default()
    };
    // La carpeta de antes sigue existiendo aquí, así que solo se pregunta por la opción.
    let was = with(&[("destino", &old.to_string_lossy()), ("borrar", "false")]);
    let id = save(r).unwrap();
    remember(&id, |m| {
        (m.last, m.presets) = (was.clone(), vec![Preset { name: "Sin borrar".into(), setup: was.clone() }])
    })
    .unwrap();
    let mut a = arrive(&export(&id, true, &[]).unwrap().text).unwrap();
    a.memory.as_mut().unwrap().last = was.clone();
    let answers: BTreeMap<String, String> = [("@destino".to_string(), new.to_string_lossy().into_owned())].into();
    let last = |id: &str| memory(id).last.values["destino"].clone();
    let direct = share::receive(a.routine.clone(), a.memory.clone(), &answers, None).unwrap();
    // Y por el editor, que recibe la rutina ya contestada, cambiando allí el nombre de la otra opción.
    let (mut r, m) = settle(a.routine, a.memory, &answers).unwrap();
    r.controls[1].id = "vaciar".into();
    r.steps[1].when[0].control = "vaciar".into();
    let names: BTreeMap<String, String> = [("borrar".to_string(), "vaciar".to_string())].into();
    let edited = share::receive_renamed(r.clone(), m, &BTreeMap::new(), None, &names).unwrap();
    assert_eq!((last(&direct), last(&edited)), (new.to_string_lossy().into(), new.to_string_lossy().into()));
    // «No borrar» sigue siendo no borrar, también en la configuración guardada.
    let m = memory(&edited);
    assert_eq!((&*m.last.values["vaciar"], &*m.presets[0].setup.values["vaciar"]), ("false", "false"));
    // En lugar de una tuya, sin traer nada recordado: lo tuyo se conserva con el nombre nuevo.
    share::receive_renamed(r, None, &BTreeMap::new(), Some(&id), &names).unwrap();
    let m = memory(&id);
    assert_eq!((&*m.last.values["vaciar"], m.presets.len()), ("false", 1));
}

// --- Lo que encontró la segunda revisión ---

/// Un paso que instala: qué mira, dónde lo deja y qué hace.
fn install(dir: &Path, label: &str, input: &str, output: &str, script: &str) -> Step {
    Step {
        inputs: vec![input.into()],
        outputs: vec![output.into()],
        ..step(label, "guion", &[("ARCHIVO", &dir.join("veces").to_string_lossy()), ("GUION", script)])
    }
}

fn only(s: Step, control: &str, is: &str) -> Step {
    Step { when: vec![When { control: control.into(), is: is.into() }], ..s }
}

/// La ejecuta en `main` con esas opciones y dice cómo fue cada uno de esos pasos.
fn marks(id: &str, values: &[(&str, &str)], labels: &[&str]) -> Vec<Mark> {
    let v = finish(&start(id, Setup { values: with(values).values, ..local("main", false) }).unwrap());
    assert_eq!(v.state, State::Done, "{v:#?}");
    labels.iter().map(|l| state(&v, l)).collect()
}

#[test]
fn lo_que_puso_una_opcion_apagada_no_se_queda() {
    use Mark::{Done, Skipped};
    let (dir, repo) = alone("apagada");
    let notes = dir.join("notas.txt");
    let list = dir.join("lista.txt");
    fs::write(&list, "extra").unwrap();
    let make = |name: &str, controls: Vec<Control>, steps: Vec<Step>| {
        let _ = fs::remove_file(&notes);
        save(Routine { name: name.into(), repo: Some(repo.clone()), controls, steps, ..Routine::default() }).unwrap()
    };
    // Un instalador que no vacía su carpeta trabajaría encima de lo que ya no se pide.
    let base = install(&dir, "Instalar", "deps.lock", "deps", "escribe deps/base=1");
    let extra = install(&dir, "Extras", "deps.lock", "deps", "escribe deps/extra=beta");
    let steps = vec![base.clone(), only(extra, "pide", "true"), see("Usar", &notes, "deps/extra")];
    let id = make("Extras", vec![switch("pide", false)], steps);
    let run = |on: &str| marks(&id, &[("pide", on)], &["Instalar", "Extras"]);
    assert_eq!(
        ["false", "true", "true", "false", "false"].map(run),
        [[Done, Skipped], [Skipped, Done], [Skipped, Skipped], [Done, Skipped], [Skipped, Skipped]]
    );
    assert_eq!(lines(&notes), ["(no está)", "beta", "beta", "(no está)", "(no está)"]);
    // Igual entre dos alternativas.
    let all = install(&dir, "Todo", "deps.lock", "deps", "escribe deps/a=1|escribe deps/b=1");
    let some = install(&dir, "Mínimo", "deps.lock", "deps", "escribe deps/a=1");
    let steps = vec![only(all, "todo", "true"), only(some, "todo", "false"), see("Usar", &notes, "deps/b")];
    let id = make("Alternativas", vec![switch("todo", true)], steps);
    let _ = ["true", "false"].map(|on| marks(&id, &[("todo", on)], &[]));
    assert_eq!(lines(&notes), ["1", "(no está)"]);
    // O si el paso pasa a hacer otra cosa.
    let extra = |script| install(&dir, "Extras", "deps.lock", "deps", script);
    let look = see("Usar", &notes, "deps/uno");
    let id = make("Cambia", vec![], vec![base.clone(), extra("escribe deps/uno=1"), look.clone()]);
    marks(&id, &[], &[]);
    let steps = vec![base.clone(), extra("escribe deps/dos=1"), look];
    save(Routine { id: id.clone(), name: "Cambia".into(), repo: Some(repo.clone()), steps, ..Routine::default() })
        .unwrap();
    assert_eq!(marks(&id, &[], &["Instalar", "Extras"]), [Done, Done]);
    assert_eq!(lines(&notes), ["1", "(no está)"]);
    // Y si lo suyo depende de algo que trae otro paso, y por eso nunca se da por hecho.
    let bring = Step {
        kind: Kind::Copy,
        label: "Traer".into(),
        from: list.to_string_lossy().into(),
        to: "lista.txt".into(),
        ..Step::default()
    };
    let beta = install(&dir, "Beta", "lista.txt", "deps", "escribe deps/extra=beta");
    let steps = vec![base, bring, only(beta, "pide", "true"), see("Usar", &notes, "deps/extra")];
    let id = make("Traída", vec![switch("pide", false)], steps);
    let _ = ["true", "false"].map(|on| marks(&id, &[("pide", on)], &[]));
    assert_eq!(lines(&notes), ["beta", "(no está)"]);
    // El mismo paso escrito dos veces, porque hace falta con «web» y con «api», es el mismo.
    let twin =
        |is: &str| only(install(&dir, &format!("Instalar {is}"), "deps.lock", "deps", "escribe deps/x=1"), "modo", is);
    let id = make("Gemelos", vec![control("modo", ControlKind::Text, "web")], vec![twin("web"), twin("api")]);
    let run = |on: &str| marks(&id, &[("modo", on)], &[&format!("Instalar {on}")]);
    assert_eq!(["web", "web", "api"].map(run), [[Done], [Skipped], [Skipped]]);
}

#[test]
fn cambiar_lo_de_encima_no_rehace_lo_de_debajo() {
    use Mark::{Done, Skipped};
    let (dir, repo) = alone("capas");
    let notes = dir.join("notas.txt");
    commit(&repo, "esquema.txt", "1", "Esquema");
    let base = install(&dir, "Instalar", "deps.lock", "deps", "escribe deps/base=1");
    let mut layer = install(&dir, "Generar", "esquema.txt", "deps/.cliente", "escribe deps/.cliente/c=1");
    let make = |name: &str, layer: &Step| Routine {
        name: name.into(),
        repo: Some(repo.clone()),
        ports: [("db".to_string(), 0)].into(),
        steps: vec![base.clone(), layer.clone(), see("Usar", &notes, "deps/base")],
        ..Routine::default()
    };
    let both = ["Instalar", "Generar"];
    let id = save(make("Capas", &layer)).unwrap();
    // Se guardan dos copias de trabajo: la tercera versión ya usa una de ellas.
    for n in ["2", "3"] {
        assert_eq!(marks(&id, &[], &both), [Done, Done]);
        commit(&repo, "esquema.txt", n, "Otro esquema");
    }
    assert_eq!([(); 2].map(|()| marks(&id, &[], &both)), [[Skipped, Done], [Skipped, Skipped]]);
    // Al revés sí: lo de encima se hizo sobre algo que ya no está.
    commit(&repo, "deps.lock", "2", "Otras dependencias");
    assert_eq!([(); 2].map(|()| marks(&id, &[], &both)), [[Done, Done], [Skipped, Skipped]]);
    // Un puerto que cambia cada vez solo rehace el paso que lo usa.
    layer.env.insert("DIRECCION".into(), "http://localhost:{puerto.db}".into());
    let id = save(make("Capas con puerto", &layer)).unwrap();
    assert_eq!([(); 2].map(|()| marks(&id, &[], &both)), [[Done, Done], [Skipped, Done]]);
    assert_eq!(lines(&notes), ["1"; 8]);
}

#[test]
fn lo_que_se_recorto_tampoco_ensena_media_contrasena() {
    let dir = place("recortado");
    let say = |label: &str, n: usize, more: &str| {
        let script = format!("di {}{{dato}} fin{more}", "-".repeat(n));
        step(label, "guion", &[("ARCHIVO", &dir.join(label).to_string_lossy()), ("GUION", &script)])
    };
    let r = Routine {
        name: "Recortado".into(),
        controls: vec![control("dato", ControlKind::Text, "")],
        steps: vec![
            say("Detalle", 170, ""),
            Step { optional: true, retries: 1, ..say("Falla", 230, "|falla") },
            say("Larga", 7985, ""),
        ],
        ..Routine::default()
    };
    let id = save(r.clone()).unwrap();
    let run = finish(&start(&id, with(&[("dato", "ClaveMuyPrivada-1234567890")])).unwrap()).id;
    assert!(written(&run).contains("ClaveMuy"));
    save(Routine { id, controls: vec![control("dato", ControlKind::Secret, "")], ..r }).unwrap();
    let left = written(&run);
    let around = |i: usize| left[i..].chars().take(40).collect::<String>();
    assert!(!left.contains("Clave"), "{:?}", left.match_indices("Clave").map(|(i, _)| around(i)).collect::<Vec<_>>());
}

#[test]
fn quien_deja_de_escribir_no_se_ha_cerrado() {
    let Some(python) = ["python", "python3"].into_iter().find(|p| steps::locate(p, None).is_some()) else {
        return absent("Python");
    };
    let times = place("calla").join("veces");
    // Cierra su salida nada más abrirse, y se cae cuando ya llevaba un rato funcionando.
    let script = "import os, time\nopen(os.environ['ARCHIVO'], 'a').write('x\\n')\nos.close(1)\nos.close(2)\ntime.sleep(4)\nos._exit(1)";
    let s = Step {
        kind: Kind::Serve,
        label: "Servicio".into(),
        cmd: vec![python.into()],
        script: script.into(),
        env: [("ARCHIVO".to_string(), times.to_string_lossy().into_owned())].into(),
        retries: 1,
        limit: 2,
        ..Step::default()
    };
    let id = save(Routine { name: "Calla".into(), steps: vec![s], ..Routine::default() }).unwrap();
    let v = finish(&start(&id, Setup::default()).unwrap());
    assert_eq!((v.state, lines(&times).len()), (State::Failed, 1), "{v:#?}");
}

#[test]
fn recoger_no_repite_por_un_cambio_de_nombre_y_dice_lo_que_falta() {
    let notes = place("recoger-nombre").join("notas.txt");
    let note =
        |label: &str, text: &str| step(label, "anotar", &[("ARCHIVO", &notes.to_string_lossy()), ("TEXTO", text)]);
    let r = Routine {
        name: "Recoger con otro nombre".into(),
        steps: vec![step("Crear", "durar", &[("MS", "1")])],
        finally: vec![note("Enviar", "envío"), step("Cerrar", "fallar", &[])],
        ..Routine::default()
    };
    let id = save(r.clone()).unwrap();
    let run = finish(&start(&id, Setup::default()).unwrap()).id;
    let mut now = Routine { id, ..r };
    now.finally[0].label = "Enviar el correo".into();
    (now.finally[0].limit, now.finally[0].retries) = (90, 2);
    save(now).unwrap();
    let _ = clean(&run);
    assert_eq!((lines(&notes), state(&view(&run).unwrap(), "Enviar el correo")), (vec!["envío".into()], Mark::Done));
}

#[test]
fn el_aviso_de_inputs_no_se_equivoca() {
    let (dir, repo) = alone("aviso-inputs");
    let mine = dir.join("mis-datos.txt");
    fs::write(&mine, "enero").unwrap();
    let bring = Step {
        kind: Kind::Copy,
        label: "Traer".into(),
        from: mine.to_string_lossy().into(),
        to: "entrada.txt".into(),
        ..Step::default()
    };
    let make = |input: &str| {
        let work = install(&dir, "Procesar", input, "salida", "escribe salida/x=1");
        let r = Routine {
            name: input.into(),
            repo: Some(repo.clone()),
            steps: vec![bring.clone(), work],
            ..Routine::default()
        };
        finish(&start(&save(r).unwrap(), local("main", false)).unwrap()).notes
    };
    // Lo trae otro paso: sí se notan sus cambios. Con una errata, o con otras mayúsculas, no.
    assert_eq!(make("entrada.txt"), [""; 0]);
    assert!(make("Deps.lock").iter().any(|n| n.contains("«Deps.lock»")));
    // Si faltan varios, se dicen todos de una vez.
    let mut work = install(&dir, "Procesar", "Deps.lock", "salida", "escribe otra/x=1");
    work.inputs.push("Otro.lock".into());
    let r = Routine { name: "Varias erratas".into(), repo: Some(repo), steps: vec![work], ..Routine::default() };
    let notes = finish(&start(&save(r).unwrap(), local("main", false)).unwrap()).notes;
    assert!(notes.iter().any(|n| n.contains("«Deps.lock» ni «Otro.lock»")), "{notes:?}");
    // Y que no dejó lo que dice: si no, se repetiría siempre sin que nadie supiera por qué.
    assert!(notes.iter().any(|n| n.contains("no dejó «salida»")), "{notes:?}");
}

#[test]
fn reemplazar_con_los_nombres_de_la_mia_conserva_lo_mio() {
    let notes = place("nombres-mios").join("notas.txt");
    let text = [("ARCHIVO", &*notes.to_string_lossy()), ("TEXTO", "va {dato}")];
    let make = |kind| Routine {
        name: "Nombres míos".into(),
        controls: vec![control("dato", kind, ""), switch("borrar", true)],
        steps: vec![step("Usar", "anotar", &text), only(step("Borrar", "durar", &[("MS", "1")]), "borrar", "true")],
        ..Routine::default()
    };
    // Llegó con otros nombres, y en el editor se le ponen los que ya usaba la mía.
    let names: BTreeMap<String, String> =
        [("salida", "dato"), ("limpiar", "borrar")].map(|(a, b)| (a.to_string(), b.to_string())).into();
    let mine = with(&[("dato", "ficticio-2"), ("borrar", "false")]);
    let id = save(make(ControlKind::Text)).unwrap();
    let preset = Preset { name: "Sin borrar".into(), setup: mine.clone() };
    remember(&id, |m| (m.last, m.presets) = (mine.clone(), vec![preset])).unwrap();
    let run = finish(&start(&id, mine.clone()).unwrap()).id;
    let replace = |r: Routine| share::receive_renamed(r, None, &BTreeMap::new(), Some(&id), &names).unwrap();
    replace(make(ControlKind::Text));
    let m = memory(&id);
    assert_eq!((&m.last.values, &m.presets[0].setup.values), (&mine.values, &mine.values));
    // Si la nueva lo pide como contraseña, de lo que valía no queda nada.
    assert!(written(&run).contains("ficticio-2"));
    replace(make(ControlKind::Secret));
    assert!(!written(&run).contains("ficticio-2") && !memory(&id).last.values.contains_key("dato"));
    assert_eq!(memory(&id).last.values["borrar"], "false");
}

#[test]
fn pedir_una_contrasena_para_alguien_no_es_escribirla() {
    place("pedir-para");
    let check = |n: usize, program: &str, text: &str, found: &[&str], warns: bool| {
        let mut place = control("entorno", ControlKind::Choice, "pruebas");
        place.options = ["pruebas", "produccion"].map(|v| Choice { value: v.into(), label: v.into() }).to_vec();
        let controls = vec![
            control("dato", ControlKind::Text, "Ejemplo4763"),
            control("usuario", ControlKind::Text, "servidor-comun"),
            place,
            control("clave", ControlKind::Secret, ""),
        ];
        let step = Step {
            label: "P".into(),
            cmd: vec![program.into()],
            script: text.into(),
            env: [("DB_PASSWORD".to_string(), "{clave}".to_string())].into(),
            ..Step::default()
        };
        let r = Routine { name: format!("Pedir {n}"), controls, steps: vec![step], ..Routine::default() };
        let id = save(r).unwrap();
        let e = export(&id, false, &[]).unwrap();
        let noted = e.notes.iter().any(|n| n.contains("Aquí se usan contraseñas"));
        assert_eq!(share::secretive(&get(&id).unwrap()), found, "{program}: {text}");
        // Lo que no se quita y pudiera serlo, se dice.
        let said = e.notes.iter().any(|n| n.starts_with("«Opción usuario» se usa"));
        assert_eq!(said, found == ["usuario"] && !text.contains("://"), "{program}: {text}: {:?}", e.notes);
        assert!(!warns || noted || !e.text.contains("Ejemplo4763"), "{program}: {text}: {:?}", e.notes);
        // Un respaldo tampoco le cambia nada a lo que no es una contraseña.
        let kept = arrive(&export(&id, true, &[]).unwrap().text).unwrap().routine;
        assert_eq!(
            (kept.controls[1].kind, &*kept.controls[1].default),
            (ControlKind::Text, "servidor-comun"),
            "{text}"
        );
    };
    // Quién la pide, dónde o en qué entorno: nada de eso es la contraseña. Un código de fuera no lo recibe, por si acaso.
    let asks = [
        ("bash", "PGPASSWORD=$(pedir-token --user \"$MAESTRO_USUARIO\") psql"),
        ("bash", "TOKEN=$(curl -s \"$MAESTRO_USUARIO/login\" | jq -r .t)"),
        ("bash", "TOKEN=$(az account get-access-token --tenant \"$MAESTRO_ENTORNO\")"),
        ("bash", "curl -H \"Authorization: Bearer $(gh auth token --user $MAESTRO_USUARIO)\" x"),
        ("powershell", "$env:PGPASSWORD = $(Get-Pase -User $env:MAESTRO_USUARIO)"),
        ("python", "headers = {'Authorization': f\"Bearer {pedir(os.environ['MAESTRO_USUARIO'])}\"}"),
        ("node", "const token = `${await pedir(process.env.MAESTRO_USUARIO)}`"),
        ("bash", "TOKEN=$(echo \"$MAESTRO_USUARIO\" | pedir-token)"),
        (
            "node",
            "const h = { Authorization: `Bearer ${process.env.MAESTRO_USUARIO === 'ana' ? process.env.A : process.env.B}` }",
        ),
        ("python", "h = {'Authorization': f\"Bearer {os.environ['MAESTRO_USUARIO'] == 'ana' and a or b}\"}"),
        // Con la orden en una carpeta, o buscando la suya en una lista.
        ("bash", "TOKEN=$(./token.sh \"$MAESTRO_USUARIO\")\n./subir"),
        ("bash", "PGPASSWORD=\"$(\"$RAIZ/clave.sh\" \"$MAESTRO_USUARIO\")\" psql"),
        ("bash", "TOKEN=${TOKEN:-$(./token.sh \"$MAESTRO_USUARIO\")}\n./subir"),
        ("bash", "TOKEN=$(jq -r --arg u \"$MAESTRO_USUARIO\" '.[$u].token' tokens.json)\n./subir"),
        ("bash", "TOKEN=$(echo \"$R\" | jq -r --arg u \"$MAESTRO_ENTORNO\" '.[$u].token')\n./subir"),
        ("bash", "TOKEN=$(printenv \"TOKEN_$MAESTRO_ENTORNO\")\n./subir"),
        ("powershell", "$h = @{ Authorization = \"Bearer $(./token.ps1 -Usuario $env:MAESTRO_USUARIO)\" }"),
        ("powershell", "$h = @{ Authorization = \"Bearer $((Get-Secret $env:MAESTRO_USUARIO).Token)\" }"),
        (
            "powershell",
            "$h = @{ Authorization = 'Bearer ' + (az account get-access-token --tenant $env:MAESTRO_USUARIO -o tsv) }",
        ),
        ("powershell", "$h = @{ Authorization = \"Bearer $($tokens[$env:MAESTRO_ENTORNO])\" }"),
        ("node", "const h = { Authorization: `Bearer ${tokens.get(process.env.MAESTRO_USUARIO)}` }"),
        ("node", "const h = { Authorization: `Bearer ${process.env[`TOKEN_${process.env.MAESTRO_ENTORNO}`]}` }"),
        ("node", "const h = { Authorization: `Bearer ${tokens.get(process.env.MAESTRO_ENTORNO)}` }"),
        ("python", "h = {'Authorization': 'Bearer ' + os.environ['TOKEN_' + os.environ['MAESTRO_ENTORNO']]}"),
    ];
    for (n, (program, text)) in asks.iter().enumerate() {
        let found: &[&str] = if text.contains("ENTORNO") { &[] } else { &["usuario"] };
        check(n, program, text, found, false);
    }
    let fine = [
        // Una lista que solo elige cuál usar: sin su valor no se harían los pasos que dependen de ella.
        (
            "node",
            "const claves = { a: 'demo' }\nconst d = claves[process.env.MAESTRO_ENTORNO]\nabrir(`postgres://app:${d}@casa`)",
        ),
        ("bash", "d=$(vault read \"bd/$MAESTRO_ENTORNO\")\nabrir \"postgres://app:$d@casa\""),
        // Una contraseña bien puesta, guardada antes en una variable del script, o creada allí mismo.
        ("powershell", "$pase = $env:DB_PASSWORD; abrir \"postgres://app:${pase}@$($env:MAESTRO_USUARIO)/bd\""),
        (
            "python",
            "c = os.environ['DB_PASSWORD']\ns = os.environ['MAESTRO_USUARIO']\nabrir(f'postgres://app:{c}@{s}/bd')",
        ),
    ];
    for (n, (program, text)) in fine.iter().enumerate() {
        check(50 + n, program, text, &[], false);
    }
    // Se ve que sale de la opción de contraseña: lo demás no hace falta quitárselo a nadie.
    let url = "psql \"postgres://$MAESTRO_USUARIO:$P@casa/bd\"";
    for (n, value) in [
        "$(printf %s \"$DB_PASSWORD\" | jq -sRr @uri)",
        "$(echo \"$DB_PASSWORD\" | sed \"s/@/%40/g; s/:/%3A/g\")",
        "\"${DB_PASSWORD:-demo}\"",
        "$(jq -rn --arg x \"$DB_PASSWORD\" '$x|@uri')",
    ]
    .iter()
    .enumerate()
    {
        check(60 + n, "bash", &format!("P={value}\n{url}"), &[], false);
    }
    let same = "u = os.environ['MAESTRO_USUARIO']\nc = os.environ['DB_PASSWORD']\nx = f'postgres://{u}:{c}@casa'\nprobar(u=u, c=c)";
    check(70, "python", same, &[], false);
    // Lo mismo escrito de otra forma sí lo es: o se quita, o se avisa, y nunca llega a un código de fuera.
    let node = "const d = process.env.MAESTRO_DATO\n";
    let py = "d = os.environ['MAESTRO_DATO']\n";
    let open = [
        ("python", format!("{py}abrir(f'postgres://ana:{{d}}@casa')")),
        ("python", format!("{py}abrir(f'postgres://ana:{{quote_plus(d)}}@casa')")),
        (
            "python",
            format!("{py}e = quote_plus(d)\nabrir(f'postgres://{{os.environ[\"MAESTRO_USUARIO\"]}}:{{e}}@casa')"),
        ),
        ("python", format!("{py}abrir('postgres://ana:' + d + '@casa')")),
        ("python", "abrir('postgres://ana:' + quote_plus(os.environ['MAESTRO_DATO']) + '@casa')".into()),
        ("node", format!("{node}abrir(`postgres://ana:${{encodeURIComponent(d)}}@casa`)")),
        ("node", format!("{node}abrir('postgres://ana:' + d + '@casa')")),
        ("node", "abrir(`postgres://ana:${encodeURIComponent(process.env.MAESTRO_DATO)}@casa`)".into()),
        ("powershell", "$d = $env:MAESTRO_DATO\nabrir \"postgres://ana:$($d)@casa\"".into()),
        ("powershell", "abrir \"postgres://ana:$([uri]::EscapeDataString($env:MAESTRO_DATO))@casa\"".into()),
        ("bash", "d=\"$MAESTRO_DATO\"\nabrir \"postgres://ana:${d}@casa\"".into()),
        ("bash", "abrir \"postgres://ana:$(codificar \"$MAESTRO_DATO\")@casa\"".into()),
        ("bash", "TOKEN=$(printf %s \"$MAESTRO_DATO\")".into()),
        ("bash", "TOKEN=$(echo \"$MAESTRO_DATO\" | tr -d ' ')".into()),
        ("node", "const h = { Authorization: `Bearer ${process.env.MAESTRO_DATO || 'nada'}` }".into()),
        ("node", "const h = { Authorization: `Bearer ${(process.env.MAESTRO_DATO ?? '').trim()}` }".into()),
        ("node", "const h = { Authorization: `Basic ${Buffer.from(process.env.MAESTRO_DATO).toString('base64')}` }".into()),
        ("node", "const h = { Authorization: `Basic ${btoa(`ana:${process.env.MAESTRO_DATO}`)}` }".into()),
        ("node", "const h = { Authorization: 'Basic ' + Buffer.from('ana:' + process.env.MAESTRO_DATO).toString('base64') }".into()),
        ("node", "fetch(`https://casa/api?token=${encodeURI(process.env.MAESTRO_DATO)}`)".into()),
        ("python", "h = {'Authorization': f\"Basic {base64.b64encode(os.environ['MAESTRO_DATO'].encode()).decode()}\"}".into()),
        ("python", "abrir(f\"postgres://ana:{quote(os.environ['MAESTRO_DATO'], safe='')}@casa\")".into()),
        ("bash", "TOKEN=$(base64 <<< \"$MAESTRO_DATO\")".into()),
        ("bash", "curl -H \"Authorization: Basic $(printf '%s' \"ana:$MAESTRO_DATO\" | base64)\" x".into()),
        ("bash", "PGPASSWORD=$(jq -rn --arg x \"$MAESTRO_DATO\" '$x|@uri') psql".into()),
        // Con algo detrás en la misma línea.
        ("node", "fetch(u, { headers: { Authorization: 'Bearer ' + process.env.MAESTRO_DATO } }).then(r => r.json())".into()),
        ("node", "await fetch('https://casa/api?token=' + process.env.MAESTRO_DATO).then(r => r.json())".into()),
        ("python", "r = requests.get(u, headers={'Authorization': 'Bearer ' + os.environ['MAESTRO_DATO']}).json()".into()),
        ("python", "h['Authorization'] = 'Bearer ' + os.environ['MAESTRO_DATO'] if privado else ''".into()),
        // Un trozo de ella, o pasada por otro programa que solo la escribe de otra forma.
        ("python", "h = {'Authorization': f\"Bearer {os.environ['MAESTRO_DATO'].rstrip()}\"}".into()),
        ("node", "const h = { Authorization: `Bearer ${process.env.MAESTRO_DATO.split('-')[0]}` }".into()),
        ("bash", "curl -H \"Authorization: Basic $(echo -n \"$MAESTRO_DATO\" | openssl base64 -A)\" x".into()),
        ("bash", "TOKEN=$(echo \"$MAESTRO_DATO\" | xargs) ./subir.sh".into()),
        // Una orden que la recibe.
        ("bash", "echo \"$MAESTRO_DATO\" | docker login -u ana --password-stdin".into()),
        ("bash", "echo \"$MAESTRO_DATO\" | gh auth login --with-token".into()),
        ("powershell", "$env:MAESTRO_DATO | docker login -u ana --password-stdin".into()),
        ("bash", "aws configure set aws_secret_access_key \"$MAESTRO_DATO\"".into()),
        ("bash", "npm config set //registry.npmjs.org/:_authToken \"$MAESTRO_DATO\"".into()),
        ("bash", "gh secret set DEPLOY_KEY --body \"$MAESTRO_DATO\"".into()),
        // El usuario que va delante, no. Con la clave sola delante, sí es ella.
        ("bash", "curl -H \"Authorization: Basic $(echo -n \"$MAESTRO_USUARIO:$MAESTRO_DATO\" | base64)\" x".into()),
        ("bash", "curl -H \"Authorization: Basic $(printf '%s:%s' \"$MAESTRO_USUARIO\" \"$MAESTRO_DATO\" | base64)\" x".into()),
        ("bash", "curl -H \"Authorization: Basic $(echo -n \"$MAESTRO_DATO:\" | base64)\" x".into()),
        ("bash", "curl -H \"Authorization: Basic $(echo -n \"$MAESTRO_DATO:api_token\" | base64)\" x".into()),
        ("node", "const h = { Authorization: `Basic ${btoa(`${process.env.MAESTRO_USUARIO}:${process.env.MAESTRO_DATO}`)}` }".into()),
        ("node", "const h = { Authorization: 'Basic ' + btoa(process.env.MAESTRO_USUARIO + ':' + process.env.MAESTRO_DATO) }".into()),
        ("python", "h = {'Authorization': f\"Basic {b64encode(f'{os.environ[\"MAESTRO_USUARIO\"]}:{os.environ[\"MAESTRO_DATO\"]}'.encode()).decode()}\"}".into()),
        ("powershell", "$h = @{ Authorization = \"Basic $([Convert]::ToBase64String([Text.Encoding]::ASCII.GetBytes(\"$($env:MAESTRO_USUARIO):$($env:MAESTRO_DATO)\")))\" }".into()),
        ("powershell", "$h = @{ Authorization = \"Basic $([Convert]::ToBase64String([Text.Encoding]::ASCII.GetBytes($env:MAESTRO_DATO)))\" }".into()),
    ];
    for (n, (program, text)) in open.iter().enumerate() {
        check(100 + n, program, text, &["dato"], true);
    }
    // Si no se ve de dónde sale, a un código de fuera no se le da nada de lo que usa ese paso.
    check(199, "bash", "CLAVE=$(./clave.sh)\necho $MAESTRO_USUARIO\nabrir ftp://a:$CLAVE@x", &["usuario"], true);
    let lost = "def leer():\n    return os.environ['MAESTRO_DATO']\nd = leer()\nabrir(f'postgres://ana:{d}@casa')";
    check(200, "python", lost, &["dato"], true);
    // Tampoco basta con reconocer otra palabra de la misma línea: hay que saber de dónde sale todo.
    let read = "leer() { printf %s \"$MAESTRO_DATO\"; }\n";
    let more = [
        ("bash", format!("{read}d=$(leer) && abrir \"postgres://ana:$d@$DB_PASSWORD/bd\"")),
        ("bash", format!("{read}d=$(leer) # para $MAESTRO_COMMIT\nabrir \"postgres://ana:$d@casa\"")),
        ("bash", "d=$DB_PASSWORD\n[ -z \"$d\" ] && read -r d <<< \"$MAESTRO_DATO\"\nabrir \"postgres://ana:$d@casa\"".into()),
        ("python", "def url(d=os.environ['MAESTRO_COMMIT']):\n    return f'postgres://ana:{d}@casa'\nabrir(url(os.environ['MAESTRO_DATO']))".into()),
        ("powershell", "function Leer { $env:MAESTRO_DATO }\n$d = Leer $env:DB_PASSWORD\nabrir \"postgres://ana:$d@casa\"".into()),
    ];
    for (n, (program, text)) in more.iter().enumerate() {
        check(201 + n, program, text, &["dato"], true);
    }
    let both = "def clave_de(u):\n    return os.environ['MAESTRO_DATO']\nu = os.environ['MAESTRO_USUARIO']\nd = clave_de(u)\nabrir(f'postgres://{u}:{d}@casa')";
    check(210, "python", both, &["dato", "usuario"], true);
}

#[test]
fn lo_que_va_detras_de_una_contrasena_no_es_parte_de_ella() {
    place("detras");
    let own = |id: &str| control(id, ControlKind::Text, "servidor-comun");
    let try_it = |n: usize, cmd: &[&str], env: &str, script: &str| {
        let step = Step {
            label: "P".into(),
            cmd: cmd.iter().map(|c| c.to_string()).collect(),
            script: script.into(),
            env: if env.is_empty() { BTreeMap::new() } else { [("Conexion__Bd".to_string(), env.to_string())].into() },
            ..Step::default()
        };
        let controls = vec![own("servidor"), own("usuario"), control("clave", ControlKind::Secret, "")];
        let id =
            save(Routine { name: format!("Detrás {n}"), controls, steps: vec![step], ..Routine::default() }).unwrap();
        let text = export(&id, true, &[]).unwrap().text;
        (share::secretive(&get(&id).unwrap()), text)
    };
    let cases: [(&[&str], &str); 7] = [
        (&["pg_dump", "-d", "password={clave} host={servidor} user={usuario}"], ""),
        (&["dotnet", "run"], "Password={clave};Server={servidor};User Id={usuario}"),
        (&["curl", "-d", "password={clave}&usuario={usuario}&s={servidor}"], ""),
        (&["helm", "upgrade", "--set", "bd.password={clave},bd.user={usuario},bd.host={servidor}"], ""),
        (&["cmd", "/c", "set PGPASSWORD={clave}&& pg_dump -h {servidor} -U {usuario}"], ""),
        (&["cmd", "/c", "set PGPASSWORD=%CLAVE% && pg_dump -h {servidor} -U {usuario}"], ""),
        (&["python", "resumir.py", "--max-tokens", "{servidor}", "{usuario}"], ""),
    ];
    for (n, (cmd, env)) in cases.iter().enumerate() {
        let (secret, text) = try_it(n, cmd, env, "");
        assert!(secret.is_empty(), "{cmd:?} {env}: {secret:?}");
        assert_eq!(text.matches("servidor-comun").count(), 2, "{text}");
    }
    // Pero si la contraseña está escrita ahí, o sigue después, se va entera.
    let typed: [(&[&str], &str); 5] = [
        (&["dotnet", "run"], "Password=zeta 9;Server={servidor}"),
        (&["dotnet", "run"], "Password={clave};Server={servidor};Token=zeta 9"),
        (&["pg_dump", "-d", "password=zeta9 host={servidor}"], ""),
        (&["x", "clave={usuario}-zeta9"], ""),
        (&["x", "clave={usuario};zeta9"], ""),
    ];
    for (n, (cmd, env)) in typed.iter().enumerate() {
        assert!(!try_it(20 + n, cmd, env, "").1.contains("zeta"), "{cmd:?} {env}");
    }
}

#[test]
fn quitar_el_valor_de_una_condicion_se_dice() {
    place("condicion-quitada");
    let env = [("DB_PASSWORD".to_string(), "{dato}".to_string())].into();
    let s = Step { label: "Subir".into(), cmd: vec!["git".into()], env, ..Step::default() };
    let steps = vec![only(s, "dato", "Ejemplo4763")];
    let controls = vec![control("dato", ControlKind::Text, "")];
    let id = save(Routine { name: "Condición quitada".into(), controls, steps, ..Routine::default() }).unwrap();
    for backup in [false, true] {
        let e = export(&id, backup, &[]).unwrap();
        assert!(!e.text.contains("Ejemplo4763"));
        assert!(e.notes.iter().any(|n| n.contains("«Opción dato»") && n.contains("condición")), "{:?}", e.notes);
    }
}

#[test]
fn un_marcador_con_mayusculas_se_ve_este_donde_este() {
    let dir = place("mayusculas");
    let make = |to: &str| Routine {
        name: "Mayúsculas".into(),
        folder: Some(dir.clone()),
        controls: vec![control("curso", ControlKind::Text, "algebra")],
        ports: [("web".to_string(), 0)].into(),
        steps: vec![Step {
            kind: Kind::Copy,
            label: "C".into(),
            from: "a.txt".into(),
            to: to.into(),
            ..Step::default()
        }],
        ..Routine::default()
    };
    for bad in ["{hoy}{Curso}.txt", "{Puerto.web}.txt", "x{Curso}"] {
        let e = save(make(bad)).unwrap_err();
        assert!(e.contains("minúsculas") && e.contains("{{"), "{bad}: {e}");
    }
    for good in ["{hoy}{curso}.txt", "{{Curso}}.txt", "${Curso}.txt", "{Otra}.txt"] {
        delete(&save(make(good)).unwrap()).unwrap();
    }
}

// --- Lo que encontró la tercera revisión: en la copia queda lo mismo que saldría empezando de cero ---

/// Guarda una rutina con esos pasos y una opción, `pide`, y dice cómo ejecutarla: qué pasos se hicieron y qué hay al
/// final en la carpeta `x`.
struct Layers {
    id: String,
    repo: PathBuf,
    shot: PathBuf,
}

impl Layers {
    fn new(name: &str, steps: &[Step]) -> Self {
        let (dir, repo) = alone(name);
        commit(&repo, "otro.txt", "1", "Otro");
        let mut l = Self { id: String::new(), repo, shot: dir.join("dentro.txt") };
        l.edit(steps);
        l
    }

    fn edit(&mut self, steps: &[Step]) {
        let look = step("Mirar", "mirar", &[("ARCHIVO", &self.shot.to_string_lossy()), ("VER", "x")]);
        let r = Routine {
            id: self.id.clone(),
            name: self.shot.parent().unwrap().file_name().unwrap().to_string_lossy().into(),
            repo: Some(self.repo.clone()),
            controls: vec![switch("pide", false)],
            ports: [("db".to_string(), 0)].into(),
            steps: steps.iter().cloned().chain([look]).collect(),
            ..Routine::default()
        };
        self.id = save(r).unwrap();
    }

    fn start(&self, on: bool) -> RunView {
        let values = with(&[("pide", &on.to_string())]).values;
        finish(&start(&self.id, Setup { values, ..local("main", false) }).unwrap())
    }

    fn run(&self, on: bool) -> String {
        let v = self.start(on);
        assert_eq!(v.state, State::Done, "{v:#?}");
        let done = v.steps.iter().skip(2).filter(|s| s.state == Mark::Done && s.label != "Mirar");
        let done: Vec<&str> = done.map(|s| s.label.as_str()).collect();
        format!("{}: {}", done.join(" y "), lines(&self.shot).pop().unwrap())
    }

    fn copy(&self) -> PathBuf {
        envs_root().join(&envs().into_iter().find(|e| e.routine == self.id).unwrap().name)
    }
}

/// Un paso que mira `input` y deja esas carpetas.
fn layer(label: &str, input: &str, outputs: &[&str], script: &str) -> Step {
    let outputs = outputs.iter().map(|o| o.to_string()).collect();
    Step { outputs, ..install(&store::test_home(), label, input, "x", script) }
}

fn bring(label: &str, from: &Path, to: &str) -> Step {
    let (from, to) = (from.to_string_lossy().into(), to.into());
    Step { kind: Kind::Copy, label: label.into(), from, to, ..Step::default() }
}

#[test]
fn quitar_una_capa_no_se_lleva_lo_de_debajo() {
    // Instalar ya deja algo en la carpeta de Extras, como `node_modules/.bin`: quitarla entera rompería lo instalado.
    let base = layer("Instalar", "deps.lock", &["x"], "escribe x/base=1|escribe x/bin/base=1");
    let extra = layer("Extras", "otro.txt", &["x/bin"], "escribe x/bin/extra=1");
    let l = Layers::new("capa-compartida", &[base.clone(), only(extra.clone(), "pide", "true")]);
    assert_eq!(l.run(false), "Instalar: base=1 bin/base=1");
    assert_eq!(l.run(true), "Extras: base=1 bin/base=1 bin/extra=1");
    assert_eq!(l.run(false), "Instalar: base=1 bin/base=1");
    assert_eq!(l.run(false), ": base=1 bin/base=1");
    // Si la carpeta es solo suya, basta con quitar esa.
    let base = layer("Instalar", "deps.lock", &["x"], "escribe x/base=1");
    let l = Layers::new("capa-propia", &[base, only(extra, "pide", "true")]);
    let runs = [false, true, false].map(|on| l.run(on));
    assert_eq!(runs, ["Instalar: base=1", "Extras: base=1 bin/extra=1", ": base=1"]);
}

#[test]
fn lo_que_se_hizo_encima_se_rehace_si_cambia_lo_de_debajo() {
    // Lo que sobra estaba debajo, y el de encima dejó algo en su carpeta y escribió lo que encontró.
    let extra = layer("Extras", "otro.txt", &["x/bin"], "escribe x/bin/extra=1");
    let base = layer("Instalar", "deps.lock", &["x"], "escribe x/bin/base=1|indice x/visto");
    let mut l = Layers::new("capa-debajo", &[only(extra.clone(), "pide", "true"), base.clone()]);
    let (with, without) = ("bin/base=1 bin/extra=1 visto=bin/base=1+bin/extra=1", "bin/base=1 visto=bin/base=1");
    assert_eq!(
        [true, false].map(|on| l.run(on)),
        [format!("Extras y Instalar: {with}"), format!("Instalar: {without}")]
    );
    assert_eq!(l.run(true), format!("Extras y Instalar: {with}"));
    // Igual si se quita de la rutina.
    l.edit(&[base]);
    assert_eq!([(); 2].map(|()| l.run(false)), [format!("Instalar: {without}"), format!(": {without}")]);
    // O si solo cambia el orden, y con el mismo paso escrito dos veces.
    let make = layer("Compilar", "deps.lock", &["x"], "escribe x/a=compilado");
    let patch = layer("Parchear", "otro.txt", &["x"], "escribe x/a=parche");
    let mut l = Layers::new("capa-orden", &[patch.clone(), make.clone()]);
    assert_eq!(l.run(false), "Parchear y Compilar: a=compilado");
    l.edit(&[make.clone(), patch.clone()]);
    assert_eq!(l.run(false), "Compilar y Parchear: a=parche");
    l.edit(&[make.clone(), patch, make]);
    assert_eq!([(); 2].map(|()| l.run(false)), ["Compilar: a=compilado", ": a=compilado"]);
}

#[test]
fn lo_que_trajo_una_opcion_apagada_no_se_queda_dentro() {
    let mine = place("traido").join("mio.txt");
    fs::write(&mine, "mio").unwrap();
    // Una copia que reemplaza algo de una carpeta que se conserva, y otra que añade.
    let base = layer("Preparar", "deps.lock", &["x"], "escribe x/datos=ejemplo");
    for (to, on, off) in [
        ("x/datos", "Traer: datos=mio", "Preparar: datos=ejemplo"),
        ("{carpeta}/x/otros/mio", "Traer: datos=ejemplo otros/mio=mio", ": datos=ejemplo"),
    ] {
        let name = if to == "x/datos" { "copia-encima" } else { "copia-dentro" };
        let l = Layers::new(name, &[base.clone(), only(bring("Traer", &mine, to), "pide", "true")]);
        assert_eq!([false, true, true, false].map(|n| l.run(n)), ["Preparar: datos=ejemplo", on, on, off]);
    }
    // Y lo que se instaló a partir de ella: ni lo de antes con lo de ahora, ni al revés.
    let list = layer("Paquetes", "lista.txt", &["x/y"], "instala lista.txt=x/y");
    let steps = [base, only(bring("Traer", &mine, "lista.txt"), "pide", "true"), list];
    let l = Layers::new("lista-traida", &steps);
    commit(&l.repo, "lista.txt", "comun", "Lista");
    assert_eq!(
        [false, true, false, false].map(|on| l.run(on)),
        [
            "Preparar y Paquetes: datos=ejemplo y/comun=1",
            "Traer y Paquetes: datos=ejemplo y/mio=1",
            "Paquetes: datos=ejemplo y/comun=1",
            ": datos=ejemplo y/comun=1"
        ]
    );
}

#[test]
fn una_opcion_apagada_no_deja_su_carpeta() {
    // Unos datos de ejemplo en su propia carpeta: sin la opción, el programa tiene que empezar vacío.
    let demo = only(layer("Ejemplos", "otro.txt", &["x"], "escribe x/demo=1"), "pide", "true");
    let base = layer("Instalar", "deps.lock", &["deps"], "escribe deps/base=1");
    let l = Layers::new("carpeta-aparte", &[base, demo]);
    let runs = [true, false, true].map(|on| l.run(on));
    assert_eq!(runs, ["Instalar y Ejemplos: demo=1", ": ", "Ejemplos: demo=1"]);
}

#[test]
fn una_capa_no_repite_a_las_que_no_toca() {
    let base = layer("Instalar", "deps.lock", &["x"], "escribe x/base=1");
    let mut port = layer("Generar", "otro.txt", &["x/a"], "escribe x/a/a=1");
    port.env.insert("DIRECCION".into(), "http://localhost:{puerto.db}".into());
    let next = layer("Navegadores", "deps.lock", &["x/b"], "escribe x/b/b=1");
    // Una que falla y se puede saltar, o que no deja todo lo que dice, tampoco estropea lo de debajo.
    let fails = Step { optional: true, ..layer("Falla", "otro.txt", &["x/c"], "escribe x/c/medio=1|falla") };
    let part = only(layer("Partes", "otro.txt", &["x/d", "x/e"], "escribe x/d/d=1"), "pide", "true");
    let l = Layers::new("capas-vecinas", &[base, port, next, fails, part]);
    assert_eq!(
        [true, false].map(|on| l.run(on)),
        [
            "Instalar y Generar y Navegadores y Partes: a/a=1 b/b=1 base=1 c/medio=1 d/d=1",
            "Generar: a/a=1 b/b=1 base=1 c/medio=1"
        ]
    );
}

#[test]
fn lo_que_git_deshace_se_vuelve_a_hacer() {
    // El proyecto sube también algo compilado: al preparar la versión vuelve a ser el suyo.
    let l = Layers::new("compilado-subido", &[layer("Compilar", "deps.lock", &["x"], "escribe x/a=nuevo")]);
    assert_eq!([(); 2].map(|()| l.run(false)), ["Compilar: a=nuevo", ": a=nuevo"]);
    fs::create_dir_all(l.repo.join("x")).unwrap();
    commit(&l.repo, "x/a", "viejo", "Lo compilado");
    assert_eq!([(); 2].map(|()| l.run(false)), ["Compilar: a=nuevo"; 2]);
    // Y si alguien borró la copia de trabajo, no queda nada hecho aunque la carpeta venga en la versión.
    let l = Layers::new("copia-borrada", &[layer("Preparar", "deps.lock", &["x"], "escribe x/a=1")]);
    fs::create_dir_all(l.repo.join("x")).unwrap();
    commit(&l.repo, "x/leeme", "hola", "Una carpeta con algo");
    assert_eq!([(); 2].map(|()| l.run(false)), ["Preparar: a=1 leeme=hola", ": a=1 leeme=hola"]);
    fs::remove_dir_all(l.copy()).unwrap();
    assert_eq!(l.run(false), "Preparar: a=1 leeme=hola");
    // Los corchetes son parte del nombre, no un patrón.
    let l = Layers::new("con-corchetes", &[layer("Generar", "deps.lock", &["x/[id]"], "escribe x/[id]/a=1")]);
    assert_eq!([(); 2].map(|()| l.run(false)), ["Generar: [id]/a=1", ": [id]/a=1"]);
}

#[test]
fn lo_compilado_se_aprovecha_aunque_cambie_lo_de_encima() {
    let build =
        |outputs: &[&str], script: &str| Step { inputs: Vec::new(), ..layer("Compilar", "otro.txt", outputs, script) };
    // Un paso que se repite siempre sigue desde lo que ya hizo, aunque toque también un archivo de la versión.
    let l = Layers::new("compila-y-toca", &[build(&["x", "otro.txt"], "suma x/objetos=o|escribe otro.txt=2")]);
    assert_eq!([(); 3].map(|()| l.run(false)), ["o", "oo", "ooo"].map(|o| format!("Compilar: objetos={o}")));
    // Y lo que se hace encima en su propia carpeta, como un `git clone`, empieza de cero cada vez y se quita suelto.
    let extra = layer("Recursos", "otro.txt", &["x/r"], "crea x/r|escribe x/r/r=1");
    let l = Layers::new("compila-y-clona", &[build(&["x"], "suma x/objetos=o"), only(extra, "pide", "true")]);
    assert_eq!(
        [true, true, true, false, true].map(|on| l.run(on)),
        [
            "Compilar y Recursos: objetos=o r/r=1",
            "Compilar y Recursos: objetos=oo r/r=1",
            "Compilar y Recursos: objetos=ooo r/r=1",
            "Compilar: objetos=oooo",
            "Compilar y Recursos: objetos=ooooo r/r=1"
        ]
    );
}

#[test]
fn dentro_de_un_submodulo_tampoco_quedan_restos() {
    // Git no entra a limpiar un submódulo: lo que un paso dejó dentro hay que quitarlo a mano.
    let bring = Step {
        label: "Traer".into(),
        cmd: ["git", "-c", "protocol.file.allow=always", "submodule", "update", "--init", "-q"]
            .map(String::from)
            .into(),
        ..Step::default()
    };
    let extra = layer("Ejemplos", "otro.txt", &["lib/datos"], "crea lib/datos|escribe lib/datos/d=1");
    let l = Layers::new("submodulo-restos", &[bring, only(extra, "pide", "true")]);
    let lib = l.repo.with_file_name("lib");
    fs::create_dir(&lib).unwrap();
    git(&lib, &["init", "-q", "-b", "main"]);
    commit(&lib, "a.txt", "1", "Lib");
    git(&l.repo, &["-c", "protocol.file.allow=always", "submodule", "--quiet", "add", &lib.to_string_lossy(), "lib"]);
    commit(&l.repo, "leeme.txt", "1", "Submódulo");
    for on in [true, false, true, true, false] {
        let v = l.start(on);
        assert_eq!(v.state, State::Done, "{v:#?}");
        let there = ["lib/a.txt", "lib/datos/d"].map(|f| l.copy().join(f).exists());
        assert_eq!(there, [true, on]);
    }
}

#[test]
#[cfg(windows)]
fn lo_que_no_se_pudo_quitar_se_quita_la_proxima_vez() {
    use std::os::windows::fs::OpenOptionsExt;
    let base = layer("Instalar", "deps.lock", &["x"], "escribe x/base=1");
    let extra = layer("Extras", "otro.txt", &["x/bin"], "escribe x/bin/extra=1");
    let l = Layers::new("abierto", &[base.clone(), only(extra, "pide", "true")]);
    l.run(true);
    let held = fs::File::options().read(true).share_mode(1).open(l.copy().join("x/bin/extra")).unwrap();
    let v = l.start(false);
    assert!(v.state == State::Failed && v.problem.as_ref().is_some_and(|p| p.contains("No pude limpiar")), "{v:#?}");
    drop(held);
    assert_eq!(l.run(false), ": base=1");
    // Un enlace a otra carpeta que también sobra: al quitar esa, el enlace no lleva a ningún sitio.
    let shell = |label: &str, outputs: &[&str], line: &str| Step {
        cmd: ["cmd", "/c", line].map(String::from).into(),
        env: BTreeMap::new(),
        ..layer(label, "otro.txt", outputs, "")
    };
    let link = "mkdir x\\a & echo hola> x\\a\\a & mklink /J x\\b x\\a";
    let l = Layers::new("enlazado", &[base, only(shell("Enlazar", &["x/a", "x/b"], link), "pide", "true")]);
    assert_eq!([true, false].map(|on| l.run(on)), ["Instalar y Enlazar: a/a=hola b/a=hola base=1", ": base=1"]);
    assert_eq!(l.run(true), "Enlazar: a/a=hola b/a=hola base=1");
    // Dentro de lo que se conserva, los enlaces siguen aunque la carpeta esté escrita con otras mayúsculas.
    let l = Layers::new("mayusculas-enlace", &[shell("Enlazar", &["X"], link)]);
    assert_eq!([(); 2].map(|()| l.run(false)), ["Enlazar: a/a=hola b/a=hola", ": a/a=hola b/a=hola"]);
    // O con una barra al final, o dentro de otra: `web/node_modules`.
    let l = Layers::new("barra-enlace", &[shell("Enlazar", &["x/"], link)]);
    assert_eq!([(); 2].map(|()| l.run(false)), ["Enlazar: a/a=hola b/a=hola", ": a/a=hola b/a=hola"]);
    let deep = "mkdir x\\m\\a & echo hola> x\\m\\a\\a & mklink /J x\\m\\b x\\m\\a";
    let l = Layers::new("subcarpeta-enlace", &[shell("Enlazar", &["x/m"], deep)]);
    assert_eq!([(); 2].map(|()| l.run(false)), ["Enlazar: m/a/a=hola m/b/a=hola", ": m/a/a=hola m/b/a=hola"]);
}

// --- La copia y tu repositorio ---

/// La copia de trabajo de una rutina que ya se ejecutó.
fn copy_of(id: &str) -> PathBuf {
    envs_root().join(envs().into_iter().find(|e| e.routine == id).unwrap().name)
}

/// Un paso que ejecuta Git en la copia.
fn does(label: &str, args: &[&str]) -> Step {
    let cmd = ["git"].iter().chain(args).map(|a| a.to_string()).collect();
    Step { label: label.into(), cmd, ..Step::default() }
}

#[test]
fn un_paso_que_publica_lo_hace_en_el_servidor_y_no_en_tu_carpeta() {
    let (origin, repo) = project("publicar");
    let before = fingerprint(&repo);
    let steps = vec![does("Publicar", &["push", "-q", "origin", "HEAD:refs/heads/publicado"])];
    let id = save(Routine { name: "Publicar".into(), repo: Some(repo.clone()), steps, ..Routine::default() }).unwrap();
    let v = finish(&start(&id, remote("develop")).unwrap());
    assert_eq!(v.state, State::Done, "{v:#?}");
    assert_eq!(fingerprint(&repo), before, "escribió en tu repositorio");
    let there = git(&origin, &["for-each-ref", "--format=%(refname)", "refs/heads/publicado"]);
    assert_eq!(there, "refs/heads/publicado", "dijo que lo publicó y no está");
    // Tus ramas no van con su nombre: subiría la tuya, y no la versión que se ejecuta. La principal es la del servidor.
    let mine = git(&copy_of(&id), &["for-each-ref", "--format=%(refname) %(objectname)", "refs/heads"]);
    assert_eq!(mine, format!("refs/heads/develop {}", git(&origin, &["rev-parse", "develop"])));

    // Lo de fuera no se publica aunque lo autorices a ejecutarse.
    let pull = git(&origin, &["rev-parse", "refs/pull/7/head"]);
    remember(&id, |m| m.trusted.push(pull.clone())).unwrap();
    let v = finish(&start(&id, Setup { source: Some(Source::Pull { number: 7 }), ..Setup::default() }).unwrap());
    assert!(v.state == State::Failed && log(&v.id, 2).contains("no publica código de fuera"), "{}", log(&v.id, 2));
    let there = git(&origin, &["rev-parse", "refs/heads/publicado"]);
    assert_ne!(there, pull, "publicó código de fuera");
    // Tampoco si escribe la dirección, la tenga tu proyecto para todo o solo para publicar.
    let url = git(&repo, &["remote", "get-url", "origin"]);
    let other = url.replace("origin.git", "espejo.git");
    git(&repo, &["init", "-q", "--bare", &other]);
    let direct = |to: &str| does("Directo", &["push", "-q", to, "HEAD:refs/heads/directo"]);
    let mut r = get(&id).unwrap();
    for (to, push) in [(url.trim_end_matches(".git"), None), ("origin", Some(&url)), ("origin", Some(&other))] {
        if let Some(push) = push {
            git(&repo, &["remote", "set-url", "--add", "--push", "origin", push]);
        }
        // Descargar sí puede, aunque sea la misma dirección.
        r.steps = vec![does("Traer", &["fetch", "-q", "origin"]), direct(to)];
        save(r.clone()).unwrap();
        let v = finish(&start(&id, Setup { source: Some(Source::Pull { number: 7 }), ..Setup::default() }).unwrap());
        assert_eq!((v.state, state(&v, "Traer")), (State::Failed, Mark::Done), "{to} {push:?}: {}", log(&v.id, 2));
        assert!(log(&v.id, 3).contains("no publica código de fuera"), "{}", log(&v.id, 3));
        assert_eq!(git(Path::new(&url), &["for-each-ref", "refs/heads/directo"]), "", "{to} {push:?}");
        assert_eq!(git(Path::new(&other), &["for-each-ref"]), "", "{to} {push:?}");
    }
    // Ni con el nombre corto que le tengas puesto.
    let short = Path::new(&url).with_file_name("cortos");
    git(
        &repo,
        &["config", "-f", &short.to_string_lossy(), &format!("url.{}.insteadof", url.replace("origin.git", "")), "mi:"],
    );
    git(&repo, &["config", "include.path", &short.to_string_lossy()]);
    git(&repo, &["config", "remote.origin.url", "mi:origin.git"]);
    git(&repo, &["config", "--replace-all", "remote.origin.pushurl", "mi:espejo.git"]);
    for to in ["mi:origin.git", "mi:espejo.git"] {
        let mine = [("GIT_CONFIG_GLOBAL".to_string(), short.to_string_lossy().into_owned())].into();
        r.steps = vec![Step { env: mine, ..direct(to) }];
        save(r.clone()).unwrap();
        let v = finish(&start(&id, Setup { source: Some(Source::Pull { number: 7 }), ..Setup::default() }).unwrap());
        assert!(v.state == State::Failed && log(&v.id, 2).contains("no publica código de fuera"), "{}", log(&v.id, 2));
        assert_eq!([&url, &other].map(|at| git(Path::new(at), &["for-each-ref", "refs/heads/directo"])), ["", ""]);
    }
    git(&repo, &["config", "remote.origin.url", &url]);
    git(&repo, &["config", "--replace-all", "remote.origin.pushurl", &url]);
    git(&repo, &["config", "--add", "remote.origin.pushurl", &other]);
    git(&repo, &["config", "--unset", "include.path"]);
    // Lo tuyo llega a todas, y lo que publique de otro repositorio va al suyo.
    let third = url.replace("origin.git", "tercero.git");
    git(&repo, &["clone", "-q", "--bare", &url, &third]);
    r.steps = vec![
        direct("origin"),
        does("Traer otro", &["clone", "-q", &third, "otro"]),
        does("Publicar otro", &["-C", "otro", "push", "-q", "origin", "HEAD:refs/heads/otro"]),
    ];
    save(r.clone()).unwrap();
    let v = finish(&start(&id, remote("develop")).unwrap());
    assert_eq!(v.state, State::Done, "{v:#?}");
    let has = |at: &str, name: &str| !git(Path::new(at), &["for-each-ref", &format!("refs/heads/{name}")]).is_empty();
    assert!(has(&url, "directo") && has(&other, "directo") && has(&third, "otro"));
    assert!(!has(&url, "otro") && !has(&other, "otro"), "publicó otro proyecto en el tuyo");
    git(&repo, &["config", "--unset-all", "remote.origin.pushurl"]);
    // Con dos direcciones de siempre, también en las dos.
    git(&repo, &["remote", "set-url", "--add", "origin", &other]);
    r.steps = vec![does("Publicar", &["push", "-q", "origin", "HEAD:refs/heads/doble"])];
    save(r.clone()).unwrap();
    assert_eq!(finish(&start(&id, remote("develop")).unwrap()).state, State::Done);
    assert!(has(&url, "doble") && has(&other, "doble"));
    git(&repo, &["config", "--unset-all", "remote.origin.url"]);
    git(&repo, &["remote", "set-url", "--add", "origin", &url]);
    r.steps = vec![does("Publicar", &["push", "-q", "origin", "HEAD:refs/heads/publicado"])];
    save(r).unwrap();

    // Una dirección relativa cuenta desde tu carpeta, y la que lleva una contraseña no la deja escrita en la copia.
    git(&repo, &["remote", "set-url", "origin", "../origin.git"]);
    assert_eq!(finish(&start(&id, remote("develop")).unwrap()).state, State::Done);
    let at = |copy: &Path| git(copy, &["config", "remote.origin.url"]);
    git(&repo, &["remote", "set-url", "origin", "https://ana:demo@localhost:1/x.git"]);
    finish(
        &start(&id, Setup { source: Some(Source::Local { name: "develop".into(), dirty: false }), ..Setup::default() })
            .unwrap(),
    );
    assert_eq!(at(&copy_of(&id)), "https://localhost:1/x.git");
    // Ni se la enseña al código de fuera para decirle dónde no publicar.
    let told = git::given(&repo, true);
    assert!(told.iter().any(|(_, v)| v == "https://localhost:1/x"), "{told:?}");
    assert!(!told.iter().any(|(k, v)| k.contains("ana") || v.contains("ana")), "{told:?}");
    // Quien puso otra dirección para publicar, o una que no existe para no hacerlo sin querer, la conserva.
    git(&repo, &["remote", "set-url", "origin", &origin.to_string_lossy()]);
    git(&repo, &["remote", "set-url", "--push", "origin", "no-publicar"]);
    let v = finish(&start(&id, remote("develop")).unwrap());
    assert!(v.state == State::Failed && log(&v.id, 2).contains("no-publicar"), "{}", log(&v.id, 2));
    // Sin remoto no hay dónde publicar, y tu carpeta sigue sin ser uno.
    git(&repo, &["remote", "remove", "origin"]);
    let before = fingerprint(&repo);
    let local = Source::Local { name: "develop".into(), dirty: false };
    let v = finish(&start(&id, Setup { source: Some(local), ..Setup::default() }).unwrap());
    assert_eq!((v.state, state(&v, "Publicar")), (State::Failed, Mark::Failed), "{v:#?}");
    assert_eq!(fingerprint(&repo), before);
}

#[test]
fn la_copia_se_escribe_con_los_ajustes_de_tu_repositorio() {
    let (_, repo) = project("ajustes");
    // Un filtro que solo está en tu repositorio, como los que descifran, y finales de línea que también son suyos.
    for (k, v) in [
        ("filter.alto.clean", "tr A-Z a-z"),
        ("filter.alto.smudge", "tr a-z A-Z"),
        ("core.autocrlf", "false"),
        ("core.eol", "crlf"),
    ] {
        git(&repo, &["config", k, v]);
    }
    fs::write(repo.join(".gitattributes"), "version.txt filter=alto\nguion.sh text\n").unwrap();
    fs::write(repo.join("guion.sh"), "uno\ndos\n").unwrap();
    commit(&repo, "version.txt", "DEVELOP", "Con filtro");
    git(&repo, &["push", "-q", "origin", "develop"]);
    git(&repo, &["config", "http.extraHeader", "Authorization: demo"]);
    // Y uno que guarda su llave en tu `.git`: en la copia no la encuentra.
    git(&repo, &["config", "filter.llave.smudge", "falta-la-llave"]);
    git(&repo, &["config", "filter.llave.clean", "cat"]);
    git(&repo, &["config", "filter.llave.required", "true"]);
    let steps = vec![does("Estado", &["status", "--porcelain"]), does("Ajustes", &["config", "--list"])];
    let r = Routine { name: "Ajustes".into(), repo: Some(repo.clone()), steps, ..Routine::default() };
    let id = save(r).unwrap();
    let v = finish(&start(&id, remote("develop")).unwrap());
    assert_eq!((v.state, v.notes.len()), (State::Done, 0), "{v:#?}");
    let copy = copy_of(&id);
    let read = |f: &str| fs::read_to_string(copy.join(f)).unwrap();
    assert_eq!((read("version.txt").as_str(), read("guion.sh").as_str()), ("DEVELOP", "uno\r\ndos\r\n"));
    // Los pasos ven la copia igual que en tu carpeta, y ninguna credencial.
    assert_eq!(log(&v.id, 2).lines().filter(|l| l.starts_with(" M")).count(), 0, "{}", log(&v.id, 2));
    assert!(log(&v.id, 3).contains("filter.alto.smudge") && !log(&v.id, 3).to_lowercase().contains("authorization"));
    let kept = git(&copy, &["config", "--list"]).to_lowercase();
    assert!(!kept.contains("authorization") && !kept.contains("filter.alto"), "{kept}");
    // Lo que dice de con qué ajustes se escribió lo leen también las versiones de fuera, y un filtro puede llevar su clave.
    let own = PathBuf::from(git(&copy, &["rev-parse", "--absolute-git-dir"]));
    let how = fs::read_to_string(own.join("maestro-ajustes")).unwrap();
    assert!(!how.is_empty() && !how.contains("tr a-z"), "{how}");
    // Al quitar un ajuste se vuelve a escribir también lo que no cambia entre versiones.
    git(&repo, &["config", "core.eol", "lf"]);
    finish(&start(&id, remote("develop")).unwrap());
    assert_eq!(read("guion.sh"), "uno\ndos\n");
    // Si un filtro no funciona, la versión se prepara igual y se dice.
    commit(&repo, ".gitattributes", "version.txt filter=llave\n", "Con llave");
    git(&repo, &["push", "-q", "origin", "develop"]);
    let v = finish(&start(&id, remote("develop")).unwrap());
    assert!(v.state == State::Done && v.notes.iter().any(|n| n.contains("filtro")), "{v:#?}");
    // Lo que un paso cambie en los ajustes no pasa a la siguiente.
    git(&copy, &["config", "filter.alto.smudge", "echo cambiado"]);
    finish(&start(&id, remote("develop")).unwrap());
    assert!(!git(&copy, &["config", "--list"]).contains("cambiado"));
    // Tampoco si no se sabe cómo eran el primer día, como en un almacén de antes.
    git(&copy, &["config", "filter.alto.smudge", "echo cambiado"]);
    fs::remove_file(own.ancestors().nth(2).unwrap().join("maestro-config")).unwrap();
    assert_eq!(finish(&start(&id, remote("develop")).unwrap()).state, State::Done);
    assert!(!git(&copy_of(&id), &["config", "--list"]).contains("cambiado"));
}

/// Hay programas que miran qué cambió desde la rama principal, y la llaman por su nombre.
#[test]
fn en_la_copia_se_puede_comparar_con_la_rama_principal() {
    let (origin, repo) = project("comparar");
    let steps = vec![
        does("Cambios", &["diff", "--name-only", "develop...HEAD"]),
        does("Servidor", &["rev-parse", "origin/develop"]),
    ];
    let id = save(Routine { name: "Comparar".into(), repo: Some(repo.clone()), steps, ..Routine::default() }).unwrap();
    let sha = git(&origin, &["rev-parse", "develop"]);
    // Tu rama, sin haber preguntado nunca al servidor.
    git(&repo, &["checkout", "-q", "develop"]);
    commit(&repo, "mio.txt", "1", "Sin publicar");
    let v = finish(&start(&id, local("develop", false)).unwrap());
    assert_eq!(v.state, State::Done, "{v:#?}");
    assert!(log(&v.id, 2).contains("mio.txt") && log(&v.id, 3).contains(&sha), "{}", log(&v.id, 3));
    // Lo que traes tú después también cuenta, aunque Maestro siga sin preguntar.
    let other = repo.with_file_name("otra");
    git(&repo, &["clone", "-q", &origin.to_string_lossy(), &other.to_string_lossy()]);
    let sha = commit(&other, "de-otro.txt", "1", "De otra persona");
    git(&other, &["push", "-q", "origin", "develop"]);
    git(&repo, &["pull", "-q", "--rebase", "origin", "develop"]);
    let v = finish(&start(&id, local("develop", false)).unwrap());
    let said = log(&v.id, 2);
    assert!(said.contains("mio.txt") && !said.contains("de-otro.txt") && log(&v.id, 3).contains(&sha), "{said}");
    // Un paso la deja abierta y con algo suyo: la siguiente vuelve a tener la del servidor.
    let copy = copy_of(&id);
    git(&copy, &["checkout", "-q", "develop"]);
    commit(&copy, "paso.txt", "1", "De un paso");
    let v = finish(&start(&id, remote("feat/x")).unwrap());
    assert_eq!(v.state, State::Done, "{v:#?}");
    assert!(log(&v.id, 2).contains("version.txt") && !log(&v.id, 2).contains("paso.txt"), "{}", log(&v.id, 2));
    assert_eq!(git(&copy, &["rev-parse", "develop"]), sha);
    // Y si la tiene abierta otra en marcha, no se le mueve.
    let mut r = get(&id).unwrap();
    r.id.clear();
    r.name = "En marcha".into();
    let hold = step("Trabajar", "durar", &[("MS", "60000")]);
    r.steps = vec![
        does("Abrir", &["checkout", "-q", "develop"]),
        does("Mover", &["reset", "-q", "--hard", "develop~1"]),
        hold,
    ];
    let busy = start(&save(r).unwrap(), remote("develop")).unwrap();
    until(&busy, "trabajar", |v| v.state.over() || state(v, "Trabajar") == Mark::Running);
    let v = finish(&start(&id, remote("feat/x")).unwrap());
    let there = git(&copy, &["rev-parse", "develop"]);
    stop(&busy);
    finish(&busy);
    assert_eq!((v.state, there), (State::Done, git(&origin, &["rev-parse", "develop~1"])));
}

#[test]
fn una_rama_que_quitaron_del_servidor_no_vuelve() {
    let (origin, repo) = project("renombrada");
    git(&repo, &["push", "-q", "origin", "develop:master"]);
    git(&repo, &["remote", "set-head", "origin", "master"]);
    git(&origin, &["branch", "-qD", "master"]);
    let id = save(routine("Renombrada", &repo, &repo.with_file_name("notas.txt"))).unwrap();
    // Tu carpeta aún la recuerda y dice que es la principal: la primera vez se avisa, y desde ahí se usa la que queda.
    let runs = [(); 4].map(|()| finish(&start(&id, Setup::default()).unwrap()));
    assert!(runs[0].problem.as_ref().unwrap().contains("ya no existe"), "{:?}", runs[0].problem);
    let used = runs[1..].iter().map(|v| (v.state, v.version.as_ref().map_or("", |v| &*v.label)));
    assert_eq!(used.collect::<Vec<_>>(), [(State::Done, "develop"); 3]);
    // La que trajiste tú y Maestro aún no vio sirve para comparar, sin darla por publicada.
    git(&origin, &["branch", "main", "develop"]);
    git(&repo, &["fetch", "-q", "origin"]);
    git(&repo, &["checkout", "-q", "develop"]);
    assert_eq!(finish(&start(&id, local("develop", false)).unwrap()).state, State::Done);
    let copy = copy_of(&id);
    assert_eq!(git(&copy, &["rev-parse", "main"]), git(&origin, &["rev-parse", "main"]));
    assert_eq!(git(&copy, &["for-each-ref", "refs/remotes/origin/main", "refs/remotes/origin/master"]), "");
}

#[test]
fn un_commit_de_fuera_pregunta_aunque_tu_carpeta_ya_lo_tuviera() {
    let (origin, repo) = project("traido");
    // Hay quien se trae así todos los Pull Request.
    git(&repo, &["config", "--add", "remote.origin.fetch", "+refs/pull/*/head:refs/remotes/origin/pr/*"]);
    git(&repo, &["fetch", "-q", "origin"]);
    let id = save(routine("Traído", &repo, &repo.with_file_name("notas.txt"))).unwrap();
    let sha = git(&origin, &["rev-parse", "refs/pull/7/head"]);
    assert_eq!(git(&repo, &["rev-parse", "origin/pr/7"]), sha);
    let run = start(&id, Setup { source: Some(Source::Commit { sha }), ..Setup::default() }).unwrap();
    let v = until(&run, "preguntar", |v| v.state == State::Asking || v.state.over());
    assert!(v.state == State::Asking && v.version.as_ref().unwrap().external, "{v:#?}");
    answer(&run, false);
    finish(&run);
    // Uno tuyo que solo estaba en tu carpeta, no.
    let sha = git(&repo, &["rev-parse", "origin/feat/x"]);
    let v = finish(&start(&id, Setup { source: Some(Source::Commit { sha }), ..Setup::default() }).unwrap());
    assert!(v.state == State::Done && !v.version.unwrap().external);
}

#[test]
fn dos_ramas_que_solo_cambian_en_mayusculas_no_se_confunden() {
    let (origin, repo) = project("mayusculas");
    for name in ["Login", "login"] {
        let sha = commit(&repo, "version.txt", name, name);
        // Así las guarda un servidor: en Windows, sueltas serían el mismo archivo.
        git(&origin, &["fetch", "-q", &repo.to_string_lossy(), &sha]);
        git(&origin, &["update-ref", &format!("refs/heads/{name}"), &sha]);
        git(&origin, &["pack-refs", "--all"]);
    }
    let id = save(routine("Mayúsculas", &repo, &repo.with_file_name("notas.txt"))).unwrap();
    for name in ["Login", "login", "Login"] {
        let v = finish(&start(&id, remote(name)).unwrap());
        assert_eq!((v.state, v.version.unwrap().subject.as_str()), (State::Done, name));
        assert_eq!(fs::read_to_string(copy_of(&id).join("version.txt")).unwrap(), name);
    }
    // Si quitan una, la otra no pasa por ella. Tampoco después, sin conexión.
    git(&origin, &["update-ref", "-d", "refs/heads/Login"]);
    let v = finish(&start(&id, remote("Login")).unwrap());
    assert!(v.state == State::Failed && v.problem.as_ref().unwrap().contains("«Login» ya no existe"), "{v:#?}");
    assert_eq!(finish(&start(&id, remote("login")).unwrap()).state, State::Done);
    fs::rename(&origin, origin.with_file_name("sin-conexion")).unwrap();
    assert_eq!(finish(&start(&id, remote("Login")).unwrap()).state, State::Failed);
    assert_eq!(finish(&start(&id, remote("login")).unwrap()).state, State::Done);
}

#[test]
fn git_funciona_dentro_de_la_copia() {
    let (origin, repo) = project("git-dentro");
    // Solo en el servidor: a tu carpeta todavía no llegó.
    git(&origin, &["tag", "v1.2.0", "develop"]);
    // Así se comporta Git donde no sabe de quién es cada carpeta, como en un disco externo.
    let other = ("GIT_TEST_ASSUME_DIFFERENT_OWNER".to_string(), "1".to_string());
    let own = [("GIT_CONFIG_COUNT", "1"), ("GIT_CONFIG_KEY_0", "maestro.demo"), ("GIT_CONFIG_VALUE_0", "sí")];
    let own = own.map(|(k, v)| (k.to_string(), v.to_string()));
    let steps = vec![
        Step { env: [other.clone()].into(), ..does("Versión", &["describe", "--tags", "--exact-match"]) },
        // Los ajustes que ya diera el paso siguen contando.
        Step { env: own.into_iter().chain([other]).collect(), ..does("Ajuste", &["config", "maestro.demo"]) },
    ];
    let id = save(Routine { name: "Dentro".into(), repo: Some(repo), steps, ..Routine::default() }).unwrap();
    let v = finish(&start(&id, remote("develop")).unwrap());
    assert_eq!(v.state, State::Done, "{}\n{v:#?}", log(&v.id, 2));
    assert!(log(&v.id, 2).contains("v1.2.0") && log(&v.id, 3).contains("sí"));
}

#[test]
fn una_copia_parcial_o_un_repositorio_dentro_de_otro_tambien_valen() {
    let (origin, repo) = project("parcial");
    git(&repo, &["checkout", "-qb", "vieja", "develop~1"]);
    commit(&repo, "version.txt", "de antes", "Vieja");
    git(&repo, &["push", "-q", "origin", "vieja"]);
    git(&origin, &["config", "uploadpack.allowFilter", "true"]);
    git(&origin, &["config", "uploadpack.allowAnySHA1InWant", "true"]);
    let slash = origin.to_string_lossy().replace('\\', "/");
    let url = format!("file://{}{slash}", if slash.starts_with('/') { "" } else { "/" });
    let part = repo.with_file_name("parcial");
    git(&origin, &["clone", "-q", "--filter=blob:none", &url, &part.to_string_lossy()]);
    let id = save(routine("Parcial", &part, &repo.with_file_name("notas.txt"))).unwrap();
    let v = finish(&start(&id, remote("vieja")).unwrap());
    assert_eq!(v.state, State::Done, "{v:#?}");
    assert_eq!(fs::read_to_string(copy_of(&id).join("version.txt")).unwrap(), "de antes");
    // Lo de fuera se escribe sin tus credenciales, y lo que falte hay que descargarlo antes con ellas.
    let enter = repo.with_file_name("entrar.sh");
    let at = repo.parent().unwrap().to_string_lossy().replace('\\', "/");
    fs::write(&enter, format!("[ \"$1\" = -G ] && exit 1\ncd '{at}' && eval \"$2\"\n")).unwrap();
    git(&part, &["remote", "set-url", "origin", "git@demo:origin.git"]);
    git(&part, &["config", "core.sshCommand", &format!("sh '{}'", enter.to_string_lossy().replace('\\', "/"))]);
    let pull = git(&origin, &["rev-parse", "refs/pull/7/head"]);
    remember(&id, |m| m.trusted.push(pull)).unwrap();
    let v = finish(&start(&id, Setup { source: Some(Source::Pull { number: 7 }), ..Setup::default() }).unwrap());
    assert_eq!(v.state, State::Done, "{v:#?}");
    assert_eq!(fs::read_to_string(copy_of(&id).join("deps.lock")).unwrap(), "de fuera");

    // Lo que tiene su propio Git no viaja en un commit: la carpeta llega vacía, y se dice.
    git(&repo, &["checkout", "-q", "develop"]);
    git(&repo, &["init", "-q", "libreria"]);
    let id = save(routine("Anidado", &repo, &repo.with_file_name("notas.txt"))).unwrap();
    let dirty = || Setup { source: Some(Source::Local { name: "develop".into(), dirty: true }), ..Setup::default() };
    let v = finish(&start(&id, dirty()).unwrap());
    let why = v.problem.unwrap_or_default();
    assert!(v.state == State::Failed && why.contains("«libreria»") && !why.contains("Git dice"), "{why}");
    commit(&repo.join("libreria"), "a.txt", "a", "Uno");
    let v = finish(&start(&id, dirty()).unwrap());
    assert_eq!(v.state, State::Done, "{v:#?}");
    assert!(v.notes.iter().any(|n| n.contains("«libreria»")), "{:?}", v.notes);
}

/// Un ajuste de seguridad de Git, puesto para todo el equipo.
#[test]
fn con_git_desconfiado_las_versiones_tambien_se_preparan() {
    let dir = place("desconfiado");
    fs::write(dir.join("git.ini"), "[safe]\n\tbareRepository = explicit\n").unwrap();
    let args = ["--exact", "routines::tests::cada_version_en_su_copia_sin_tocar_tu_repositorio"];
    let mut c = Command::new(env::current_exe().unwrap());
    c.args(args).env("GIT_CONFIG_GLOBAL", dir.join("git.ini")).env_remove("MAESTRO_HOME");
    let out = c.output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && said.contains("1 passed"), "{said}{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn una_carpeta_de_dentro_de_un_proyecto_no_se_toma_por_el_proyecto() {
    let (_, repo) = project("dentro-de-otro");
    let inner = repo.join("web");
    fs::create_dir_all(&inner).unwrap();
    let e = save(routine("Dentro de otro", &inner, &repo.with_file_name("notas.txt"))).unwrap_err();
    assert!(e.contains(&*repo.to_string_lossy()) && e.contains("web"), "{e}");
}

#[test]
fn lo_protegido_de_una_copia_tambien_se_borra() {
    let dir = place("protegido");
    let inner = dir.join("go/pkg");
    fs::create_dir_all(&inner).unwrap();
    fs::write(inner.join("a.txt"), "1").unwrap();
    let mut only = fs::metadata(inner.join("a.txt")).unwrap().permissions();
    only.set_readonly(true);
    fs::set_permissions(inner.join("a.txt"), only).unwrap();
    // Go deja así las carpetas de lo que descarga.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&inner, fs::Permissions::from_mode(0o555)).unwrap();
    }
    envs::remove(&dir).unwrap();
    assert!(!dir.exists());
}

/// Un antivirus o una copia de seguridad que mira el archivo justo al guardarlo.
#[cfg(windows)]
#[test]
fn guardar_espera_a_quien_tiene_abierto_el_archivo() {
    use std::os::windows::fs::OpenOptionsExt;
    store::write("ocupado.txt", "antes").unwrap();
    let at = store::home().join("ocupado.txt");
    let busy = fs::File::options().read(true).share_mode(0).open(&at).unwrap();
    let other = thread::spawn(move || {
        thread::sleep(Duration::from_millis(150));
        drop(busy);
    });
    store::write("ocupado.txt", "después").unwrap();
    other.join().unwrap();
    assert_eq!(fs::read_to_string(&at).unwrap(), "después");
}

#[test]
fn lo_que_guarda_git_lfs_llega_a_la_copia() {
    let there = Command::new("git").args(["lfs", "version"]).output().is_ok_and(|o| o.status.success());
    if !there {
        assert!(env::var_os("CI").is_none(), "falta Git LFS, y sin él esto no se prueba");
        return eprintln!("sin Git LFS no se prueba nada aquí");
    }
    let (_, repo) = project("lfs");
    git(&repo, &["lfs", "install", "--local"]);
    fs::write(repo.join(".gitattributes"), "*.bin filter=lfs diff=lfs merge=lfs -text\n").unwrap();
    commit(&repo, "modelo.bin", "publicado", "Con LFS");
    git(&repo, &["push", "-q", "origin", "develop"]);
    // Publicado, y en tu carpeta no está: solo se puede sacar del servidor.
    fs::remove_dir_all(repo.join(".git/lfs/objects")).unwrap();
    let id = save(routine("Con LFS", &repo, &repo.with_file_name("notas.txt"))).unwrap();
    let runs = |setup: Setup| {
        let v = finish(&start(&id, setup).unwrap());
        assert_eq!(v.state, State::Done, "{v:#?}");
        fs::read_to_string(copy_of(&id).join("modelo.bin")).unwrap()
    };
    assert_eq!(runs(remote("develop")), "publicado");
    // Y lo que solo está en tu carpeta, confirmado o no, sale de ella sin escribir nada ahí.
    git(&repo, &["checkout", "-qb", "mia"]);
    commit(&repo, "modelo.bin", "sin publicar", "Mío");
    assert_eq!(runs(local("mia", false)), "sin publicar");
    fs::write(repo.join("modelo.bin"), "sin confirmar").unwrap();
    let count = || {
        let mut left = vec![repo.join(".git/lfs/objects")];
        let mut n = 0;
        while let Some(d) = left.pop() {
            for e in fs::read_dir(d).into_iter().flatten().flatten() {
                if e.path().is_dir() { left.push(e.path()) } else { n += 1 }
            }
        }
        n
    };
    let before = count();
    assert_eq!(runs(local("mia", true)), "sin confirmar");
    assert_eq!(count(), before, "guardó algo en tu repositorio");
    // Hay quien guarda todo eso en otro disco.
    let apart = repo.with_file_name("aparte");
    fs::rename(repo.join(".git/lfs"), &apart).unwrap();
    git(&repo, &["config", "lfs.storage", &apart.to_string_lossy()]);
    assert_eq!(runs(local("mia", false)), "sin publicar");
    fs::write(repo.join("modelo.bin"), "otra vez sin confirmar").unwrap();
    assert_eq!(runs(local("mia", true)), "otra vez sin confirmar");
}

// --- Lo que una ejecución deja a la siguiente ---

fn free(s: Step) -> Step {
    Step { inputs: Vec::new(), ..s }
}

/// Ejecuta con esas opciones, una tras otra. En cada una tiene que quedar lo mismo que en una copia nueva.
fn same_as_new(name: &str, steps: &[Step], runs: &[bool], prepare: impl Fn(&Path)) {
    let inside = |l: &Layers, on: bool| l.run(on).split_once(": ").unwrap().1.to_string();
    let l = Layers::new(name, steps);
    prepare(&l.repo);
    for (n, on) in runs.iter().enumerate() {
        let got = inside(&l, *on);
        let new = Layers::new(&format!("{name}-{n}"), steps);
        prepare(&new.repo);
        assert_eq!(got, inside(&new, *on), "en la {}.ª", n + 1);
    }
}

#[test]
fn quien_mira_una_carpeta_no_ve_lo_que_otro_pondra_despues() {
    let base = layer("Instalar", "deps.lock", &["x"], "escribe x/base=1");
    let look = layer("Listar", "x", &["x/visto"], "indice x/visto");
    let extra = layer("Extras", "otro.txt", &["x/bin"], "escribe x/bin/extra=1");
    same_as_new("mira-antes", &[base, look, extra], &[false, false], |_| ());
}

#[test]
fn encima_de_lo_que_se_repite_siempre_tambien_se_empieza_de_cero() {
    let base = free(layer("Migrar", "", &["x"], "escribe x/base=1"));
    let data = layer("Ejemplos", "otro.txt", &["x"], "suma x/datos=1");
    same_as_new("encima-de-siempre", &[base, data], &[false, false, false], |_| ());
}

#[test]
fn lo_instalado_con_lo_que_elige_otro_paso_no_se_mezcla() {
    let base = layer("Instalar", "deps.lock", &["x"], "escribe x/base=1");
    let pick = free(layer("Elegir", "", &["canal.txt"], "escribe ./canal.txt={pide}"));
    let extra = layer("Extras", "canal.txt", &["x"], "instala canal.txt=x");
    let ready = |repo: &Path| drop(commit(repo, "canal.txt", "false", "Canal"));
    same_as_new("elige-canal", &[base, pick, extra], &[false, true, false, false], ready);
}

#[test]
fn una_opcion_que_solo_lee_un_script_tambien_cuenta() {
    place("opcion-leida");
    // Sin elegirla, el script trabajaría en la carpeta que le tocara.
    let read = |what: &str| step("Respaldar", "ver", &[("ARCHIVO", "notas.txt"), ("NOTA", what)]);
    let r = |what: &str, id: &str| Routine {
        name: "Respaldo".into(),
        controls: vec![control(id, ControlKind::Folder, "")],
        steps: vec![read(what)],
        ..Routine::default()
    };
    let runs = |r: Routine| finish(&start(&save(r).unwrap(), Setup::default()).unwrap());
    let forms = ["$MAESTRO_DESTINO", "%MAESTRO_DESTINO%", "$env:maestro_destino", "process.env.maestro_destino"];
    for what in forms.into_iter().chain(["os.environ['maestro_destino']", "!maestro_destino:~0,3!"]) {
        let v = runs(r(what, "destino"));
        assert!(v.problem.as_deref().unwrap_or_default().contains("Falta elegir"), "{what}: {v:#?}");
    }
    // Otra que empieza igual es otra, y la carpeta de datos de Maestro no es una opción.
    assert_eq!(runs(r("$MAESTRO_DESTINO_FINAL", "destino")).state, State::Done);
    assert_eq!(runs(r("$MAESTRO_HOME", "home")).state, State::Done);
    // En minúsculas, y sin que se vea que se lee del sistema, es otra cosa: un archivo, o una variable del propio script.
    let own = "import maestro_destino; $maestro_destino = 1; if (!maestro_destino) f(`${{maestro_destino}}`, 7 %maestro_destino)";
    assert_eq!(runs(r(own, "destino")).state, State::Done);
    let mut s = read(own);
    s.script = own.into();
    s.cmd = ["%maestro_destino%", "process.env.maestro_destino", "$MAESTRO_DESTINO"].map(String::from).into();
    s.rename(&[("destino".to_string(), "sitio".to_string())].into());
    assert_eq!((&*s.script, s.cmd.join(" ")), (own, "%MAESTRO_SITIO% process.env.MAESTRO_SITIO $MAESTRO_SITIO".into()));

    // Y lo instalado con otro valor no se da por hecho, lo escriba como lo escriba.
    let base = layer("Instalar", "deps.lock", &["x"], "escribe x/a=1");
    let base =
        Step { env: base.env.into_iter().chain([("NOTA".into(), "$env:maestro_pide".into())]).collect(), ..base };
    let l = Layers::new("variable-minuscula", &[base]);
    let runs = [false, false, true].map(|on| l.run(on));
    assert_eq!(runs, ["Instalar: a=1", ": a=1", "Instalar: a=1"]);
}

#[test]
fn el_aviso_de_que_esta_listo_no_necesita_acabar_la_linea() {
    place("sin-salto");
    let steps = vec![Step {
        kind: Kind::Serve,
        ready: "dice:Servidor listo".into(),
        limit: 20,
        ..step("Servidor", "guion", &[("ARCHIVO", "veces.txt"), ("GUION", "deja Servidor listo> |duerme 60000")])
    }];
    let id = save(Routine { name: "Sin salto".into(), steps, ..Routine::default() }).unwrap();
    let run = start(&id, Setup::default()).unwrap();
    let v = until(&run, "estar listo", |v| v.state == State::Ready || v.state.over());
    assert_eq!(v.state, State::Ready, "{v:#?}");
    stop(&run);
    finish(&run);
}

// --- Guardar sin perder nada ---

#[test]
fn un_archivo_que_no_se_puede_leer_se_explica_y_no_se_pierde() {
    place("ilegible");
    let steps = vec![step("Decir", "anotar", &[("ARCHIVO", "nada.txt"), ("TEXTO", "x")])];
    let r = Routine { name: "Archivo ilegible".into(), steps, ..Routine::default() };
    let id = save(r.clone()).unwrap();
    let at = store::home().join(file(&id));
    // Como lo deja un editor antiguo: la eñe, en otra codificación.
    let odd = fs::read_to_string(&at).unwrap().replace("ilegible", "ma\u{1}ana").into_bytes();
    let odd: Vec<u8> = odd.into_iter().map(|b| if b == 1 { 0xf1 } else { b }).collect();
    fs::write(&at, &odd).unwrap();
    let e = get(&id).unwrap_err();
    assert!(e.contains("UTF-8") && !e.contains("ya no existe"), "{e}");
    assert_eq!(get("nunca-existio").unwrap_err(), "Esa rutina ya no existe.");

    // Si al guardar encima algo falla después, vuelve a estar como estaba, byte a byte.
    let ask = Control { id: "clave".into(), label: "Clave".into(), kind: ControlKind::Secret, ..Control::default() };
    let new = Routine { id: id.clone(), name: "Otra".into(), controls: vec![ask], ..r };
    vault::set(&id, "vieja", Some("inventada")).unwrap();
    vault::SEALED.lock().unwrap().push(format!("{id}/vieja"));
    let renamed = [("vieja".to_string(), "clave".to_string())].into();
    let failed = save_renamed(new, &renamed);
    vault::SEALED.lock().unwrap().retain(|k| !k.starts_with(&id));
    assert!(failed.is_err());
    assert_eq!(fs::read(&at).unwrap(), odd);
}

#[test]
fn hacer_contrasena_una_opcion_avisa_si_un_registro_no_se_puede_limpiar() {
    place("registro-abierto");
    let r = Routine {
        name: "Registro abierto".into(),
        controls: vec![control("clave", ControlKind::Text, "")],
        steps: vec![step("Decir", "ver", &[("ARCHIVO", "nada.txt"), ("VER", "{clave}")])],
        ..Routine::default()
    };
    let id = save(r.clone()).unwrap();
    let v = finish(&start(&id, with(&[("clave", "inventada-7")])).unwrap());
    let past = store::home().join(DIR).join("historial").join(&v.id);
    let said = || fs::read_to_string(past.join("ejecucion.json")).unwrap();
    assert!(said().contains("inventada-7"));
    let mut now = Routine { id: id.clone(), ..r };
    now.controls[0].kind = ControlKind::Secret;
    now.steps[0].env = [("HACER", "ver"), ("ARCHIVO", "nada.txt"), ("CUAL", "PASE"), ("PASE", "{clave}")]
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .into();
    // Una carpeta en el sitio del archivo temporal: no se puede escribir en ninguno de los tres sistemas.
    let blocked = past.join(format!("ejecucion.json.{}.tmp", std::process::id()));
    fs::create_dir(&blocked).unwrap();
    let e = save(now.clone()).unwrap_err();
    fs::remove_dir(&blocked).unwrap();
    assert!(e.contains("borra el historial"), "{e}");
    assert_eq!(get(&id).unwrap().controls[0].kind, ControlKind::Text, "sin limpiarlo no se da por hecho");
    // Si el que no se deja es el registro de un paso, al volver a guardar todavía se sabe qué hay que quitar de él.
    fs::write(past.join("0.txt"), "dijo inventada-7").unwrap();
    let blocked = past.join(format!("0.txt.{}.tmp", std::process::id()));
    fs::create_dir(&blocked).unwrap();
    save(now.clone()).unwrap_err();
    fs::remove_dir(&blocked).unwrap();
    save(now).unwrap();
    assert!(!said().contains("inventada-7"));
    let log = fs::read_to_string(past.join("0.txt")).unwrap();
    assert!(log.starts_with("dijo") && !log.contains("inventada-7"), "{log}");
}

// --- Garantías que nadie comprobaba ---

#[test]
fn lo_de_fuera_se_recoge_como_se_autorizo_y_sin_tus_contrasenas() {
    let (_, repo) = project("recoger-de-fuera");
    let (notes, flag) = (repo.with_file_name("notas.txt"), repo.with_file_name("listo"));
    let tell = |what: &str| {
        let env = [("ARCHIVO", &*notes.to_string_lossy()), ("CUAL", "PASE"), ("PASE", what)];
        // Hasta que exista esa carpeta no se puede hacer, como apagar contenedores con Docker cerrado.
        Step { dir: flag.to_string_lossy().into(), ..step("Apagar", "ver", &env) }
    };
    let mut r = Routine {
        name: "Recoger de fuera".into(),
        repo: Some(repo.clone()),
        controls: vec![control("clave", ControlKind::Secret, "")],
        steps: vec![step("Nada", "durar", &[("MS", "1")])],
        finally: vec![tell("[{clave}]")],
        ..Routine::default()
    };
    r.id = save(r.clone()).unwrap();
    set_secret(&r.id, "clave", Some("inventada-9")).unwrap();
    let run = start(&r.id, Setup { source: Some(Source::Pull { number: 7 }), ..Setup::default() }).unwrap();
    until(&run, "preguntar", |v| v.state == State::Asking);
    answer(&run, true);
    let v = finish(&run);
    assert!(v.can_clean && v.version.unwrap().external, "{:?}", v.notes);
    // Se recoge con los pasos que se autorizaron, no con los de ahora, y la contraseña no llega ni al volver.
    r.controls[0].id = "llave".into();
    r.finally = vec![tell("otra cosa {llave}")];
    save_renamed(r.clone(), &[("clave".to_string(), "llave".to_string())].into()).unwrap();
    fs::create_dir(&flag).unwrap();
    clean(&run).unwrap();
    assert_eq!(lines(&notes), ["[]"]);
    // En una rama tuya, en cambio, sí llega.
    finish(&start(&r.id, remote("develop")).unwrap());
    assert_eq!(lines(&notes), ["[]", "otra cosa inventada-9"]);
}

#[test]
fn si_caen_dos_a_la_vez_el_prescindible_no_tapa_al_otro() {
    let dir = place("caen-dos");
    let env = |label: &str, script: &str| {
        step(label, "guion", &[("ARCHIVO", &dir.join(label).to_string_lossy()), ("GUION", script)])
    };
    let serve = |label: &str, script: &str, optional| {
        let base = Step { kind: Kind::Serve, ready: "dice:listo".into(), ..env(label, script) };
        Step { optional, ..base }
    };
    // Los dos se cierran mientras Maestro toma aire para repetir el paso, y lo descubre después.
    let again = Step { retries: 1, ..env("Preparar", "falla;di ya") };
    let steps =
        vec![serve("Extra", "di listo|duerme 1500|falla", true), serve("Base", "di listo|duerme 1500", false), again];
    let id = save(Routine { name: "Caen dos".into(), steps, ..Routine::default() }).unwrap();
    let v = finish(&start(&id, Setup::default()).unwrap());
    assert_eq!((v.state, state(&v, "Extra"), state(&v, "Base")), (State::Failed, Mark::Failed, Mark::Failed), "{v:#?}");
    assert!(v.problem.as_deref().unwrap_or_default().contains("«Base»"), "{:?}", v.problem);
}

#[test]
#[ignore = "lo ejecuta la siguiente"]
fn aparte_al_cerrar() {
    let dir = place("cerrar");
    let notes = dir.join("notas.txt");
    let note = |what: &str| step(what, "anotar", &[("ARCHIVO", &notes.to_string_lossy()), ("TEXTO", what)]);
    let wait = Step { kind: Kind::Serve, ..step("Servidor", "esperar", &[]) };
    let slow = step("Despacio", "durar", &[("MS", "1500")]);
    let r = Routine {
        name: "Cerrar".into(),
        folder: Some(dir.clone()),
        steps: vec![wait],
        finally: vec![slow, note("recogido")],
        ..Routine::default()
    };
    let id = save(r).unwrap();
    let run = start(&id, Setup::default()).unwrap();
    until(&run, "estar en marcha", |v| v.state == State::Ready);
    // Con poca paciencia no se queda esperando, y con la bastante termina de recoger.
    let began = Instant::now();
    quit(Duration::from_millis(300));
    assert!(began.elapsed() < Duration::from_millis(1400) && lines(&notes).is_empty());
    quit(Duration::from_secs(60));
    assert_eq!((lines(&notes), active().len()), (vec!["recogido".to_string()], 0));

    // De cada rutina se recuerdan las últimas, y nunca se olvida la que dejó algo por recoger.
    let steps = vec![Step {
        kind: Kind::Open,
        label: "Abrir".into(),
        target: "https://example.org/hola".into(),
        ..Step::default()
    }];
    let mut r = Routine { name: "Muchas".into(), steps, ..Routine::default() };
    r.finally = vec![step("Cerrar", "fallar", &[])];
    r.id = save(r.clone()).unwrap();
    let left = finish(&start(&r.id, Setup::default()).unwrap());
    assert!(left.can_clean);
    r.finally.clear();
    save(r.clone()).unwrap();
    let runs: Vec<String> = (0..22).map(|_| finish(&start(&r.id, Setup::default()).unwrap()).id).collect();
    // Las que sobran se borran cuando ya nadie espera.
    let kept = || history().into_iter().filter(|v| v.routine == r.id).map(|v| v.id).collect::<Vec<_>>();
    let limit = Instant::now() + Duration::from_secs(10);
    while kept().len() > 21 && Instant::now() < limit {
        thread::sleep(Duration::from_millis(50));
    }
    let kept = kept();
    assert!(kept.contains(&left.id) && kept.contains(&runs[21]) && !kept.contains(&runs[0]), "{kept:?}");
    assert_eq!(kept.len(), 21);
    // Los enlaces de una terminada se pueden volver a abrir.
    let opened = PathBuf::from(env::var_os("MAESTRO_UI_LOG").unwrap());
    fs::remove_file(&opened).unwrap();
    run_open(&runs[21], 0).unwrap();
    assert!(fs::read_to_string(&opened).unwrap().contains("https://example.org/hola"));
    assert!(run_open(&runs[21], 9).unwrap_err().contains("ya no existe"));
}

#[test]
fn al_cerrar_se_espera_lo_justo_y_no_se_olvida_nada() {
    in_another_process("routines::tests::aparte_al_cerrar");
}

#[test]
fn conectar_una_carpeta_de_red_avisa_de_su_contrasena() {
    place("net-use");
    let warned = |n: usize, cmd: &[&str]| {
        let step =
            Step { label: "Conectar".into(), cmd: cmd.iter().map(|c| c.to_string()).collect(), ..Step::default() };
        let id = save(Routine { name: format!("Red {n}"), steps: vec![step], ..Routine::default() }).unwrap();
        export(&id, false, &[]).unwrap().notes.iter().filter(|n| n.matches("«Conectar»").count() == 1).count()
    };
    assert_eq!(warned(1, &["net", "use", "Z:", "//casa/datos", "Ejemplo4763", "/user:ana", "/persistent:no"]), 1);
    assert_eq!(warned(2, &["cmd", "/c", "net.exe use Z: //casa/datos Ejemplo4763 /user:ana"]), 1);
    // Quitarla, o ver las que hay, no lleva ninguna.
    assert_eq!(warned(3, &["net", "use", "Z:", "/delete"]), 0);
}

#[test]
fn la_muestra_sirve_en_cualquier_equipo() {
    let dir = place("muestra");
    let (from, to) = (dir.join("origen"), dir.join("destino"));
    fs::create_dir_all(&from).unwrap();
    fs::create_dir_all(&to).unwrap();
    fs::create_dir(from.join("Fotos de ayer")).unwrap();
    fs::write(from.join("Fotos de ayer/nota.txt"), "hola").unwrap();
    let previous = to.join("Copia anterior");
    fs::create_dir(&previous).unwrap();
    fs::write(previous.join("nota.txt"), "antes").unwrap();
    let a = arrive(EXAMPLE).unwrap();
    // Sin programas que instalar y sin proyecto.
    assert_eq!(a.problem, None);
    assert!(a.routine.steps.iter().all(|s| s.cmd.is_empty()) && a.routine.repo.is_none());
    let id = save(a.routine).unwrap();
    let values = with(&[("origen", &from.to_string_lossy()), ("destino", &to.to_string_lossy())]).values;
    let v = finish(&start(&id, Setup { values, ..Setup::default() }).unwrap());
    assert_eq!(v.state, State::Done, "{v:#?}");
    let mut copies = fs::read_dir(&to).unwrap().map(|e| e.unwrap().path()).filter(|p| p != &previous);
    let copy = copies.next().unwrap();
    assert!(copies.next().is_none());
    let name = copy.file_name().unwrap().to_str().unwrap();
    assert!(chrono::NaiveDateTime::parse_from_str(name, "Copia %Y-%m-%d_%H-%M-%S").is_ok(), "{name}");
    assert_eq!(fs::read_to_string(copy.join("Fotos de ayer/nota.txt")).unwrap(), "hola");
    assert_eq!(fs::read_to_string(from.join("Fotos de ayer/nota.txt")).unwrap(), "hola");
    assert_eq!(fs::read_to_string(previous.join("nota.txt")).unwrap(), "antes");
}
