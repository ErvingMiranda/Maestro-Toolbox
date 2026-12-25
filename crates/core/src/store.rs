//! Lo que Maestro recuerda: tema, notas y documentos recientes, en archivos de texto.

use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Theme {
    #[default]
    Bosque,
    Atardecer,
}

impl Theme {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "bosque" => Some(Self::Bosque),
            "atardecer" => Some(Self::Atardecer),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Bosque => "bosque",
            Self::Atardecer => "atardecer",
        }
    }
    pub fn other(self) -> Self {
        match self {
            Self::Bosque => Self::Atardecer,
            Self::Atardecer => Self::Bosque,
        }
    }
}

/// MAESTRO_HOME manda; si no, la carpeta de configuración del sistema.
pub fn home() -> PathBuf {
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
    fs::create_dir_all(&dir).map_err(fail)?;
    // Escribir aparte y renombrar: un corte a mitad no deja el archivo vacío.
    let tmp = dir.join(format!("{name}.{}.tmp", std::process::id()));
    fs::write(&tmp, text).map_err(fail)?;
    fs::rename(&tmp, dir.join(name)).map_err(fail)
}

pub fn theme() -> Theme {
    Theme::parse(read("tema.txt").trim()).unwrap_or_default()
}
pub fn set_theme(t: Theme) -> Result<(), String> {
    write("tema.txt", t.name())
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

#[test]
fn recuerda_notas_recientes_y_tema() {
    let dir = env::temp_dir().join(format!("maestro-prueba-{}", std::process::id()));
    // SAFETY: es la única prueba que lee o cambia MAESTRO_HOME.
    unsafe { env::set_var("MAESTRO_HOME", &dir) };
    assert_eq!(theme(), Theme::Bosque);
    set_theme(Theme::Atardecer).unwrap();
    assert_eq!(theme(), Theme::Atardecer);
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
    fs::remove_dir_all(&dir).unwrap();
}
