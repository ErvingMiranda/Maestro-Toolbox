//! Tareas, asistencia, descargas y entregas sobre una sesión de Moodle.

use super::{
    Agenda, Attendance, Detail, Effect, File, PLAN_LIFE, Plan, State, Task,
    moodle::{
        Code, FILE_LIMIT, Fail, Moodle, Res, Service, decode, fail, file_name, flag, hash, id, number, on, strip_tags,
        text,
    },
};
use regex::Regex;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    io::{Read, Write},
    path::{Component, Path, PathBuf, Prefix},
    sync::{
        LazyLock,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

/// Consultas a la vez: bastantes para no esperar una por una, pocas para no cargar el sitio.
pub const THREADS: usize = 6;
/// 9999-12-31: más allá, Moodle devolvió basura.
const MAX_TIME: u64 = 253_402_300_799;
const NO_ATTENDANCE: &str = "Asistencia no disponible con tu conexión actual.";
const CHANGED: &str = "La tarea cambió desde que la confirmaste. Revisa su estado antes de continuar.";

/// Aplica `f` a todo con pocos hilos y en orden. El primer error detiene lo que falte.
fn each<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> Res<R> + Sync) -> Res<Vec<R>> {
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done = vec![];
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            let Some(item) = items.get(i) else { return Ok(done) };
            match f(item) {
                Ok(r) => done.push((i, r)),
                Err(e) => {
                    next.store(items.len(), Ordering::Relaxed);
                    return Err(e);
                }
            }
        }
    };
    let mut all = vec![];
    thread::scope(|s| {
        let hands: Vec<_> = (0..THREADS.min(items.len())).map(|_| s.spawn(work)).collect();
        for h in hands {
            all.extend(h.join().unwrap_or_else(|p| std::panic::resume_unwind(p))?);
        }
        Ok(())
    })?;
    all.sort_by_key(|(i, _)| *i);
    Ok(all.into_iter().map(|(_, r)| r).collect())
}

struct Entry {
    course_id: u64,
    course: String,
    data: Value,
}
struct Catalog {
    entries: Vec<Entry>,
    complete: bool,
}

fn catalog(m: &Moodle, only: Option<u64>) -> Res<Catalog> {
    let odd = |what: &str| fail(Code::Other, format!("Moodle devolvió {what} que Maestro no pudo verificar."));
    let course = only.map(|c| c.to_string());
    let fields: Vec<_> = course.iter().map(|c| ("courseids[0]", c.as_str())).collect();
    let v = m.call("mod_assign_get_assignments", &fields)?;
    let (Some(courses), Some(warnings)) = (v["courses"].as_array(), v["warnings"].as_array()) else {
        return odd("una lista de tareas");
    };
    let mut entries: Vec<Entry> = vec![];
    for c in courses {
        let (Some(list), Some(name), Some(course_id)) =
            (c["assignments"].as_array(), c["fullname"].as_str(), id(&c["id"]))
        else {
            return odd("un curso");
        };
        if only.is_some_and(|o| o != course_id) {
            return odd("un curso");
        }
        for a in list {
            let due = number(&a["duedate"], 12).filter(|&d| d <= MAX_TIME);
            let (Some(task), true, Some(_)) = (id(&a["id"]), a["name"].is_string(), due) else {
                return odd("una tarea");
            };
            if entries.iter().any(|e| id(&e.data["id"]) == Some(task)) {
                return odd("una tarea repetida");
            }
            entries.push(Entry { course_id, course: name.into(), data: a.clone() });
        }
    }
    Ok(Catalog { entries, complete: warnings.is_empty() })
}

/// `Err` con el motivo si no se pudo saber el estado; el fallo grave corta toda la consulta.
fn status(m: &Moodle, service: &Service, task: &Value) -> Res<Result<Value, String>> {
    const F: &str = "mod_assign_get_submission_status";
    if service.known && !service.has(F) {
        return Ok(Err("Este Moodle no permite consultar el estado de entrega.".into()));
    }
    match m.call(F, &[("assignid", &text(&task["id"]))]) {
        Ok(v) => Ok(match v["warnings"].as_array() {
            None => Err("Moodle no devolvió un estado de entrega verificable.".into()),
            Some(w) if !w.is_empty() => Err("Moodle devolvió información incompleta sobre esta entrega.".into()),
            _ => Ok(v),
        }),
        Err(f) if matches!(f.code, Code::Expired | Code::Redirect) => Err(f),
        Err(f) => Ok(Err(f.msg)),
    }
}

/// Lo entregado: en grupo va aparte de lo personal.
fn record<'a>(a: &Value, attempt: &'a Value) -> &'a Value {
    &attempt[if on(&a["teamsubmission"]) { "teamsubmission" } else { "submission" }]
}

fn summary(m: &Moodle, e: &Entry, status: &Value) -> Task {
    let (a, attempt) = (&e.data, &status["lastattempt"]);
    let team = on(&a["teamsubmission"]);
    let record = record(a, attempt);
    let mut state = State::Unknown;
    if team || flag(&attempt["submissionsenabled"]).is_some() {
        state = match record["status"].as_str() {
            Some("submitted") => State::Submitted,
            Some("draft") => State::Draft,
            Some("new" | "reopened") => State::Pending,
            None if !team && record.is_null() => State::Pending,
            _ => State::Unknown,
        };
    }
    if on(&a["nosubmissions"]) && state != State::Submitted {
        state = State::NotRequired;
    }
    // Una prórroga personal solo puede alargar el plazo.
    let extra = number(&attempt["extensionduedate"], 12).filter(|&d| d <= MAX_TIME);
    let due = number(&a["duedate"], 12).max(extra).filter(|&d| d > 0);
    Task {
        id: id(&a["id"]).unwrap_or_default(),
        course_id: e.course_id,
        course: m.line(&e.course),
        name: m.line(a["name"].as_str().unwrap_or("")),
        due: due.map(|d| d as i64),
        state,
    }
}

pub fn agenda(m: &Moodle) -> Res<Agenda> {
    let service = m.service()?;
    let list = catalog(m, None)?;
    let mut tasks = each(&list.entries, |e| {
        let status = if on(&e.data["nosubmissions"]) { Ok(Value::Null) } else { status(m, &service, &e.data)? };
        Ok(summary(m, e, &status.unwrap_or_default()))
    })?;
    tasks.sort_by(|a, b| {
        (a.due.is_none(), a.due, &a.course, &a.name).cmp(&(b.due.is_none(), b.due, &b.course, &b.name))
    });
    let unsure = !list.complete || tasks.iter().any(|t| t.state == State::Unknown);
    Ok(Agenda {
        tasks,
        warning: unsure.then(|| "Moodle respondió a medias: puede faltar alguna tarea o algún estado.".into()),
        demo: false,
    })
}

/// Los conteos y el porcentaje de la vista móvil. Se leen por sus claves de traducción, que no cambian de idioma.
fn sessions(v: &Value) -> Option<(u32, u32, Option<u8>)> {
    macro_rules! re {
        ($re:expr) => {{
            static R: LazyLock<Regex> = LazyLock::new(|| Regex::new($re).expect("regex fija"));
            &*R
        }};
    }
    if flag(&v["disabled"]) == Some(true) {
        return None;
    }
    let mut found: HashMap<String, u32> = HashMap::new();
    let mut percent = None;
    for html in v["templates"].as_array()?.iter().filter_map(|t| t["html"].as_str()) {
        let html = re!(r"(?is)<!--.*?(?:-->|\z)|<script\b[^>]*>.*?(?:</script\s*>|\z)").replace_all(html, "");
        for row in re!(r"(?s)<ion-row\b[^>]*>(.*?)</ion-row>").captures_iter(&html) {
            let cols: Vec<_> = re!(r"(?s)<ion-col\b[^>]*>(.*?)</ion-col>").captures_iter(&row[1]).collect();
            let [label, value] = &cols[..] else { continue };
            let Some(key) =
                re!(r"plugin\.mod_attendance\.((?:percentage)?sessionscompleted|sessionstotal)\b").captures(&label[1])
            else {
                continue;
            };
            let n = decode(&strip_tags(&value[1])).trim().to_string();
            if &key[1] == "percentagesessionscompleted" {
                // Con decimales, coma según el idioma, o un guion si aún no hay sesiones.
                let n = n.trim_end_matches('%').trim().replace(',', ".").parse::<f32>().ok();
                percent = n.filter(|n| (0.0..=100.0).contains(n)).map(|n| n.round() as u8);
                continue;
            }
            let n = number(&Value::String(n), 9)? as u32;
            if found.insert(key[1].into(), n).is_some() {
                return None;
            }
        }
    }
    let (done, total) = (*found.get("sessionscompleted")?, *found.get("sessionstotal")?);
    (done <= total).then_some((done, total, percent.filter(|_| done > 0)))
}

pub fn attendance(m: &Moodle) -> Res<Vec<Attendance>> {
    let service = m.service()?;
    let needed = ["core_enrol_get_users_courses", "core_course_get_contents", "tool_mobile_get_content"];
    let user = service.user.filter(|_| needed.iter().all(|f| service.has(f)));
    let Some(user) = user.map(|u| u.to_string()) else {
        return fail(Code::Unavailable, NO_ATTENDANCE);
    };
    let courses = m.call("core_enrol_get_users_courses", &[("userid", &user)])?;
    let Some(courses) = courses.as_array() else {
        return fail(Code::Other, NO_ATTENDANCE);
    };
    // Un curso o actividad que falla no oculta los demás, salvo que la sesión ya no sirva.
    let soft = |r: Res<Value>| match r {
        Err(f) if matches!(f.code, Code::Expired | Code::Redirect) => Err(f),
        r => Ok(r.unwrap_or_default()),
    };
    let per_course = each(courses, |c| {
        let (Some(course), Some(name)) = (id(&c["id"]), c["fullname"].as_str()) else {
            return Ok(vec![]);
        };
        let (course, course_name) = (course.to_string(), m.line(name));
        let sections = soft(m.call(
            "core_course_get_contents",
            &[
                ("courseid", &course),
                ("options[0][name]", "modname"),
                ("options[0][value]", "attendance"),
                ("options[1][name]", "excludecontents"),
                ("options[1][value]", "1"),
            ],
        ))?;
        let Some(sections) = sections.as_array() else {
            return Ok(vec![Attendance {
                course: course_name,
                name: "Asistencia".into(),
                sessions: None,
                percent: None,
                url: None,
            }]);
        };
        let mut out = vec![];
        for module in sections.iter().filter_map(|s| s["modules"].as_array()).flatten() {
            if module["modname"] != "attendance" || flag(&module["uservisible"]) == Some(false) {
                continue;
            }
            let module_id = id(&module["id"]).map(|i| i.to_string());
            let counts = match &module_id {
                None => None,
                Some(cmid) => sessions(&soft(m.call(
                    "tool_mobile_get_content",
                    &[
                        ("component", "mod_attendance"),
                        ("method", "mobile_view_activity"),
                        ("args[0][name]", "cmid"),
                        ("args[0][value]", cmid),
                        ("args[1][name]", "courseid"),
                        ("args[1][value]", &course),
                        ("args[2][name]", "userid"),
                        ("args[2][value]", &user),
                    ],
                ))?),
            };
            out.push(Attendance {
                course: course_name.clone(),
                name: m.line(module["name"].as_str().unwrap_or("")),
                sessions: counts.map(|(done, total, _)| (done, total)),
                percent: counts.and_then(|c| c.2),
                url: module_id.map(|i| m.site.url(&format!("mod/attendance/view.php?id={i}"))),
            });
        }
        Ok(out)
    })?;
    Ok(per_course.into_iter().flatten().collect())
}

/// Un detalle con lo que hace falta para descargar y para notar si algo cambió.
pub struct Loaded {
    pub detail: Detail,
    /// Por id de archivo, su ruta interna en Moodle.
    paths: HashMap<String, String>,
    /// Huella de la tarea y su entrega.
    revision: String,
    files: Vec<Value>,
    /// Huella de los archivos entregados.
    submission: String,
}

fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

pub fn load(m: &Moodle, course_id: u64, task_id: u64) -> Res<Loaded> {
    let service = m.service()?;
    let catalog = catalog(m, Some(course_id))?;
    let Some(entry) = catalog.entries.iter().find(|e| id(&e.data["id"]) == Some(task_id)) else {
        return fail(Code::Unavailable, "Moodle ya no muestra esa tarea.");
    };
    let a = &entry.data;
    let status = status(m, &service, a)?;
    let (status, unknown) = match status {
        Ok(v) => (v, None),
        Err(why) => (Value::Null, Some(why)),
    };
    let task = summary(m, entry, &status);
    let (attempt, extra) = (&status["lastattempt"], &status["assignmentdata"]);
    let team = on(&a["teamsubmission"]);
    let record = record(a, attempt);
    let mut paths = HashMap::new();
    let mut file = |file_id: String, f: &Value, path: Option<String>, no_path: &str| {
        let blocked = match &path {
            None => Some(no_path),
            Some(_) if service.known && !service.download => Some("Este Moodle no permite descargar archivos."),
            _ => None,
        };
        if let Some(p) = path {
            paths.insert(file_id.clone(), p);
        }
        File {
            id: file_id,
            name: file_name(&m.line(f["filename"].as_str().unwrap_or(""))),
            size: number(&f["filesize"], 18),
            blocked: blocked.map(String::from),
        }
    };

    let mut attachments: Vec<File> = vec![];
    let sources = [
        &a["introfiles"],
        &a["introattachments"],
        &a["activityattachments"],
        &extra["attachments"]["intro"],
        &extra["attachments"]["activity"],
    ];
    for f in sources.into_iter().flat_map(list).filter(|f| f["filename"].is_string()) {
        let path = m.site.attachment(f["fileurl"].as_str().unwrap_or(""), None, &m.token);
        let key = format!("{}|{course_id}|{task_id}|{path:?}|{}", m.site.endpoint(), f["filename"]);
        let file_id = hash(key);
        if !attachments.iter().any(|x| x.id == file_id) {
            attachments.push(file(file_id, f, path, "Moodle no dio una ruta de descarga válida para este sitio."));
        }
    }

    let files: Vec<Value> = list(&record["plugins"])
        .filter(|p| p["type"] == "file")
        .flat_map(|p| list(&p["fileareas"]))
        .filter(|x| x["area"] == "submission_files")
        .flat_map(|x| list(&x["files"]))
        .filter(|f| f["filename"].is_string())
        .cloned()
        .collect();
    let sent = task.state == State::Submitted && (team || text(&a["teamsubmission"]) == "0");
    let sent = id(&record["id"]).filter(|_| sent);
    let submitted = files
        .iter()
        .map(|f| {
            let path = sent.and_then(|s| m.site.attachment(f["fileurl"].as_str()?, Some(s), &m.token)).filter(|p| {
                // El nombre que se enseña tiene que ser el del archivo que se baja.
                let inner = p.splitn(6, '/').nth(5).unwrap_or("");
                let name = f["filename"].as_str().unwrap_or("");
                inner.rsplit('/').next() == Some(name)
                    && (f["filepath"].is_null() || format!("/{inner}") == text(&f["filepath"]) + name)
            });
            let key = format!(
                "{}|{course_id}|{task_id}|submission|{sent:?}|{path:?}|{}|{}|{}",
                m.site.endpoint(),
                f["filename"],
                f["filesize"],
                f["timemodified"]
            );
            let why = if task.state == State::Submitted {
                "Moodle no ofreció una descarga para este archivo."
            } else {
                "Solo se pueden descargar los archivos de una entrega ya enviada."
            };
            file(hash(key), f, path, why)
        })
        .collect();

    let statement = Some(m.body(a["submissionstatement"].as_str().unwrap_or(""))).filter(|s| !s.is_empty());
    let needs_statement = on(&a["requiresubmissionstatement"]);
    let drafts = on(&a["submissiondrafts"]);
    let known01 = |k: &str| matches!(text(&a[k]).as_str(), "0" | "1");
    let plugins: Vec<&Value> = list(&a["configs"]).filter(|c| c["subtype"] == "assignsubmission").collect();
    let by_file = || plugins.iter().filter(|c| c["plugin"] == "file");
    let limit = |c: &&&Value| {
        let v = text(&c["value"]);
        c["name"] == "maxfilesubmissions"
            && !v.starts_with('0')
            && !v.is_empty()
            && v.bytes().all(|b| b.is_ascii_digit())
    };
    // Lo que impide tanto subir como enviar. Ante la duda, no se escribe.
    let common = if !service.known {
        Some("Moodle no permitió verificar qué puede hacer tu sesión, así que Maestro no escribe.".into())
    } else if task.state == State::Unknown {
        Some(unknown.unwrap_or_else(|| {
            if team {
                "Moodle no informó el estado de entrega del equipo."
            } else {
                "Moodle no informó tu estado de entrega."
            }
            .into()
        }))
    } else if !catalog.complete {
        Some("Moodle devolvió la tarea a medias. Maestro necesita verla completa antes de cambiar la entrega.".into())
    } else if team {
        // Guardar por REST reemplaza todos los archivos y no permite detectar el cambio de un compañero.
        Some("Las entregas en grupo se editan en Moodle, para no pisar los archivos de tus compañeros.".into())
    } else {
        let why = if text(&a["teamsubmission"]) != "0" {
            "Moodle no informó si la entrega es individual o en equipo."
        } else if by_file().next().is_none() {
            "Esta tarea no admite entrega por archivos."
        } else if by_file().filter(limit).count() != 1 {
            "Moodle no informó un límite de archivos válido para esta entrega."
        } else if plugins.iter().any(|c| c["plugin"] != "file" && c["plugin"] != "comments") {
            "La tarea pide otros tipos de entrega que Maestro no admite. Hazla en Moodle."
        } else if !known01("submissiondrafts") {
            "Moodle no informó si la tarea usa borradores, así que Maestro no sabe qué efecto tendría guardar."
        } else if flag(&attempt["submissionsenabled"]) == Some(false) {
            "Moodle indica que la tarea no admite entregas."
        } else if !known01("requiresubmissionstatement") || needs_statement && statement.is_none() {
            "Moodle no devolvió completa la declaración de entrega."
        } else {
            ""
        };
        (!why.is_empty()).then(|| why.into())
    };
    let gate = |checks: &[(bool, &str)]| match &common {
        Some(why) => Err(why.clone()),
        None => checks.iter().find(|c| c.0).map_or(Ok(()), |c| Err(c.1.into())),
    };
    let upload = gate(&[
        (!service.upload, "Este Moodle no permite subir archivos."),
        (!service.has("mod_assign_save_submission"), "Este Moodle no permite guardar entregas."),
        (
            task.state != State::Pending || !files.is_empty(),
            "La tarea ya tiene una entrega o un borrador, y guardar podría reemplazarlo. Edítala en Moodle.",
        ),
        (flag(&attempt["caneditowner"]) != Some(true), "Moodle no confirma que puedas editar la entrega ahora."),
        (
            !drafts && needs_statement,
            "Esta entrega exige aceptar una declaración que Moodle no admite al guardar directamente. Hazla en Moodle.",
        ),
    ]);
    let submit = gate(&[
        (!service.has("mod_assign_submit_for_grading"), "Este Moodle no permite el envío final de borradores."),
        (!drafts || task.state != State::Draft || files.is_empty(), "No hay un borrador listo para enviar."),
        (flag(&attempt["cansubmit"]) != Some(true), "Moodle no confirma que puedas enviar el borrador ahora."),
    ]);

    let activity = extra["activity"].as_str().or(a["activity"].as_str()).unwrap_or("");
    let (intro, activity) = (m.body(a["intro"].as_str().unwrap_or("")), m.body(activity));
    let mut description = vec![intro.as_str(), activity.as_str()];
    description.retain(|s| !s.is_empty());
    description.dedup();

    // view.php recibe el cmid, que no es el id de la tarea.
    let url = id(&a["cmid"])
        .filter(|_| catalog.complete && id(&a["course"]) == Some(course_id))
        .map(|cmid| m.site.url(&format!("mod/assign/view.php?id={cmid}")));
    let revision = json!([
        task.name,
        task.course,
        task.due,
        format!("{:?}", task.state),
        a["submissiondrafts"],
        a["requiresubmissionstatement"],
        a["submissionstatement"],
        record
    ]);
    let mut prints: Vec<_> =
        files.iter().map(|f| [&f["filepath"], &f["filename"], &f["filesize"], &f["timemodified"]].map(text)).collect();
    prints.sort();
    let submission = json!([record["id"], record["attemptnumber"], prints]);
    let detail = Detail {
        description: description.join("\n\n"),
        attachments,
        submitted,
        url,
        upload: upload.map(|()| if drafts { Effect::Draft } else { Effect::Final }),
        submit,
        statement: statement.filter(|_| needs_statement),
        task,
    };
    Ok(Loaded { detail, paths, revision: hash(revision.to_string()), files, submission: hash(submission.to_string()) })
}

/// Una ruta de disco normal. Una ruta de red mandaría tus credenciales de Windows a otro equipo.
fn local(p: &Path) -> Option<PathBuf> {
    let p = std::path::absolute(p).ok()?;
    let mut parts = p.components();
    if let Some(Component::Prefix(x)) = parts.next()
        && !matches!(x.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
    {
        return None;
    }
    // En Windows `archivo:algo` es un flujo oculto, no un archivo.
    let stream = cfg!(windows) && parts.any(|c| c.as_os_str().to_string_lossy().contains(':'));
    (!stream).then_some(p)
}

pub fn download(m: &Moodle, course_id: u64, task_id: u64, file_id: &str, dir: &Path) -> Res<PathBuf> {
    let now = load(m, course_id, task_id)?;
    let files: Vec<_> =
        now.detail.attachments.iter().chain(&now.detail.submitted).filter(|f| f.id == file_id).collect();
    let [file] = files[..] else {
        return fail(Code::Unavailable, "Ese archivo ya no está disponible en la tarea.");
    };
    if let Some(why) = &file.blocked {
        return fail(Code::Unavailable, why.clone());
    }
    if file.size.is_some_and(|s| s > FILE_LIMIT) {
        return fail(Code::Other, "El archivo supera el límite de 64 MiB de Maestro. Bájalo desde Moodle.");
    }
    let Some(dir) = local(dir).filter(|d| d.is_dir()) else {
        return fail(Code::Other, "Elige una carpeta que exista en este equipo.");
    };
    let path = now.paths.get(file_id).map_or("", String::as_str);
    let r = m.post_form("webservice/pluginfile.php", &[("token", &m.token), ("file", path)], FILE_LIMIT)?;
    if !r.attachment {
        if r.json {
            m.json(&r)?;
        }
        return fail(Code::Other, "Moodle no devolvió un archivo.");
    }
    if file.size.is_some_and(|s| s != r.body.len() as u64) {
        return fail(Code::Other, "El archivo llegó con un tamaño distinto del que anunció Moodle. No se guardó.");
    }
    store(&dir, &file.name, &r.body).map_err(|e| Fail {
        code: Code::Other,
        msg: format!("No se pudo guardar el archivo en {}: {e}", dir.display()),
    })
}

fn stamp() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos()
}

/// Escribe completo en un temporal y luego ocupa el primer nombre libre.
fn store(dir: &Path, name: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
    let new = |p: &Path| fs::OpenOptions::new().write(true).create_new(true).open(p);
    let tmp = dir.join(format!(".maestro-{}-{}.tmp", std::process::id(), stamp()));
    let mut out = new(&tmp)?;
    let saved = out.write_all(bytes).and_then(|()| out.sync_all()).and_then(|()| {
        drop(out);
        let (stem, ext) = match name.rsplit_once('.') {
            Some((s, e)) if !s.is_empty() => (s, format!(".{e}")),
            _ => (name, String::new()),
        };
        let mut n = 1;
        loop {
            let to = dir.join(if n == 1 { name.into() } else { format!("{stem} ({n}){ext}") });
            // `rename` pisa lo que haya, así que primero se reserva el nombre con un archivo vacío propio.
            match new(&to) {
                Ok(_) => return fs::rename(&tmp, &to).map(|()| to.clone()).inspect_err(|_| _ = fs::remove_file(&to)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => n += 1,
                Err(e) => return Err(e),
            }
        }
    });
    if saved.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    saved
}

struct Upload {
    path: PathBuf,
    name: String,
    size: u64,
    hash: String,
}
/// Un plan mostrado y a la espera de respuesta.
pub struct Pending {
    pub id: String,
    pub expires: Instant,
    binding: String,
    course: u64,
    task: u64,
    revision: String,
    submission: String,
    effect: Effect,
    statement: bool,
    file: Option<Upload>,
}

/// El archivo completo en memoria: lo que se comprueba es exactamente lo que se envía.
fn read_file(p: &Path) -> Res<Vec<u8>> {
    let mut bytes = vec![];
    let read = local(p)
        .filter(|p| p.is_file())
        .and_then(|p| fs::File::open(p).ok())
        .and_then(|f| f.take(FILE_LIMIT + 1).read_to_end(&mut bytes).ok());
    if read.is_none() || bytes.is_empty() {
        return fail(Code::Other, "Elige un archivo de este equipo que no esté vacío y que Maestro pueda leer.");
    }
    if bytes.len() as u64 > FILE_LIMIT {
        return fail(Code::Other, "El archivo supera el límite de 64 MiB de Maestro. Súbelo desde Moodle.");
    }
    Ok(bytes)
}

pub fn plan(m: &Moodle, course: u64, task: u64, file: Option<&Path>) -> Res<(Plan, Pending)> {
    let now = load(m, course, task)?;
    let blocked = |msg| Fail { code: Code::Unavailable, msg };
    let (files, effect, statement, file) = match file {
        Some(p) => {
            let effect = now.detail.upload.clone().map_err(blocked)?;
            let bytes = read_file(p)?;
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            // Moodle quita & ' y ` de los nombres; cambiarlos antes permite comprobar el resultado.
            let name = file_name(&name).replace(['&', '\'', '`'], "_");
            let up = Upload { path: p.into(), name, size: bytes.len() as u64, hash: hash(&bytes) };
            let shown = File { id: up.hash.clone(), name: up.name.clone(), size: Some(up.size), blocked: None };
            (vec![shown], effect, None, Some(up))
        }
        None => {
            now.detail.submit.clone().map_err(blocked)?;
            (now.detail.submitted, Effect::Final, now.detail.statement, None)
        }
    };
    let pending = Pending {
        id: hash(format!("{}|{}|{:?}|{}", m.binding, now.revision, file.as_ref().map(|f| &f.hash), stamp())),
        expires: Instant::now() + PLAN_LIFE,
        binding: m.binding.clone(),
        course,
        task,
        revision: now.revision,
        submission: now.submission,
        effect,
        statement: statement.is_some(),
        file,
    };
    let Task { course, name, .. } = now.detail.task;
    Ok((Plan { id: pending.id.clone(), course, name, files, effect, statement }, pending))
}

/// Sube el archivo al área temporal de Moodle. Todavía no toca la entrega.
fn upload_draft(m: &Moodle, up: &Upload, bytes: &[u8]) -> Res<String> {
    // La huella del propio archivo como separador: no puede aparecer dentro de él.
    let mark = format!("maestro-{}", &up.hash[..40]);
    let mut body = vec![];
    for (k, v) in [("token", m.token.as_str()), ("itemid", "0")] {
        body.extend(format!("--{mark}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n").bytes());
    }
    body.extend(
        format!(
            "--{mark}\r\nContent-Disposition: form-data; name=\"file_1\"; filename=\"{}\"\r\nContent-Type: application/octet-stream\r\n\r\n",
            up.name
        )
        .bytes(),
    );
    body.extend(bytes);
    body.extend(format!("\r\n--{mark}--\r\n").bytes());
    let r = m.post("webservice/upload.php", &format!("multipart/form-data; boundary={mark}"), &body, 4 << 20)?;
    let v = m.json(&r)?;
    if let Some([f]) = v.as_array().map(Vec::as_slice)
        && f.get("error").is_none()
        && f.get("errortype").is_none()
        && f["component"] == "user"
        && f["filearea"] == "draft"
        && f["filename"] == up.name
        && f["filepath"] == "/"
        && let Some(item) = id(&f["itemid"])
    {
        return Ok(item.to_string());
    }
    fail(Code::Rejected, "Moodle no aceptó el archivo. Comprueba el tipo y el tamaño permitidos. Tu entrega no cambió.")
}

pub fn confirm(m: &Moodle, p: &Pending) -> Res<Detail> {
    const UNSURE: &str = "Consulta el estado de la tarea antes de reintentar.";
    if m.binding != p.binding {
        return fail(Code::Other, "La sesión de Moodle cambió desde que preparaste la entrega. Prepárala otra vez.");
    }
    let same = |now: Loaded| {
        let allowed = if p.file.is_some() { now.detail.upload == Ok(p.effect) } else { now.detail.submit.is_ok() };
        if allowed && now.revision == p.revision { Ok(()) } else { fail(Code::Other, CHANGED) }
    };
    let task = p.task.to_string();
    let item;
    let (function, fields, expected) = if let Some(up) = &p.file {
        let bytes = read_file(&up.path)?;
        if bytes.len() as u64 != up.size || hash(&bytes) != up.hash {
            return fail(Code::Other, "El archivo cambió desde que lo confirmaste. Prepara la entrega otra vez.");
        }
        same(load(m, p.course, p.task)?)?;
        item = upload_draft(m, up, &bytes)?;
        let expected = if p.effect == Effect::Draft { State::Draft } else { State::Submitted };
        ("mod_assign_save_submission", ("plugindata[files_filemanager]", item.as_str()), expected)
    } else {
        let accept = if p.statement { "1" } else { "0" };
        ("mod_assign_submit_for_grading", ("acceptsubmissionstatement", accept), State::Submitted)
    };
    // Otra vez, porque la subida pudo tardar y guardar reemplaza lo que haya.
    same(load(m, p.course, p.task)?)?;

    let refused = match m.call(function, &[("assignmentid", &task), fields]) {
        Ok(Value::Array(w)) if w.is_empty() => None,
        Ok(_) => Some(Fail { code: Code::Rejected, msg: "Moodle rechazó la operación.".into() }),
        Err(f) => Some(f),
    };
    // Lo que manda es el estado que Moodle muestre después, no la respuesta a la escritura.
    let after = match load(m, p.course, p.task) {
        Ok(now) => now,
        Err(f) if refused.is_some_and(|r| r.code == Code::Expired) => return Err(f),
        Err(_) => return fail(Code::Other, format!("No se pudo verificar el resultado en Moodle. {UNSURE}")),
    };
    let files_match = match &p.file {
        Some(up) => {
            matches!(&after.files[..], [f] if f["filename"] == up.name && number(&f["filesize"], 18) == Some(up.size))
        }
        None => after.submission == p.submission,
    };
    if after.detail.task.state == expected && files_match {
        return Ok(after.detail);
    }
    if let Some(r) = refused
        && matches!(r.code, Code::Rejected | Code::Denied | Code::Expired | Code::Unavailable)
        && after.revision == p.revision
    {
        return fail(r.code, format!("{} Tu entrega sigue como estaba.", r.msg));
    }
    fail(Code::Other, format!("Moodle no confirmó el resultado esperado. {UNSURE}"))
}
