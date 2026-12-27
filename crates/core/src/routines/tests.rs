//! Las rutinas de verdad: con procesos, repositorios temporales y datos inventados.
//! El programa que ejecutan los pasos es esta misma prueba, para no depender de nada instalado salvo Git.

use super::{git::now, *};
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
    pub fn get(id: &str, control: &str) -> Option<String> {
        ALL.lock().unwrap().get(&format!("{id}/{control}")).cloned()
    }
    pub fn set(id: &str, control: &str, value: Option<&str>) -> Result<(), String> {
        let key = format!("{id}/{control}");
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
    until(run, "terminar", |v| v.state.over() && !active().iter().any(|a| a.id == run))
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
    assert!(bad(&|r| r.steps[0].inputs = vec!["../fuera".into()]).contains("dentro del proyecto"));
    assert!(bad(&|r| r.controls.push(switch("musica", false))).contains("dos opciones"));
    assert!(bad(&|r| r.controls[0].id = "datos".into()).contains("identificador propio"));
    assert!(parse(r#"{"name":"x","pasos":[]}"#).unwrap_err().contains("pasos"));
    assert!(get("../../fuera").is_err());
    // Un valor que ya no existe vuelve al de siempre.
    let values = r.values(&[("musica".to_string(), "quizá".to_string()), ("vieja".into(), "1".into())].into());
    assert_eq!(values, [("musica".to_string(), "true".to_string())].into());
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

// --- Con Git ---

fn git(dir: &Path, args: &[&str]) -> String {
    let who = ["-c", "user.name=Ana", "-c", "user.email=ana@example.com", "-c", "core.autocrlf=false"];
    let out = Command::new("git").arg("-C").arg(dir).args(who).args(args).output().unwrap();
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
        fs::metadata(repo.join(".git/index"))
            .unwrap()
            .modified()
            .unwrap()
            .elapsed()
            .unwrap()
            .as_secs()
            .min(1)
            .to_string(),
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
    let gone = finish(&start(&id, remote("no-existe")).unwrap());
    assert!(gone.problem.unwrap().contains("«no-existe» ya no existe"));
    drop_env(&env.name).unwrap();
    assert!(!envs_root().join(&env.name).exists());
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
    let run = start(&id, remote("develop")).unwrap();
    let v = ready(&run);
    assert_eq!((v.version.as_ref().unwrap().sha.as_str(), state(&v, "Instalar")), (sha.as_str(), Mark::Done));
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
    assert_eq!(v.state, State::Done, "{v:#?}");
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
    assert_eq!(v.state, State::Done, "{v:#?}");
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
    assert!(now() > 0);
}
