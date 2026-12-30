//! LaTeX a PDF con el motor que tengas instalado. Nunca se compila sin que la persona lo pida.

use std::{
    env::{self, consts::EXE_SUFFIX},
    ffi::{OsStr, OsString},
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    sync::atomic::{AtomicU32, Ordering},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const TIMEOUT: Duration = Duration::from_secs(60);
const KEEP: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// Compila una copia en una carpeta temporal y devuelve el PDF.
pub fn compile(source: &Path) -> Result<PathBuf, String> {
    compile_within(source, TIMEOUT)
}

fn compile_within(source: &Path, timeout: Duration) -> Result<PathBuf, String> {
    let unreadable = |e: io::Error| format!("No pude leer {}: {e}", crate::file_name(source));
    let source = std::path::absolute(source).map_err(unreadable)?;
    if !source.is_file() {
        return Err(format!("No encuentro {}.", crate::file_name(&source)));
    }
    let text = fs::read(&source).map_err(unreadable)?;
    if !is_main_document(&String::from_utf8_lossy(&text)) {
        return Err("Abre el documento principal: el que tiene \\documentclass y \\begin{document}.".into());
    }
    let engine = find_engine(&path_dirs(&env::var_os("PATH").unwrap_or_default())).ok_or(
        "No encuentro Tectonic, pdfLaTeX ni XeLaTeX en el PATH. Instala uno para compilar, o abre un PDF ya generado.",
    )?;

    let root = env::temp_dir().join("maestro-tex");
    let dir = work_dir(&root).map_err(|e| format!("No pude preparar la carpeta {}: {e}", root.display()))?;
    clean(&root, KEEP);
    fs::write(dir.join("document.tex"), &text)
        .map_err(|e| format!("No pude copiar el documento a {}: {e}", dir.display()))?;

    let engine_name = crate::file_name(&engine);
    let broken = |e: io::Error| format!("No pude usar {engine_name}: {e}. Revisa que esté bien instalado.");
    let mut cmd = Command::new(&engine);
    cmd.current_dir(&dir);
    let tectonic = engine.file_stem() == Some(OsStr::new("tectonic"));
    if tectonic {
        // ponytail: Tectonic ignora TEXINPUTS, así que no ve las imágenes junto al documento.
        // Si hace falta, probar `-Z search-path=<carpeta>`.
        cmd.args(["-X", "compile", "--only-cached", "--untrusted", "--keep-logs", "--outdir", "."]);
    } else {
        cmd.args(if is_miktex(&engine, &dir).map_err(broken)? {
            ["--disable-installer", "--disable-write18", "--dont-parse-first-line"].as_slice()
        } else {
            &["-no-shell-escape", "-no-parse-first-line"]
        });
        cmd.args(["-interaction=nonstopmode", "-halt-on-error", "-output-directory=."]);
        if let Some(inputs) = source.parent().and_then(tex_inputs) {
            cmd.env("TEXINPUTS", inputs);
        }
    }
    cmd.arg("document.tex");

    let log = dir.join("compiler.log");
    // El índice empuja las páginas y cambia los números que él mismo muestra: se repite hasta que
    // los archivos auxiliares dejan de cambiar. Tectonic ya lo hace solo.
    let passes = if tectonic { 1 } else { 4 };
    let deadline = Instant::now() + timeout;
    let mut notes = aux(&dir);
    let mut result = None;
    for _ in 0..passes {
        result = run(&mut cmd, &log, deadline.saturating_duration_since(Instant::now())).map_err(broken)?;
        let new = aux(&dir);
        if !result.is_some_and(|s| s.success()) || new == notes {
            break;
        }
        notes = new;
    }
    let Some(status) = result else {
        return Err(format!(
            "La compilación pasó de {} s y la detuve. Busca un bucle o prueba con un documento más pequeño.\nRegistro: {}",
            timeout.as_secs(),
            log.display()
        ));
    };
    let pdf = dir.join("document.pdf");
    if status.success() && is_pdf(&pdf) {
        return Ok(pdf);
    }
    let cause = first_error(&log).map_or_else(
        || "Mira en el registro si falta un paquete o un archivo.".into(),
        |e| format!("El motor dice: {e}"),
    );
    Err(format!("No salió ningún PDF. {cause}\nRegistro: {}", log.display()))
}

/// Un capítulo suelto no compila solo, y es mejor decirlo antes de lanzar el motor.
fn is_main_document(text: &str) -> bool {
    let code: String = text.lines().flat_map(|l| [without_comment(l), "\n"]).collect();
    let class = code.split("\\documentclass").skip(1).any(|rest| !rest.starts_with(|c: char| c.is_ascii_alphabetic()));
    let begin = code.split("\\begin").skip(1).any(|rest| {
        rest.trim_start()
            .strip_prefix('{')
            .and_then(|r| r.trim_start().strip_prefix("document"))
            .is_some_and(|r| r.trim_start().starts_with('}'))
    });
    class && begin
}

/// `\%` es un signo de porcentaje, pero en `\\%` la barra ya está escapada y sí hay comentario.
fn without_comment(line: &str) -> &str {
    let mut escaped = false;
    for (i, c) in line.char_indices() {
        if c == '%' && !escaped {
            return &line[..i];
        }
        escaped = c == '\\' && !escaped;
    }
    line
}

fn find_engine(dirs: &[PathBuf]) -> Option<PathBuf> {
    ["tectonic", "pdflatex", "xelatex"].iter().find_map(|name| find_program(dirs, name))
}

/// Se pregunta al motor en vez de mirar la ruta: con las opciones equivocadas,
/// MiKTeX podría descargar paquetes por su cuenta.
fn is_miktex(engine: &Path, dir: &Path) -> io::Result<bool> {
    let log = dir.join("version.log");
    let mut cmd = Command::new(engine);
    cmd.arg("--version").current_dir(dir);
    run(&mut cmd, &log, Duration::from_secs(20))?.ok_or(io::ErrorKind::TimedOut)?;
    Ok(String::from_utf8_lossy(&fs::read(&log)?).contains("MiKTeX"))
}

/// Deja que `\includegraphics{foto}` e `\input` encuentren lo que está junto al documento.
/// El separador final conserva las rutas propias de la distribución.
fn tex_inputs(source_dir: &Path) -> Option<OsString> {
    let sep = if cfg!(windows) { ";" } else { ":" };
    if source_dir.to_string_lossy().contains(sep) {
        return None;
    }
    let mut v = OsString::from(".");
    v.push(sep);
    v.push(source_dir);
    v.push(sep);
    v.push(env::var_os("TEXINPUTS").unwrap_or_default());
    Some(v)
}

/// Lo que una pasada le deja escrito a la siguiente.
fn aux(dir: &Path) -> [Option<Vec<u8>>; 5] {
    ["aux", "toc", "lof", "lot", "out"].map(|ext| fs::read(dir.join("document").with_extension(ext)).ok())
}

fn is_pdf(p: &Path) -> bool {
    let mut head = [0; 5];
    File::open(p).and_then(|mut f| f.read_exact(&mut head)).is_ok() && &head == b"%PDF-"
}

fn first_error(log: &Path) -> Option<String> {
    let text = fs::read(log).ok()?;
    String::from_utf8_lossy(&text)
        .lines()
        .find_map(|l| l.strip_prefix("! ").or_else(|| l.strip_prefix("error: ")))
        .map(|l| l.chars().filter(|c| !c.is_control()).take(200).collect())
}

/// `None` si se agotó el tiempo; para entonces ya no queda ningún proceso vivo.
fn run(cmd: &mut Command, log: &Path, timeout: Duration) -> io::Result<Option<ExitStatus>> {
    let out = File::create(log)?;
    cmd.stdin(Stdio::null()).stdout(out.try_clone()?).stderr(out);
    let mut tree = Tree::spawn(cmd)?;
    let start = Instant::now();
    loop {
        if let Some(status) = tree.try_wait()? {
            return Ok(Some(status));
        }
        if start.elapsed() >= timeout {
            return Ok(None);
        }
        thread::sleep(Duration::from_millis(30));
    }
}

fn work_dir(root: &Path) -> io::Result<PathBuf> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.recursive(true).create(root)?;
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let dir = root.join(format!("tex-{nanos:x}-{:x}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
    // Sin `recursive`, falla si alguien ya creó esa carpeta.
    builder.recursive(false).create(&dir)?;
    let meta = fs::symlink_metadata(root)?;
    let private = meta.is_dir();
    // /tmp es de todos: si la carpeta base es ajena, su dueño podría cambiar el documento.
    #[cfg(unix)]
    let private = {
        use std::os::unix::fs::MetadataExt;
        private && meta.uid() == fs::symlink_metadata(&dir)?.uid() && meta.mode() & 0o022 == 0
    };
    if !private {
        let _ = fs::remove_dir(&dir);
        return Err(io::Error::other("la carpeta no es solo tuya"));
    }
    Ok(dir)
}

/// Borra solo lo que creó `work_dir`. Una limpieza fallida no debe impedir compilar.
fn clean(root: &Path, older_than: Duration) {
    for entry in fs::read_dir(root).into_iter().flatten().flatten() {
        let ours =
            entry.file_name().to_string_lossy().starts_with("tex-") && entry.file_type().is_ok_and(|t| t.is_dir());
        let old =
            entry.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|age| age > older_than));
        if ours && old {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// Solo carpetas absolutas y locales: una entrada como `.` ejecutaría lo que haya en la
/// carpeta actual.
pub(crate) fn path_dirs(path: &OsStr) -> Vec<PathBuf> {
    env::split_paths(path).filter(|d| d.is_absolute() && !d.as_os_str().to_string_lossy().starts_with("\\\\")).collect()
}

/// El PATH y las carpetas de los instaladores: una ventana abierta desde el menú no siempre hereda el de la terminal.
pub(crate) fn program_dirs() -> Vec<PathBuf> {
    let mut dirs = path_dirs(&env::var_os("PATH").unwrap_or_default());
    if let Some(home) = env::home_dir() {
        dirs.extend([".local/bin", ".cargo/bin"].map(|d| home.join(d)));
    }
    if cfg!(unix) {
        dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    }
    dirs
}

pub(crate) fn find_program(dirs: &[PathBuf], name: &str) -> Option<PathBuf> {
    dirs.iter().map(|d| d.join(format!("{name}{EXE_SUFFIX}"))).find(|p| is_program(p))
}

pub(crate) fn is_program(p: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    p.is_file()
}

/// Un proceso y todos sus descendientes: al soltarlo mueren todos, sin ventana de consola.
pub(crate) struct Tree {
    pub child: Child,
    #[cfg(windows)]
    job: std::os::windows::io::OwnedHandle,
    #[cfg(unix)]
    over: bool,
}

#[cfg(windows)]
impl Tree {
    /// ¿Terminó el proceso principal? Lo que dejara abierto se cierra al soltar el árbol.
    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        self.child.try_wait()
    }
}

#[cfg(windows)]
impl Tree {
    pub fn spawn(cmd: &mut Command) -> io::Result<Self> {
        use std::os::windows::{io::AsRawHandle, process::CommandExt};
        let job = win::kill_on_close_job()?;
        // Arranca suspendido para que ni su primer hijo pueda nacer fuera del trabajo.
        let child = cmd.creation_flags(win::CREATE_SUSPENDED | win::CREATE_NO_WINDOW).spawn()?;
        let mut tree = Tree { child, job };
        let process = tree.child.as_raw_handle();
        // SAFETY: ambos identificadores siguen abiertos mientras exista `tree`.
        let error = unsafe {
            if win::AssignProcessToJobObject(tree.job.as_raw_handle(), process) == 0 {
                Some(io::Error::last_os_error())
            } else if win::NtResumeProcess(process) < 0 {
                Some(io::Error::other("el proceso no pudo arrancar"))
            } else {
                None
            }
        };
        if let Some(e) = error {
            // Puede no haber entrado al trabajo, así que se cierra por separado.
            let _ = tree.child.kill();
            return Err(e);
        }
        Ok(tree)
    }
}

#[cfg(windows)]
impl Drop for Tree {
    fn drop(&mut self) {
        use std::os::windows::io::AsRawHandle;
        // SAFETY: el trabajo es nuestro y sigue abierto.
        unsafe { win::TerminateJobObject(self.job.as_raw_handle(), 1) };
        let _ = self.child.wait();
    }
}

#[cfg(unix)]
impl Tree {
    pub fn spawn(cmd: &mut Command) -> io::Result<Self> {
        use std::os::unix::process::CommandExt;
        let child = cmd.process_group(0).spawn()?;
        Ok(Tree { child, over: false })
    }

    /// ¿Terminó el proceso principal? Lo que dejara abierto se cierra en ese momento: mientras quede alguien en su grupo,
    /// el sistema no le da ese número a otro. Más tarde ya no se podría saber de quién es.
    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        let status = self.child.try_wait()?;
        if status.is_some() && !self.over {
            self.over = true;
            self.kill();
        }
        Ok(status)
    }

    /// Solo vale mientras el proceso siga sin recoger, o en el mismo momento de recogerlo.
    fn kill(&self) {
        unsafe extern "C" {
            fn kill(pid: i32, signal: i32) -> i32;
        }
        if let Ok(pid) = i32::try_from(self.child.id()) {
            // SAFETY: `kill` no toca memoria, y el grupo es el que se creó en `spawn`.
            unsafe { kill(-pid, 9) };
        }
    }
}

#[cfg(unix)]
impl Drop for Tree {
    fn drop(&mut self) {
        if matches!(self.try_wait(), Ok(None)) {
            self.kill();
        }
        let _ = self.child.wait();
    }
}

#[cfg(windows)]
mod win {
    use std::{
        io,
        os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle},
    };

    pub const CREATE_SUSPENDED: u32 = 0x4;
    pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x2000;
    const EXTENDED_LIMIT_INFORMATION: i32 = 9;

    #[repr(C)]
    #[derive(Default)]
    struct BasicLimits {
        process_time: i64,
        job_time: i64,
        flags: u32,
        min_working_set: usize,
        max_working_set: usize,
        active_processes: u32,
        affinity: usize,
        priority: u32,
        scheduling: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct ExtendedLimits {
        basic: BasicLimits,
        io: [u64; 6],
        memory: [usize; 4],
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateJobObjectW(attributes: *const u8, name: *const u16) -> RawHandle;
        fn SetInformationJobObject(job: RawHandle, class: i32, info: *const ExtendedLimits, size: u32) -> i32;
        pub fn AssignProcessToJobObject(job: RawHandle, process: RawHandle) -> i32;
        pub fn TerminateJobObject(job: RawHandle, exit: u32) -> i32;
    }

    // La biblioteca estándar no da el hilo principal, que es lo que pide ResumeThread.
    #[link(name = "ntdll")]
    unsafe extern "system" {
        pub fn NtResumeProcess(process: RawHandle) -> i32;
    }

    pub fn kill_on_close_job() -> io::Result<OwnedHandle> {
        let mut limits = ExtendedLimits::default();
        limits.basic.flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: atributos y nombre nulos son válidos; `limits` tiene la forma y el tamaño
        // que espera la clase 9 y vive durante la llamada.
        unsafe {
            let raw = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if raw.is_null() {
                return Err(io::Error::last_os_error());
            }
            let job = OwnedHandle::from_raw_handle(raw);
            let size = size_of::<ExtendedLimits>() as u32;
            if SetInformationJobObject(job.as_raw_handle(), EXTENDED_LIMIT_INFORMATION, &limits, size) == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(job)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("maestro-prueba-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn exige_el_documento_principal() {
        for ok in [
            "\\documentclass{article}\n\\begin{document}x\\end{document}",
            "\\documentclass[a4paper]{book} % \\nada\n\\begin { document }",
            "100\\% \\documentclass{article}\\begin{document}",
        ] {
            assert!(is_main_document(ok), "{ok}");
        }
        for no in [
            "",
            "\\section{Uno} texto",
            "\\documentclass{article} % \\begin{document}",
            "%\\documentclass{article}\n\\begin{document}",
            "salto \\\\% \\documentclass{article}\n\\begin{document}",
            "\\documentclassic{article}\\begin{document}",
            "\\documentclass{article}\\begin{documento}",
        ] {
            assert!(!is_main_document(no), "{no}");
        }
        let dir = temp("tex-fuente");
        let part = dir.join("capitulo.tex");
        fs::write(&part, "\\section{Uno}").unwrap();
        assert!(compile(&part).unwrap_err().contains("\\documentclass"));
        assert!(compile(&dir).unwrap_err().contains("No encuentro"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn busca_motores_solo_en_carpetas_absolutas() {
        let dir = temp("tex-path");
        let path = env::join_paths([Path::new("."), Path::new("bin"), Path::new(""), &dir]);
        let dirs = path_dirs(&path.unwrap());
        assert_eq!(dirs, [dir.as_path()]);
        assert_eq!(find_engine(&dirs), None);
        for name in ["xelatex", "pdflatex"] {
            let p = dir.join(format!("{name}{EXE_SUFFIX}"));
            fs::write(&p, "").unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&p, fs::Permissions::from_mode(0o700)).unwrap();
            }
        }
        assert!(
            crate::file_name(&find_engine(&dirs).unwrap()).starts_with("pdflatex"),
            "pdfLaTeX va antes que XeLaTeX"
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn limpia_solo_lo_suyo() {
        let root = temp("tex-limpieza");
        let mine = work_dir(&root).unwrap();
        assert_ne!(mine, work_dir(&root).unwrap());
        fs::write(mine.join("document.tex"), "x").unwrap();
        fs::create_dir(root.join("ajena")).unwrap();
        fs::write(root.join("tex-archivo"), "x").unwrap();
        clean(&root, KEEP);
        assert!(mine.exists(), "todavía es reciente");
        thread::sleep(Duration::from_millis(50));
        clean(&root, Duration::ZERO);
        assert!(!mine.exists());
        assert!(root.join("ajena").exists() && root.join("tex-archivo").exists());
        fs::remove_dir_all(root).unwrap();
    }

    /// Un programa que termina bien y deja otro detrás. En Windows lo cierra el trabajo; aquí, su grupo.
    #[cfg(unix)]
    #[test]
    fn lo_que_deja_un_programa_que_termino_bien_tambien_se_cierra() {
        use std::io::Read;
        let mut cmd = Command::new("sh");
        let mut tree = Tree::spawn(cmd.args(["-c", "sleep 60 & exit 0"]).stdout(Stdio::piped())).unwrap();
        let mut out = tree.child.stdout.take().unwrap();
        let start = Instant::now();
        while tree.try_wait().unwrap().is_none() {
            assert!(start.elapsed().as_secs() < 20);
            thread::sleep(Duration::from_millis(10));
        }
        drop(tree);
        // `sleep` hereda la tubería: leer hasta el final solo termina si murió.
        out.read_to_string(&mut String::new()).unwrap();
        assert!(start.elapsed().as_secs() < 30);
    }

    /// El nieto hereda la tubería, así que leer hasta el final solo termina si murió también.
    #[test]
    fn al_soltar_el_arbol_muere_tambien_el_nieto() {
        let mut cmd = if cfg!(windows) {
            let mut c = Command::new("cmd");
            c.args(["/d", "/c", "echo listo& ping -n 40 127.0.0.1"]);
            c
        } else {
            let mut c = Command::new("sh");
            c.args(["-c", "echo listo; sleep 40; true"]);
            c
        };
        let mut tree = Tree::spawn(cmd.stdin(Stdio::null()).stdout(Stdio::piped())).expect("arranca");
        let mut out = tree.child.stdout.take().unwrap();
        let mut head = [0; 5];
        out.read_exact(&mut head).unwrap();
        assert_eq!(&head, b"listo");
        thread::sleep(Duration::from_millis(300));
        let start = Instant::now();
        drop(tree);
        out.read_to_end(&mut Vec::new()).unwrap();
        assert!(start.elapsed() < Duration::from_secs(10));
    }

    #[test]
    #[ignore = "necesita un motor de LaTeX instalado"]
    fn compila_de_verdad() {
        let dir = temp("tex real ñ");
        let doc = dir.join("documento.tex");
        fs::write(dir.join("parte.tex"), "Texto vecino.").unwrap();
        fs::write(&doc, "\\documentclass{article}\n\\begin{document}\n\\input{parte}\n\\end{document}\n").unwrap();
        let pdf = compile(&doc).unwrap();
        assert!(is_pdf(&pdf));
        assert!(!dir.join("documento.pdf").exists(), "no ensucia el origen");

        fs::copy(&pdf, dir.join("foto.pdf")).unwrap();
        fs::write(
            &doc,
            "\\documentclass{article}\\usepackage{graphicx}\\begin{document}\\includegraphics{foto}\\end{document}",
        )
        .unwrap();
        compile(&doc).unwrap();

        // Con 60 secciones el índice ocupa más de una página: la segunda pasada aún miente.
        let sections: String = (0..60).map(|i| format!("\\section{{S{i}}}\\label{{s{i}}}\\newpage ")).collect();
        let toc = format!(
            "\\documentclass{{article}}\\begin{{document}}\\tableofcontents {sections}\\pageref{{s5}}\\end{{document}}"
        );
        fs::write(&doc, toc).unwrap();
        let dir_out = compile(&doc).unwrap().parent().unwrap().to_path_buf();
        assert!(!fs::read_to_string(dir_out.join("compiler.log")).unwrap().contains("Rerun"));

        fs::write(&doc, "\\documentclass{article}\\usepackage{noexiste-maestro}\\begin{document}x\\end{document}")
            .unwrap();
        let error = compile(&doc).unwrap_err();
        assert!(error.contains("noexiste-maestro") && error.contains("compiler.log"), "{error}");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    #[ignore = "necesita un motor de LaTeX instalado"]
    fn corta_un_bucle_infinito() {
        let dir = temp("tex-bucle");
        let doc = dir.join("bucle.tex");
        fs::write(&doc, "\\documentclass{article}\\begin{document}\\loop\\iftrue\\repeat\\end{document}").unwrap();
        let start = Instant::now();
        let error = compile_within(&doc, Duration::from_secs(4)).unwrap_err();
        assert!(error.contains("pasó de 4 s"), "{error}");
        assert!(start.elapsed() < Duration::from_secs(30));
        fs::remove_dir_all(dir).unwrap();
    }
}
