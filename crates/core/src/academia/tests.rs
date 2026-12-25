//! Un Moodle de mentira en 127.0.0.1. Ninguna prueba toca la red ni el almacén de credenciales real.

use super::*;
use std::{
    collections::{BTreeMap, HashMap},
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    sync::{Arc, LazyLock},
};

pub static VAULT: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());
pub mod vault {
    use super::{VAULT, hold};
    pub fn read(binding: &str) -> Result<Option<String>, String> {
        Ok(hold(&VAULT).get(binding).cloned())
    }
    pub fn write(binding: &str, token: &str) -> Result<(), String> {
        hold(&VAULT).insert(binding.into(), token.into());
        Ok(())
    }
    pub fn delete(binding: &str) -> Result<(), String> {
        hold(&VAULT).remove(binding);
        Ok(())
    }
}

static HOME: LazyLock<PathBuf> =
    LazyLock::new(|| std::env::temp_dir().join(format!("maestro-academia-{}", std::process::id())));
pub fn home() -> PathBuf {
    HOME.clone()
}

const TOKEN: &str = "fakeToken42";
const PASSWORD: &str = " contraseña+& ";

struct Fake {
    mode: &'static str,
    /// new, draft o submitted
    state: &'static str,
    drafts: u8,
    team: u8,
    statement: u8,
    delivered: &'static str,
    /// Cuántas veces se llamó cada función o ruta.
    calls: HashMap<String, usize>,
}
type Shared = Arc<Mutex<Fake>>;

/// Las pruebas comparten la sesión del proceso, así que van de una en una.
struct Lab {
    fake: Shared,
    root: String,
    dir: PathBuf,
    _turn: MutexGuard<'static, ()>,
}
impl Lab {
    fn new(mode: &'static str) -> Self {
        static TURN: Mutex<()> = Mutex::new(());
        let turn = hold(&TURN);
        let _ = fs::remove_dir_all(home());
        let dir = home().join("bajadas");
        fs::create_dir_all(&dir).unwrap();
        hold(&VAULT).clear();
        *hold(&ACTIVE) = None;
        *hold(&PENDING) = None;
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let root = format!("http://{}/campus/", server.local_addr().unwrap());
        let fake = Arc::new(Mutex::new(Fake {
            mode,
            state: "new",
            drafts: 1,
            team: 0,
            statement: 0,
            delivered: "informe.txt",
            calls: HashMap::new(),
        }));
        let (f, r) = (fake.clone(), root.clone());
        std::thread::spawn(move || {
            for c in server.incoming().flatten() {
                let (f, r) = (f.clone(), r.clone());
                std::thread::spawn(move || serve(c, &f, &r));
            }
        });
        Self { fake, root, dir, _turn: turn }
    }
    /// Con la sesión ya iniciada.
    fn logged(mode: &'static str) -> Self {
        let lab = Self::new(mode);
        let session = Session { site: lab.root.trim_end_matches('/').into(), account: "alumna".into() };
        *hold(&ACTIVE) = Some(Active { session, token: TOKEN.into(), private: None });
        lab
    }
    fn set(&self, f: impl FnOnce(&mut Fake)) {
        f(&mut self.fake.lock().unwrap());
    }
    fn calls(&self, what: &str) -> usize {
        self.fake.lock().unwrap().calls.get(what).copied().unwrap_or(0)
    }
    fn writes(&self) -> [usize; 3] {
        ["upload", "mod_assign_save_submission", "mod_assign_submit_for_grading"].map(|f| self.calls(f))
    }
    fn file(&self) -> PathBuf {
        let p = home().join("informe.txt");
        fs::write(&p, "fixture work").unwrap();
        p
    }
}
impl Drop for Lab {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(home());
    }
}

fn form(body: &str) -> HashMap<String, String> {
    let un = |s: &str| {
        let mut out = vec![];
        let b = s.as_bytes();
        let mut i = 0;
        while i < b.len() {
            if b[i] == b'%' {
                out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap());
                i += 3;
            } else {
                out.push(b[i]);
                i += 1;
            }
        }
        String::from_utf8(out).unwrap()
    };
    body.split('&').filter_map(|p| p.split_once('=')).map(|(k, v)| (un(k), un(v))).collect()
}

fn serve(mut c: TcpStream, fake: &Shared, root: &str) {
    let mut r = BufReader::new(c.try_clone().unwrap());
    let (mut first, mut len) = (String::new(), 0);
    r.read_line(&mut first).unwrap();
    loop {
        let mut h = String::new();
        if r.read_line(&mut h).unwrap_or(0) == 0 || h == "\r\n" {
            break;
        }
        let h = h.to_ascii_lowercase();
        assert!(!h.starts_with("cookie:") && !h.starts_with("authorization:"));
        if let Some(v) = h.strip_prefix("content-length:") {
            len = v.trim().parse().unwrap();
        }
    }
    let mut body = vec![0; len];
    r.read_exact(&mut body).unwrap();
    let route = first.split(' ').nth(1).unwrap_or("").trim_start_matches("/campus/");
    // `None` corta la conexión sin responder.
    let Some((status, head, out)) = answer(fake, root, route, &String::from_utf8(body).unwrap()) else { return };
    let _ = write!(c, "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n{head}\r\n{out}", out.len());
}

type Answer = Option<(u16, String, String)>;

fn answer(fake: &Shared, root: &str, route: &str, body: &str) -> Answer {
    let mut f = fake.lock().unwrap();
    let ok = |s: String| Some((200, "Content-Type: application/json\r\n".into(), s));
    let away = || Some((307, format!("Location: {root}otra\r\n"), TOKEN.into()));
    let count = |f: &mut Fake, k: &str| *f.calls.entry(k.into()).or_default() += 1;
    let site = root.trim_end_matches('/');

    if route.starts_with("lib/ajax/service-nologin.php") {
        assert!(!body.contains("alumna") && !body.contains(TOKEN));
        if f.mode == "config-redirect" {
            return away();
        }
        let kind = if f.mode == "sso" { 2 } else { 1 };
        let url = if f.mode == "other-site" { "https://otro.example.test" } else { site };
        return ok(format!(
            r#"[{{"error":false,"data":{{"httpswwwroot":"{url}","enablewebservices":1,"enablemobilewebservice":1,"typeoflogin":{kind},"showloginform":1}}}}]"#
        ));
    }
    if route == "otra" {
        count(&mut f, "otra");
        return ok("{}".into());
    }
    if route == "webservice/upload.php" {
        count(&mut f, "upload");
        assert!(
            body.contains(TOKEN)
                && body.contains("name=\"file_1\"; filename=\"informe.txt\"")
                && body.contains("\r\n\r\nfixture work\r\n--")
        );
        if f.mode == "file-rejected" {
            return ok(r#"[{"errortype":"fileoversized"}]"#.into());
        }
        if f.mode == "concurrent" {
            f.state = "draft";
        }
        return ok(
            r#"[{"component":"user","filearea":"draft","filename":"informe.txt","filepath":"/","itemid":723}]"#.into()
        );
    }
    let q = form(body);
    let get = |k: &str| q.get(k).map_or("", String::as_str);
    if route == "login/token.php" {
        count(&mut f, "login");
        assert_eq!(get("username"), "alumna");
        assert_eq!(get("service"), "moodle_mobile_app");
        return match (f.mode, get("password") == PASSWORD) {
            ("login-redirect", _) => away(),
            (_, true) => ok(format!(r#"{{"token":"{TOKEN}","privatetoken":"privado+&9"}}"#)),
            _ => ok(format!(r#"{{"errorcode":"invalidlogin","error":"{TOKEN}"}}"#)),
        };
    }
    if route == "webservice/pluginfile.php" {
        count(&mut f, "download");
        assert_eq!(get("token"), TOKEN);
        let text = match get("file") {
            "/15/mod_assign/introattachment/0/guía 1.pdf" => "PDF",
            "/15/assignsubmission_file/submission_files/214/informe.txt" => "TXT",
            x => panic!("adjunto inesperado: {x}"),
        };
        return match f.mode {
            "file-redirect" => away(),
            "file-denied" => ok(format!(r#"{{"errorcode":"accessexception","message":"{TOKEN}"}}"#)),
            "file-short" => Some((200, "Content-Disposition: attachment\r\n".into(), "P".into())),
            _ => Some((200, "Content-Disposition: attachment; filename=\"../../x.pdf\"\r\n".into(), text.into())),
        };
    }
    assert_eq!(route, "webservice/rest/server.php");
    assert_eq!((get("wstoken"), get("moodlewsrestformat")), (TOKEN, "json"));
    count(&mut f, get("wsfunction"));
    match get("wsfunction") {
        "core_webservice_get_site_info" => {
            match f.mode {
                "expired" => return ok(format!(r#"{{"errorcode":"invalidtoken","message":"{TOKEN}"}}"#)),
                "expired-debug" => return ok(r#"{"errorcode":"accessexception","debuginfo":"Invalid token - token expired - x"}"#.into()),
                "no-info" => return ok(r#"{"errorcode":"accessexception"}"#.into()),
                "redirect" => return away(),
                _ => {}
            }
            let site = if f.mode == "wrong-site" { "https://otro.example.test" } else { site };
            let names = [
                "mod_assign_get_assignments", "mod_assign_get_submission_status", "mod_assign_save_submission",
                "mod_assign_submit_for_grading", "core_enrol_get_users_courses", "core_course_get_contents", "tool_mobile_get_content",
            ];
            let names: Vec<_> = names.iter().filter(|n| f.mode != "no-attendance" || !n.starts_with("tool")).map(|n| format!(r#"{{"name":"{n}"}}"#)).collect();
            ok(format!(r#"{{"siteurl":"{site}","userid":42,"uploadfiles":1,"downloadfiles":1,"functions":[{}]}}"#, names.join(",")))
        }
        "mod_assign_get_assignments" => {
            let warnings = if f.mode == "partial" { "{}" } else { "" };
            let course = format!("Curso &amp; equipo&iacute; {TOKEN}");
            let many: String = if f.mode == "many" { (100..140).map(|i| "," .to_string() + &assignment(&f, root, i, "Serie", 0)).collect() } else { String::new() };
            ok(format!(
                r#"{{"warnings":[{warnings}],"courses":[{{"id":7,"fullname":"{course}","assignments":[{},{},{}{many}]}}]}}"#,
                assignment(&f, root, 12, "Tarea dos", 0),
                assignment(&f, root, 11, "Tarea <b>uno</b> fake\u{200b}Token42", 0),
                assignment(&f, root, 13, "Presencial", 1),
            ))
        }
        "mod_assign_get_submission_status" => {
            if f.mode == "broken-status" || f.mode == "uncertain" && f.calls.contains_key("mod_assign_save_submission") {
                return ok(format!("{{ X {TOKEN}"));
            }
            let state = if get("assignid") == "12" { "submitted" } else { f.state };
            let files = if state == "new" {
                String::new()
            } else {
                let url = format!("{root}webservice/pluginfile.php/15/assignsubmission_file/submission_files/214/informe.txt?token={TOKEN}");
                format!(r#"{{"filename":"{}","filepath":"/","filesize":{},"fileurl":"{url}"}}"#, f.delivered, if f.mode == "tiny" { 3 } else { 12 })
            };
            let key = if f.team == 1 { "teamsubmission" } else { "submission" };
            let (edit, send) = ((state == "new") as u8, (state == "draft") as u8);
            ok(format!(
                r#"{{"warnings":[],"lastattempt":{{"submissionsenabled":1,"caneditowner":{edit},"cansubmit":{send},"extensionduedate":{},"{key}":{{"id":214,"status":"{state}","attemptnumber":0,"plugins":[{{"type":"file","fileareas":[{{"area":"submission_files","files":[{files}]}}]}}]}}}},"assignmentdata":{{"activity":"<div>Actividad ampliada</div>"}}}}"#,
                if get("assignid") == "11" { 1_900_000_000 } else { 0 }
            ))
        }
        "mod_assign_save_submission" => {
            assert_eq!((get("assignmentid"), get("plugindata[files_filemanager]")), ("11", "723"));
            match f.mode {
                "save-denied" => return ok(format!(r#"{{"errorcode":"nopermissions","message":"{TOKEN}"}}"#)),
                "save-warning" => return ok(r#"[{"warningcode":"couldnotsavesubmission"}]"#.into()),
                _ => {}
            }
            f.state = if f.drafts == 1 { "draft" } else { "submitted" };
            if f.mode == "lost" { None } else { ok("[]".into()) }
        }
        "mod_assign_submit_for_grading" => {
            assert_eq!(get("acceptsubmissionstatement"), f.statement.to_string());
            f.state = "submitted";
            if f.mode == "other-file" {
                f.delivered = "otro.txt";
            }
            ok("[]".into())
        }
        "core_enrol_get_users_courses" => {
            assert_eq!(get("userid"), "42");
            ok(r#"[{"id":7,"fullname":"Redes"},{"id":8,"fullname":"Cerrado"},{"id":9,"fullname":"Vacío"}]"#.into())
        }
        "core_course_get_contents" => match get("courseid") {
            "7" => ok(r#"[{"modules":[{"id":99,"modname":"attendance","name":"Registro","uservisible":1},{"id":98,"modname":"attendance","name":"Oculto","uservisible":0},{"id":"99&userid=1","modname":"attendance","name":"Raro"}]}]"#.into()),
            "8" => ok(r#"{"errorcode":"nopermissions"}"#.into()),
            _ => ok("[]".into()),
        },
        "tool_mobile_get_content" => {
            assert_eq!((get("args[0][value]"), get("args[1][value]"), get("args[2][value]")), ("99", "7", "42"));
            let row = |k: &str, n: &str| format!("<ion-row><ion-col>{{{{ 'plugin.mod_attendance.{k}' | translate }}}}</ion-col><ion-col> <b>{n}</b>&nbsp;</ion-col></ion-row>");
            let done = if f.mode == "impossible" { "40" } else { "26" };
            ok(format!(r#"{{"disabled":false,"templates":[{{"html":"<ion-grid>{}{}{}</ion-grid>"}}]}}"#, row("sessionscompleted", done), row("percentagesessionscompleted", if f.mode == "sin porcentaje" { "-" } else { "87,5%" }), row("sessionstotal", "31")))
        }
        x => panic!("función inesperada: {x}"),
    }
}

fn assignment(f: &Fake, root: &str, id: u32, name: &str, none: u8) -> String {
    let due = if id == 11 { 1_800_000_000 } else { 0 };
    let evil = "../CON";
    format!(
        r#"{{"id":{id},"course":7,"cmid":{},"name":"{name}","duedate":{due},"nosubmissions":{none},"teamsubmission":{},"requiresubmissionstatement":{},"submissiondrafts":{},"submissionstatement":"<p>Declaro autoría.</p>","intro":"<p>Lee la gu&iacute;a</p><script>secret()</script><b>Texto</b> https://test.invalid/?token={TOKEN} &lt;x&gt; {TOKEN}","configs":[{{"subtype":"assignsubmission","plugin":"file","name":"maxfilesubmissions","value":"{}"}},{{"subtype":"assignsubmission","plugin":"comments","name":"enabled","value":"1"}}],"introattachments":[{{"filename":"guía 1.pdf","filesize":3,"fileurl":"{root}webservice/pluginfile.php/15/mod_assign/introattachment/0/gu%C3%ADa%201.pdf?forcedownload=1"}},{{"filename":"{evil}","filesize":3,"fileurl":"https://otro.example.test/campus/pluginfile.php/15/mod_assign/intro/x.pdf"}}]}}"#,
        id + 100,
        f.team,
        f.statement,
        f.drafts,
        if f.mode == "no-limit" { 0 } else { 10 },
    )
}

/// El mensaje de error, comprobando de paso que no lleva secretos.
fn error<T>(r: Result<T, String>) -> String {
    let e = r.err().expect("tenía que fallar");
    assert!(!e.contains(TOKEN) && !e.contains(PASSWORD), "{e}");
    e
}

#[test]
fn valida_el_sitio_y_conserva_la_huella_de_la_0_9() {
    let s = Site::parse(" https://MOODLE.example.test:443/campus/ ").unwrap();
    assert_eq!(s.endpoint(), "https://moodle.example.test/campus/webservice/rest/server.php");
    assert_eq!(s.name(), "https://moodle.example.test/campus");
    assert_eq!(Site::parse("https://moodle.example.test").unwrap().url(""), "https://moodle.example.test/");
    // Calculada con Get-MaestroMoodleEndpointBinding de la versión en PowerShell.
    assert_eq!(
        s.binding("estudiante-ficticio"),
        "moodle-mobile-sha256:2F3499A0542922E133C9DB1FC0D4C5279A4D538FDD45BC01B77295AA88105878"
    );
    for bad in [
        "http://moodle.example.test",
        "https://user@moodle.example.test",
        "https://u:p@moodle.example.test",
        "https://moodle.example.test#x",
        "https://moodle.example.test/campus?wstoken=x",
        "https://moodle.example.test/../x",
        "https://moodle.example.test/%2e/x",
        "https://moodle.example.test//x",
        "https://moodle.example.test:0",
        "https://moodle.example.test:99999",
        "https://moodle..test",
        "https://moodle.example.test/webservice/rest/server.php",
        "https://",
        "moodle.example.test",
    ] {
        assert!(Site::parse(bad).is_none(), "{bad}");
    }
}

#[test]
fn inicia_recuerda_recupera_y_olvida() {
    let lab = Lab::new("");
    assert_eq!(session(), None);
    assert!(error(agenda()).contains("mst conectar"));
    // Sin recordar: solo en memoria.
    let s = login(&lab.root, " alumna ", PASSWORD, false).unwrap();
    assert_eq!(s, Session { site: lab.root.trim_end_matches('/').into(), account: "alumna".into() });
    assert_eq!(session().as_ref(), Some(&s));
    assert!(hold(&VAULT).is_empty() && !home().join("academia.json").exists());
    assert_eq!(agenda().unwrap().tasks.len(), 3);
    // Recordando: el token va al almacén y el archivo no tiene secretos.
    login(&lab.root, "alumna", PASSWORD, true).unwrap();
    assert_eq!(hold(&VAULT).values().collect::<Vec<_>>(), [TOKEN]);
    let file = fs::read_to_string(home().join("academia.json")).unwrap();
    assert!(!file.contains(TOKEN) && file.contains("alumna"), "{file}");
    // Otro arranque de Maestro.
    *hold(&ACTIVE) = None;
    assert_eq!(session().as_ref(), Some(&s));
    assert_eq!(agenda().unwrap().tasks.len(), 3);
    // Sesión de la 0.9: hay token, pero no academia.json.
    *hold(&ACTIVE) = None;
    fs::remove_file(home().join("academia.json")).unwrap();
    let logins = lab.calls("login");
    login(&lab.root, "alumna", "", true).unwrap();
    assert_eq!((lab.calls("login"), saved()), (logins, Some(s)));

    // Cambiar de cuenta no deja atrás el token de la anterior.
    let other = Session { site: lab.root.clone(), account: "otra".into() };
    vault::write(&Site::parse(&other.site).unwrap().binding(&other.account), "token-de-otra").unwrap();
    save(&other).unwrap();
    login(&lab.root, "alumna", PASSWORD, true).unwrap();
    assert_eq!(hold(&VAULT).values().collect::<Vec<_>>(), [TOKEN]);

    forget().unwrap();
    assert!(session().is_none() && hold(&VAULT).is_empty() && !home().join("academia.json").exists());
    forget().unwrap();
    assert!(error(login(&lab.root, "alumna", "", true)).contains("contraseña"));
}

#[test]
fn rechaza_accesos_sin_mandar_la_clave_de_mas() {
    let lab = Lab::new("");
    assert!(error(login(&lab.root, "alumna", "mala", true)).contains("usuario o la contraseña"));
    assert_eq!(lab.calls("login"), 1);
    for (mode, text) in [("sso", "SSO"), ("config-redirect", "redirigir"), ("other-site", "su dirección es otra")] {
        lab.set(|f| f.mode = mode);
        assert!(error(login(&lab.root, "alumna", PASSWORD, true)).contains(text), "{mode}");
        assert_eq!(lab.calls("login"), 1, "{mode}: la contraseña no debía salir");
    }
    lab.set(|f| f.mode = "login-redirect");
    assert!(error(login(&lab.root, "alumna", PASSWORD, true)).contains("redirigir"));
    assert_eq!(lab.calls("otra"), 0);
    lab.set(|f| f.mode = "expired");
    let binding = Site::parse(&lab.root).unwrap().binding("alumna");
    vault::write(&binding, TOKEN).unwrap();
    assert!(error(login(&lab.root, "alumna", "", true)).contains("venció"));
    assert!(session().is_none() && !home().join("academia.json").exists());
    assert!(error(login("http://moodle.example.test", "alumna", PASSWORD, true)).contains("HTTPS"));
    assert!(error(login(&lab.root, "  ", PASSWORD, true)).contains("usuario"));
}

#[test]
fn la_agenda_ordena_y_no_inventa_estados() {
    let lab = Lab::logged("");
    let a = agenda().unwrap();
    let got: Vec<_> = a.tasks.iter().map(|t| (t.id, t.state, t.due)).collect();
    // La prórroga alarga el plazo de la 11.
    assert_eq!(
        got,
        [(11, State::Pending, Some(1_900_000_000)), (13, State::NotRequired, None), (12, State::Submitted, None)]
    );
    assert_eq!(
        (a.tasks[0].name.as_str(), a.tasks[0].course.as_str()),
        ("Tarea uno [oculto]", "Curso & equipoí [oculto]")
    );
    assert_eq!((a.warning, a.demo, lab.calls("mod_assign_get_submission_status")), (None, false, 2));

    lab.set(|f| f.mode = "many");
    assert_eq!(agenda().unwrap().tasks.len(), 43);
    lab.set(|f| f.mode = "partial");
    assert!(agenda().unwrap().warning.is_some());
    lab.set(|f| f.mode = "broken-status");
    let a = agenda().unwrap();
    assert!(a.warning.is_some() && a.tasks.iter().filter(|t| t.state == State::Unknown).count() == 2);
    for (mode, text) in [
        ("expired", "mst conectar"),
        ("expired-debug", "mst conectar"),
        ("redirect", "redirigir"),
        ("wrong-site", "distinta"),
    ] {
        lab.set(|f| f.mode = mode);
        assert!(error(agenda()).contains(text), "{mode}");
    }
    assert_eq!(lab.calls("otra"), 0);
}

#[test]
fn el_detalle_se_puede_mostrar_sin_riesgo() {
    let lab = Lab::logged("");
    let d = detail(7, 11).unwrap();
    assert_eq!(d.description, "Lee la guía\nTexto [enlace oculto] x [oculto]\n\nActividad ampliada");
    assert_eq!(d.url, Some(format!("{}mod/assign/view.php?id=111", lab.root)));
    assert_eq!((d.upload.clone(), d.submit.is_err(), d.statement.clone()), (Ok(Effect::Draft), true, None));
    let names: Vec<_> = d.attachments.iter().map(|f| (f.name.as_str(), f.blocked.is_some())).collect();
    assert_eq!(names, [("guía 1.pdf", false), (".._CON", true)]);
    let shown = serde_json::to_string(&d).unwrap();
    assert!(!shown.contains(TOKEN) && !shown.contains("otro.example.test") && !shown.contains("pluginfile"));
    assert!(error(detail(7, 99)).contains("ya no muestra"));
}

#[test]
fn las_rutas_de_adjuntos_no_salen_del_sitio() {
    let s = Site::parse("https://moodle.example.test/campus").unwrap();
    let base = "https://moodle.example.test/campus/webservice/pluginfile.php";
    let get = |url: &str| s.attachment(url, None, TOKEN);
    assert_eq!(
        get(&format!("{base}/15/mod_assign/intro/0/a%20b.pdf?x=1")).as_deref(),
        Some("/15/mod_assign/intro/0/a b.pdf")
    );
    assert_eq!(
        get("https://MOODLE.example.test:443/campus/pluginfile.php?file=%2F15%2Fmod_assign%2Fintro%2Fa+b.pdf&token=x")
            .as_deref(),
        Some("/15/mod_assign/intro/a b.pdf")
    );
    for bad in [
        format!("{base}/15/mod_assign/intro/../../../secreto"),
        format!("{base}/15/mod_assign/intro/%2e%2e/secreto"),
        format!("{base}/15/mod_assign/intro/..%2fsecreto"),
        format!("{base}/15/mod_assign/intro/a%5cb"),
        format!("{base}/15/mod_assign/intro/a%2525b"),
        format!("{base}/15/mod_assign/intro//a"),
        format!("{base}/15/mod_assign/intro/"),
        format!("{base}/15/mod_assign/intro/a%00"),
        format!("{base}/15/mod_assign/intro/{TOKEN}"),
        format!("{base}/15/user/private/a.pdf"),
        format!("{base}/x/mod_assign/intro/a.pdf"),
        format!("{base}/15/mod_assign/intro/a.pdf#x"),
        format!("{base}?file=/15/mod_assign/intro/../a"),
        base.replace("campus", "otro") + "/15/mod_assign/intro/a.pdf",
        "https://otro.example.test/campus/pluginfile.php/15/mod_assign/intro/a.pdf".into(),
        "https://moodle.example.test@otro.example.test/campus/pluginfile.php/15/mod_assign/intro/a.pdf".into(),
        "http://moodle.example.test/campus/pluginfile.php/15/mod_assign/intro/a.pdf".into(),
    ] {
        assert_eq!(get(&bad), None, "{bad}");
    }
    let sent = format!("{base}/15/assignsubmission_file/submission_files/214/a.pdf");
    assert!(s.attachment(&sent, Some(214), TOKEN).is_some());
    assert!(s.attachment(&sent, Some(215), TOKEN).is_none() && get(&sent).is_none());
}

#[test]
fn limpia_nombres_y_textos() {
    use moodle::{decode, file_name};
    for (from, to) in [
        ("../../x.pdf", ".._.._x.pdf"),
        ("CON.txt", "_CON.txt"),
        ("a:b?.txt. ", "a_b_.txt"),
        ("..", "_"),
        ("", "_"),
        ("Práctica ñ.pdf", "Práctica ñ.pdf"),
        ("com¹", "_com¹"),
    ] {
        assert_eq!(file_name(from), to);
    }
    assert!(file_name(&"ñ".repeat(400)).len() <= 180);
    assert_eq!(decode("&aacute;&#241;&#x20AC;&amp;lt; &nada; & x"), "áñ€&lt; &nada; & x");
    let secret = "a+b&c/d";
    let m = Moodle::new(Site::parse("https://moodle.example.test").unwrap(), "x", secret.into(), Some("priv".into()))
        .unwrap();
    assert_eq!(m.line("1 a+b&amp;c/d 2 a%2Bb%26c%2Fd 3 priv"), "1 [oculto] 2 [oculto] 3 [oculto]");
    assert_eq!(m.line("<!-- x --><style>y</style>a\u{1b}[31m<script>sin cierre"), "a [31m");
    assert_eq!(m.body("<p>uno</p><p>dos<br>tres</p>\u{7}"), "uno\ndos\ntres");
    assert_eq!(m.line("ver x?sesskey=abc y //cdn.test/z"), "ver [enlace oculto] y [enlace oculto]");
}

#[test]
fn descarga_sin_pisar_archivos() {
    let lab = Lab::logged("");
    let d = detail(7, 11).unwrap();
    let (good, bad) = (&d.attachments[0].id, &d.attachments[1].id);
    let one = download(7, 11, good, &lab.dir).unwrap();
    assert_eq!(one, lab.dir.join("guía 1.pdf"));
    fs::write(&one, "mío").unwrap();
    let two = download(7, 11, good, &lab.dir).unwrap();
    assert_eq!(two, lab.dir.join("guía 1 (2).pdf"));
    assert_eq!((fs::read_to_string(&one).unwrap(), fs::read_to_string(&two).unwrap()), ("mío".into(), "PDF".into()));
    assert!(error(download(7, 11, bad, &lab.dir)).contains("ruta de descarga"));
    assert!(error(download(7, 12, good, &lab.dir)).contains("ya no está"));
    assert!(error(download(7, 11, good, &lab.dir.join("no"))).contains("carpeta"));
    assert_eq!(lab.calls("download"), 2);
    for (mode, text) in [("file-redirect", "redirigir"), ("file-denied", "denegó"), ("file-short", "tamaño")] {
        lab.set(|f| f.mode = mode);
        assert!(error(download(7, 11, good, &lab.dir)).contains(text), "{mode}");
    }
    // Lo entregado se baja solo cuando la entrega está enviada.
    lab.set(|f| (f.mode, f.state) = ("tiny", "draft"));
    let d = detail(7, 11).unwrap();
    assert!(error(download(7, 11, &d.submitted[0].id, &lab.dir)).contains("ya enviada"));
    lab.set(|f| f.state = "submitted");
    let d = detail(7, 11).unwrap();
    let p = download(7, 11, &d.submitted[0].id, &lab.dir).unwrap();
    assert_eq!(fs::read_to_string(p).unwrap(), "TXT");
    assert_eq!(fs::read_dir(&lab.dir).unwrap().count(), 3, "no quedan temporales");
}

#[test]
fn entrega_en_dos_pasos_verificada() {
    let lab = Lab::logged("");
    lab.set(|f| f.statement = 1);
    let p = plan(7, 11, Some(&lab.file())).unwrap();
    assert_eq!(
        (p.effect, p.files.len(), p.files[0].name.as_str(), p.files[0].size),
        (Effect::Draft, 1, "informe.txt", Some(12))
    );
    assert_eq!(lab.writes(), [0, 0, 0], "preparar no escribe");
    assert!(error(confirm("otro")).contains("ya no está"));
    let d = confirm(&p.id).unwrap();
    assert_eq!((d.task.state, d.submit.clone(), d.upload.is_err()), (State::Draft, Ok(()), true));
    assert_eq!(lab.writes(), [1, 1, 0]);
    assert!(error(confirm(&p.id)).contains("ya no está"), "un plan se usa una vez");
    assert!(error(plan(7, 11, Some(&lab.file()))).contains("ya tiene una entrega"));

    let p = plan(7, 11, None).unwrap();
    assert_eq!(
        (p.effect, p.statement.as_deref(), p.files[0].name.as_str()),
        (Effect::Final, Some("Declaro autoría."), "informe.txt")
    );
    assert_eq!(confirm(&p.id).unwrap().task.state, State::Submitted);
    assert_eq!(lab.writes(), [1, 1, 1]);

    // Sin borradores, guardar ya es entregar, y la respuesta perdida se resuelve mirando el estado.
    lab.set(|f| (f.mode, f.state, f.drafts, f.statement) = ("lost", "new", 0, 0));
    let p = plan(7, 11, Some(&lab.file())).unwrap();
    assert_eq!(p.effect, Effect::Final);
    assert_eq!(confirm(&p.id).unwrap().task.state, State::Submitted);
    assert_eq!(lab.writes(), [2, 2, 1]);
}

#[test]
fn un_plan_viejo_no_escribe() {
    let lab = Lab::logged("");
    let file = lab.file();
    let p = plan(7, 11, Some(&file)).unwrap();
    lab.set(|f| f.state = "draft");
    assert!(error(confirm(&p.id)).contains("cambió"));
    lab.set(|f| f.state = "new");

    let p = plan(7, 11, Some(&file)).unwrap();
    fs::write(&file, "fixture WORK").unwrap();
    assert!(error(confirm(&p.id)).contains("El archivo cambió"));

    let p = plan(7, 11, Some(&lab.file())).unwrap();
    hold(&PENDING).as_mut().unwrap().expires = Instant::now();
    assert!(error(confirm(&p.id)).contains("caducó"));

    let p = plan(7, 11, Some(&file)).unwrap();
    hold(&ACTIVE).as_mut().unwrap().session.account = "otra".into();
    assert!(error(confirm(&p.id)).contains("sesión de Moodle cambió"));
    hold(&ACTIVE).as_mut().unwrap().session.account = "alumna".into();

    let p = plan(7, 11, Some(&file)).unwrap();
    let other = fs::File::create(home().join("academia.lock")).unwrap();
    other.lock().unwrap();
    assert!(error(confirm(&p.id)).contains("en curso"));
    drop(other);
    assert_eq!(lab.writes(), [0, 0, 0]);

    // Cambia mientras sube: el archivo quedó en el área temporal, la entrega no se toca.
    lab.set(|f| f.mode = "concurrent");
    let p = plan(7, 11, Some(&file)).unwrap();
    assert!(error(confirm(&p.id)).contains("cambió"));
    assert_eq!(lab.writes(), [1, 0, 0]);
}

#[test]
fn un_rechazo_nunca_se_cuenta_como_exito() {
    let lab = Lab::logged("");
    let file = lab.file();
    for (mode, text, writes) in [
        ("save-denied", "Tu entrega sigue como estaba", [1, 1, 0]),
        ("save-warning", "Tu entrega sigue como estaba", [1, 1, 0]),
        ("file-rejected", "no aceptó el archivo", [1, 0, 0]),
        ("uncertain", "antes de reintentar", [1, 1, 0]),
    ] {
        lab.set(|f| {
            (f.mode, f.state) = (mode, "new");
            f.calls.clear();
        });
        let p = plan(7, 11, Some(&file)).unwrap();
        assert!(error(confirm(&p.id)).contains(text), "{mode}");
        assert_eq!(lab.writes(), writes, "{mode}");
    }
    lab.set(|f| (f.mode, f.state) = ("other-file", "draft"));
    let p = plan(7, 11, None).unwrap();
    assert!(error(confirm(&p.id)).contains("antes de reintentar"));
}

#[test]
fn no_ofrece_lo_que_no_puede_garantizar() {
    let lab = Lab::logged("");
    let file = lab.file();
    lab.set(|f| f.team = 1);
    let d = detail(7, 11).unwrap();
    assert!(d.upload.as_ref().unwrap_err().contains("grupo") && d.submit.as_ref().unwrap_err().contains("grupo"));
    assert!(error(plan(7, 11, Some(&file))).contains("grupo") && error(plan(7, 11, None)).contains("grupo"));
    lab.set(|f| f.team = 0);
    for (mode, text) in [
        ("no-info", "no escribe"),
        ("no-limit", "límite de archivos"),
        ("partial", "a medias"),
        ("broken-status", "verificar"),
    ] {
        lab.set(|f| f.mode = mode);
        assert!(error(plan(7, 11, Some(&file))).contains(text), "{mode}");
    }
    lab.set(|f| (f.mode, f.drafts, f.statement) = ("", 0, 1));
    assert!(error(plan(7, 11, Some(&file))).contains("declaración"));
    lab.set(|f| f.statement = 0);
    fs::write(&file, "").unwrap();
    for bad in [file, home(), home().join("no-existe.txt"), PathBuf::from(r"\\equipo\carpeta\x.txt")] {
        assert!(error(plan(7, 11, Some(&bad))).contains("Elige un archivo"));
    }
    assert_eq!(lab.writes(), [0, 0, 0]);
}

#[test]
fn asistencia_solo_cuenta_lo_que_moodle_publica() {
    let lab = Lab::logged("");
    let url = Some(format!("{}mod/attendance/view.php?id=99", lab.root));
    let got = |a: Vec<Attendance>| a.into_iter().map(|a| (a.course, a.name, a.sessions, a.url)).collect::<Vec<_>>();
    let rows = got(attendance().unwrap());
    assert_eq!(
        rows,
        [
            ("Redes".into(), "Registro".into(), Some((26, 31)), url),
            ("Redes".into(), "Raro".into(), None, None),
            ("Cerrado".into(), "Asistencia".into(), None, None),
        ]
    );
    assert_eq!(attendance().unwrap()[0].percent, Some(88));
    lab.set(|f| f.mode = "sin porcentaje");
    let plain = attendance().unwrap().remove(0);
    assert_eq!((plain.sessions, plain.percent), (Some((26, 31)), None));
    lab.set(|f| f.mode = "impossible");
    assert_eq!(attendance().unwrap()[0].sessions, None);
    lab.set(|f| f.mode = "no-attendance");
    assert!(error(attendance()).contains("no disponible"));
}

#[test]
fn la_demo_mezcla_estados() {
    let a = demo();
    assert!(a.demo && a.warning.is_none());
    for s in [State::Pending, State::Draft, State::Submitted] {
        assert!(a.tasks.iter().any(|t| t.state == s));
    }
    let due: Vec<_> = a.tasks.iter().map(|t| (t.due.is_none(), t.due)).collect();
    assert!(due.is_sorted() && a.tasks.last().unwrap().due.is_none());
}
