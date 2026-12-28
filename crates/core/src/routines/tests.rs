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
    pub fn set(id: &str, control: &str, value: Option<&str>) -> Result<(), String> {
        let key = format!("{id}/{control}");
        if value.is_none() && STUCK.lock().unwrap().contains(&key) {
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
        "fallar" => {
            println!("algo iba bien");
            eprintln!("error: falta la pieza ñ");
            std::process::exit(3);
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
        }
        other => panic!("¿{other}?"),
    }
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
    assert_eq!(find("REPASO").unwrap().id, id);
    assert_eq!((find("nada de eso").is_none(), find("  ").is_none()), (true, true));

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
    for name in ["x.exe", "x.bat", "x.sh"] {
        assert!(crate::system::open_path(Path::new(name)).is_err(), "{name}");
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
    assert_eq!((envs_root(), lines(&notes).len()), (first, 1));
    fs::remove_dir_all(store::home()).unwrap();
}

#[test]
fn una_sola_ventana_ejecuta_y_la_carpeta_se_puede_cambiar() {
    let args = HELPER.map(|a| if a.ends_with("ayudante") { "routines::tests::aparte" } else { a });
    let out = Command::new(env::current_exe().unwrap()).args(args).env_remove("MAESTRO_HOME").output().unwrap();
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
    // Lo elegido se recuerda, y repetirla no suma ni arrastra nada de la anterior.
    let setup = Setup { values: [("demo".to_string(), "false".to_string())].into(), ..Setup::default() };
    let again = start(&id, setup).unwrap();
    assert_eq!(finish(&again).state, State::Done);
    assert_eq!(memory(&id).last.values["demo"], "false");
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
    ];
    r.steps.push(step("Entorno", "entorno", &[("CLAVE", "{clave}")]));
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
    assert!(v.question.is_some() && v.notes.iter().any(|n| n.contains("«Clave», «Mi cuaderno»")), "{v:#?}");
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
    assert!(said.lines().any(|l| l == "clave= token= cuaderno="), "{said}");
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
        assert!(v.can_clean && v.state == State::Done, "{v:#?}");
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
            ("ejecucion.json", "\"state\":\"done\",\"started\"", "\"state\":\"running\",\"started\""),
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
        return; // sin Python en el equipo no se puede comprobar más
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
