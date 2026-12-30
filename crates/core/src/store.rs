//! Lo que Maestro recuerda: tema, notas y documentos recientes, en archivos de texto.

use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

/// Bosque y Atardecer están dibujados a mano. Los demás se derivan de un solo color.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Theme {
    #[default]
    Bosque,
    Atardecer,
    Color(u8, u8, u8),
}

/// Colores con nombre propio.
const SEEDS: [(&str, Theme); 4] = [
    ("océano", Theme::Color(0x5b, 0x8f, 0xa8)),
    ("lavanda", Theme::Color(0x92, 0x88, 0xb8)),
    ("café", Theme::Color(0xa5, 0x85, 0x69)),
    ("noche", Theme::Color(0x56, 0x64, 0x86)),
];

impl Theme {
    /// Con o sin tildes, o un color como #7d9f88.
    pub fn parse(s: &str) -> Option<Self> {
        let s = crate::plain(s.trim());
        let seed = || crate::detect::color(&s).map(|(r, g, b)| Self::Color(r, g, b));
        Self::all().into_iter().find(|t| crate::plain(&t.name()) == s).or_else(seed)
    }
    pub fn name(self) -> String {
        match self {
            Self::Bosque => "bosque".into(),
            Self::Atardecer => "atardecer".into(),
            Self::Color(r, g, b) => match SEEDS.iter().find(|s| s.1 == self) {
                Some((name, _)) => (*name).into(),
                None => format!("#{r:02x}{g:02x}{b:02x}"),
            },
        }
    }
    pub fn all() -> [Self; 6] {
        let [a, b, c, d] = SEEDS.map(|s| s.1);
        [Self::Bosque, Self::Atardecer, a, b, c, d]
    }
    /// El siguiente de la lista. Tras uno a medida se vuelve al primero.
    pub fn next(self) -> Self {
        let all = Self::all();
        all.iter().position(|t| *t == self).map_or(Self::Bosque, |i| all[(i + 1) % all.len()])
    }
}

/// Cómo se ven los documentos en la ventana.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Style {
    #[default]
    Maestro,
    Academico,
    Cuaderno,
    Pizarra,
}

impl Style {
    pub const ALL: [Self; 4] = [Self::Maestro, Self::Academico, Self::Cuaderno, Self::Pizarra];
    pub fn parse(s: &str) -> Option<Self> {
        let s = crate::plain(s.trim());
        Self::ALL.into_iter().find(|x| crate::plain(x.name()) == s)
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Maestro => "maestro",
            Self::Academico => "académico",
            Self::Cuaderno => "cuaderno",
            Self::Pizarra => "pizarra",
        }
    }
}

/// MAESTRO_HOME manda; si no, la carpeta de configuración del sistema.
pub fn home() -> PathBuf {
    // Una prueba que olvide pedir su carpeta no puede acabar escribiendo en la tuya.
    #[cfg(test)]
    if env::var_os("MAESTRO_HOME").is_none() {
        return test_home();
    }
    let var = |k| env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(p) = var("MAESTRO_HOME") {
        return p;
    }
    if cfg!(windows) {
        return var("APPDATA").unwrap_or_else(env::temp_dir).join("Maestro");
    }
    var("XDG_CONFIG_HOME")
        .or_else(|| var("HOME").map(|h| h.join(".config")))
        .unwrap_or_else(env::temp_dir)
        .join("maestro")
}

pub(crate) fn read(name: &str) -> String {
    fs::read_to_string(home().join(name)).unwrap_or_default()
}

pub(crate) fn write(name: &str, text: &str) -> Result<(), String> {
    let dir = home();
    let fail = |e: std::io::Error| format!("No pude guardar en {}: {e}", dir.display());
    if let Some(parent) = dir.join(name).parent() {
        fs::create_dir_all(parent).map_err(fail)?;
    }
    replace(&dir.join(name), text.as_bytes()).map_err(fail)
}

/// Escribe aparte y renombra: un corte a mitad, o un disco lleno, no deja vacío el archivo que había.
pub fn replace(to: &Path, data: &[u8]) -> std::io::Result<()> {
    let mut tmp = to.as_os_str().to_owned();
    tmp.push(format!(".{}.tmp", std::process::id()));
    let tmp = PathBuf::from(tmp);
    fs::write(&tmp, data).inspect_err(|_| drop(fs::remove_file(&tmp)))?;
    put(&tmp, to)
}

/// Pone un archivo ya escrito en su sitio. En Windows un antivirus o una copia de seguridad puede tener abierto el de
/// antes un instante; si no hay forma, el nuevo no se queda por ahí.
pub(crate) fn put(tmp: &Path, to: &Path) -> std::io::Result<()> {
    let mut done = fs::rename(tmp, to);
    for _ in 0..10 {
        if !(cfg!(windows) && done.as_ref().is_err_and(|e| matches!(e.raw_os_error(), Some(5 | 32)))) || to.is_dir() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
        done = fs::rename(tmp, to);
    }
    if done.is_err() {
        let _ = fs::remove_file(tmp);
    }
    done
}

pub fn theme() -> Theme {
    Theme::parse(&read("tema.txt")).unwrap_or_default()
}
pub fn set_theme(t: Theme) -> Result<(), String> {
    write("tema.txt", &t.name())
}

pub fn style() -> Style {
    Style::parse(&read("estilo.txt")).unwrap_or_default()
}
pub fn set_style(s: Style) -> Result<(), String> {
    write("estilo.txt", s.name())
}

/// Las notas más nuevas primero.
pub fn notes() -> Vec<String> {
    let mut v: Vec<String> = read("notas.md").lines().filter_map(|l| l.strip_prefix("- ")).map(String::from).collect();
    v.reverse();
    v
}
pub fn add_note(n: &str) -> Result<(), String> {
    let dir = home();
    let fail = |e: std::io::Error| format!("No pude guardar la nota en {}: {e}", dir.display());
    fs::create_dir_all(&dir).map_err(fail)?;
    let line = n.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut f = fs::OpenOptions::new().create(true).append(true).open(dir.join("notas.md")).map_err(fail)?;
    f.write_all(format!("- {line}\n").as_bytes()).map_err(fail)
}

/// Quita la última nota con ese texto exacto.
pub fn remove_note(n: &str) -> Result<(), String> {
    let text = read("notas.md");
    let mut lines: Vec<&str> = text.lines().collect();
    if let Some(i) = lines.iter().rposition(|l| l.strip_prefix("- ") == Some(n)) {
        lines.remove(i);
        write("notas.md", &lines.iter().map(|l| format!("{l}\n")).collect::<String>())?;
    }
    Ok(())
}

pub fn recents() -> Vec<PathBuf> {
    read("recientes.txt").lines().filter(|l| !l.is_empty()).map(PathBuf::from).collect()
}
/// Perder un reciente no debe impedir abrir el documento, por eso no devuelve error.
pub fn add_recent(p: &Path) {
    let mut v = recents();
    v.retain(|x| x != p);
    v.insert(0, p.into());
    v.truncate(12);
    let text: Vec<String> = v.iter().map(|p| p.to_string_lossy().into_owned()).collect();
    let _ = write("recientes.txt", &text.join("\n"));
}

/// Una carpeta temporal para todas las pruebas que guardan algo: ninguna toca tu configuración.
#[cfg(test)]
pub(crate) fn test_home() -> PathBuf {
    static HOME: std::sync::LazyLock<PathBuf> = std::sync::LazyLock::new(|| {
        let dir = env::temp_dir().join(format!("maestro-prueba-{}", std::process::id()));
        // El sistema repite los números de proceso: puede quedar algo de otra vez.
        let _ = fs::remove_dir_all(&dir);
        // SAFETY: se cambia una sola vez, y ninguna prueba lee el entorno sin pasar por la biblioteca estándar.
        unsafe { env::set_var("MAESTRO_HOME", &dir) };
        dir
    });
    HOME.clone()
}

#[test]
fn recuerda_notas_recientes_y_tema() {
    let dir = test_home();
    assert_eq!(theme(), Theme::Bosque);
    set_theme(Theme::Atardecer).unwrap();
    assert_eq!(theme(), Theme::Atardecer);
    let custom = Theme::parse("#7D9F88").unwrap();
    set_theme(custom).unwrap();
    assert_eq!((theme(), custom.name().as_str(), custom.next()), (custom, "#7d9f88", Theme::Bosque));
    for t in Theme::all() {
        assert_eq!(Theme::parse(&t.name()), Some(t));
    }
    assert_eq!(Theme::parse("cafe"), Theme::parse("Café"));
    assert_eq!(Theme::parse("nada"), None);
    set_style(Style::Academico).unwrap();
    assert_eq!((style(), Style::parse("ACADEMICO")), (Style::Academico, Some(Style::Academico)));
    #[cfg(windows)]
    {
        use crate::shortcut::{get, set};
        assert_eq!(get(), None);
        set(Some('K')).unwrap();
        assert_eq!(get(), Some('K'));
        set(None).unwrap();
        assert_eq!(get(), None);
    }
    add_note("una\nnota  con ñ").unwrap();
    add_note("otra").unwrap();
    assert_eq!(notes(), ["otra", "una nota con ñ"]);
    remove_note("otra").unwrap();
    remove_note("no existe").unwrap();
    assert_eq!(notes(), ["una nota con ñ"]);
    for i in 0..20 {
        add_recent(Path::new(&format!("/d/{i}.md")));
    }
    add_recent(Path::new("/d/15.md"));
    assert_eq!(recents().len(), 12);
    assert_eq!(recents()[0], Path::new("/d/15.md"));
    for name in ["tema.txt", "estilo.txt", "notas.md", "recientes.txt"] {
        fs::remove_file(dir.join(name)).unwrap();
    }
}
