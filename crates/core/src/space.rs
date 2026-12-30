//! Qué ocupa el disco. Mide una carpeta entera y deja navegarla sin volver a leerla.

use rayon::prelude::*;
use serde::Serialize;
use std::{
    env, fs,
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
};

/// Por debajo de esto no se guarda el detalle: un disco tiene millones de archivos diminutos.
const SMALL: u64 = 1 << 20;
/// Lo que se devuelve de cada carpeta. El resto se junta en una sola entrada.
const SHOWN: usize = 40;

#[derive(Debug, Default)]
struct Node {
    name: String,
    size: u64,
    files: u64,
    dir: bool,
    kids: Vec<Node>,
}

/// Se puede mirar y detener desde otro hilo mientras se mide.
#[derive(Default)]
pub struct Progress {
    pub files: AtomicU64,
    pub bytes: AtomicU64,
    pub denied: AtomicU64,
    pub stop: AtomicBool,
}

pub struct Scan {
    root: PathBuf,
    tree: Node,
    denied: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Item {
    pub name: String,
    pub size: u64,
    pub files: u64,
    pub dir: bool,
    /// Falta en lo que agrupa varios archivos: no hay nada que abrir.
    pub path: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Folder {
    pub path: PathBuf,
    pub root: PathBuf,
    pub size: u64,
    pub files: u64,
    pub items: Vec<Item>,
    /// Carpetas que el sistema no dejó leer.
    pub denied: u64,
}

/// Lo que se mide si no se dice qué: el disco del sistema en Windows, tu carpeta en los demás.
pub fn default_root() -> PathBuf {
    let var = |k| env::var_os(k).filter(|v| !v.is_empty());
    if cfg!(windows) {
        let mut drive = var("SystemDrive").unwrap_or_else(|| "C:".into());
        drive.push("\\");
        return drive.into();
    }
    var("HOME").map_or_else(|| "/".into(), PathBuf::from)
}

impl Scan {
    pub fn new(root: &Path, p: &Progress) -> Result<Self, String> {
        let root = std::path::absolute(root).map_err(|e| e.to_string())?;
        fs::read_dir(&root).map_err(|e| format!("No pude leer {}: {e}", root.display()))?;
        let tree = walk(&root, String::new(), p, block(&root));
        if p.stop.load(Relaxed) {
            return Err("Medición cancelada.".into());
        }
        Ok(Self { root, tree, denied: p.denied.load(Relaxed) })
    }

    fn names(&self, path: &Path) -> Option<Vec<String>> {
        let rel = path.strip_prefix(&self.root).ok()?;
        rel.components()
            .map(|c| if let Component::Normal(n) = c { Some(n.to_string_lossy().into_owned()) } else { None })
            .collect()
    }

    fn find(&self, path: &Path) -> Option<&Node> {
        self.names(path)?.iter().try_fold(&self.tree, |n, name| n.kids.iter().find(|k| k.name == *name))
    }

    pub fn contains(&self, path: &Path) -> bool {
        self.find(path).is_some()
    }

    pub fn folder(&self, path: &Path) -> Option<Folder> {
        let n = self.find(path).filter(|n| n.dir)?;
        let item = |k: &Node| Item {
            name: k.name.clone(),
            size: k.size,
            files: k.files,
            dir: k.dir,
            path: Some(path.join(&k.name)),
        };
        let mut items: Vec<Item> = n.kids.iter().take(SHOWN).map(item).collect();
        let shown: (u64, u64) = items.iter().fold((0, 0), |s, i| (s.0 + i.size, s.1 + i.files));
        let (size, files) = (n.size.saturating_sub(shown.0), n.files.saturating_sub(shown.1));
        if size > 0 {
            items.push(Item { name: "Lo demás".into(), size, files, dir: false, path: None });
        }
        Some(Folder {
            path: path.into(),
            root: self.root.clone(),
            size: n.size,
            files: n.files,
            items,
            denied: self.denied,
        })
    }

    /// Manda algo medido a la Papelera y descuenta su tamaño de todas las carpetas que lo contienen.
    pub fn recycle(&mut self, path: &Path) -> Result<(), String> {
        let names = self.names(path).filter(|n| !n.is_empty() && self.contains(path));
        let names = names.ok_or("Eso no está en la carpeta que mediste.")?;
        protected(path, &places())?;
        trash::delete(path).map_err(|e| format!("No pude enviarlo a la Papelera: {e}"))?;
        self.forget(&names);
        Ok(())
    }

    fn forget(&mut self, names: &[String]) {
        let Some(gone) = names.iter().try_fold(&self.tree, |n, x| n.kids.iter().find(|k| k.name == *x)) else { return };
        let (size, files) = (gone.size, gone.files);
        let mut n = &mut self.tree;
        for (i, name) in names.iter().enumerate() {
            n.size -= size;
            n.files -= files;
            if i + 1 == names.len() {
                return n.kids.retain(|k| k.name != *name);
            }
            n = n.kids.iter_mut().find(|k| k.name == *name).unwrap();
        }
    }
}

/// Lo mínimo que gasta cada archivo o carpeta. En una memoria exFAT puede ser 1 MB, y miles de archivos diminutos la
/// llenan. Con los 4 KB de siempre basta con el tamaño: Windows guarda los más pequeños dentro de su propio índice.
#[cfg(windows)]
fn block(root: &Path) -> u64 {
    use windows::{Win32::Storage::FileSystem::GetDiskFreeSpaceW, core::HSTRING};
    let (mut sectors, mut bytes) = (0, 0);
    // SAFETY: la ruta y los dos números viven hasta que la llamada termina.
    let done = unsafe { GetDiskFreeSpaceW(&HSTRING::from(root), Some(&mut sectors), Some(&mut bytes), None, None) };
    let size = u64::from(sectors) * u64::from(bytes);
    if done.is_ok() && size > 4096 { size } else { 1 }
}
#[cfg(unix)]
fn block(_: &Path) -> u64 {
    1
}

fn walk(dir: &Path, name: String, p: &Progress, block: u64) -> Node {
    let own = if block > 1 { block } else { 0 };
    let mut node = Node { name, dir: true, size: own, ..Default::default() };
    if p.stop.load(Relaxed) {
        return node;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        p.denied.fetch_add(1, Relaxed);
        return node;
    };
    let mut dirs = Vec::new();
    for e in entries.flatten() {
        // Los accesos directos a otra carpeta se saltan: contarían dos veces o darían vueltas sin fin.
        let Ok(kind) = e.file_type() else { continue };
        let name = e.file_name().to_string_lossy().into_owned();
        if kind.is_dir() {
            dirs.push((e.path(), name));
        } else if kind.is_file()
            && let Ok(m) = e.metadata()
        {
            let size = on_disk(&e, &m).next_multiple_of(block);
            node.size += size;
            node.files += 1;
            if size >= SMALL {
                node.kids.push(Node { name, size, files: 1, ..Default::default() });
            }
        }
    }
    p.files.fetch_add(node.files, Relaxed);
    p.bytes.fetch_add(node.size, Relaxed);
    let folders: Vec<Node> = dirs.into_par_iter().map(|(path, name)| walk(&path, name, p, block)).collect();
    for f in folders {
        node.size += f.size;
        node.files += f.files;
        if f.size >= SMALL {
            node.kids.push(f);
        }
    }
    node.kids.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
    node.kids.shrink_to_fit();
    node
}

#[cfg(windows)]
fn on_disk(e: &fs::DirEntry, m: &fs::Metadata) -> u64 {
    use std::os::windows::fs::MetadataExt;
    use windows::{Win32::Storage::FileSystem::GetCompressedFileSizeW, core::HSTRING};
    // Los archivos de OneDrive que solo están en la nube dicen su tamaño, pero no ocupan.
    const CLOUD: u32 = 0x1000 | 0x40_0000;
    // Un disco virtual puede decir 512 GB y ocupar 10; lo comprimido también ocupa menos.
    const SPARSE_OR_COMPRESSED: u32 = 0x200 | 0x800;
    let kind = m.file_attributes();
    if kind & CLOUD != 0 {
        return 0;
    }
    if kind & SPARSE_OR_COMPRESSED == 0 {
        return m.len();
    }
    let mut high = 0;
    // SAFETY: la ruta y `high` viven hasta que la llamada termina.
    let low = unsafe { GetCompressedFileSizeW(&HSTRING::from(e.path().as_path()), Some(&mut high)) };
    let real = u64::from(high) << 32 | u64::from(low);
    // Si falla devuelve u32::MAX, así que nunca se acepta más de lo que dice medir.
    real.min(m.len())
}
#[cfg(unix)]
fn on_disk(_: &fs::DirEntry, m: &fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    m.blocks() * 512
}

/// Carpetas que Maestro no toca: `system` con todo lo de dentro.
struct Places {
    home: PathBuf,
    system: Vec<PathBuf>,
}

fn places() -> Places {
    let var = |k| env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let vars = ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)", "ProgramW6432", "ProgramData"];
    let unix =
        ["/bin", "/boot", "/dev", "/etc", "/lib", "/proc", "/sbin", "/sys", "/usr", "/var", "/System", "/Library"];
    let system = vars.into_iter().filter_map(var);
    let system = if cfg!(windows) { system.collect() } else { unix.iter().map(PathBuf::from).collect() };
    Places { home: var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default(), system }
}

/// Windows no distingue mayúsculas en las rutas.
fn parts(p: &Path) -> Vec<String> {
    p.components().map(|c| c.as_os_str().to_string_lossy().to_lowercase()).collect()
}

/// Prefiere negarse de más: quitar una carpeta de un programa o del sistema puede romperlos.
fn protected(path: &Path, at: &Places) -> Result<(), String> {
    let (p, home) = (parts(path), parts(&at.home));
    if !path.is_absolute() || path.components().any(|c| matches!(c, Component::ParentDir | Component::CurDir)) {
        return Err("Esa ruta no es válida.".into());
    }
    if path.parent().is_none() || at.system.iter().any(|s| p.starts_with(&parts(s))) {
        return Err("Es parte del sistema y Maestro no lo toca.".into());
    }
    let at_root = path.parent().is_some_and(|d| d.parent().is_none());
    if at_root
        && ["$", "pagefile.", "hiberfil.", "swapfile.", "system volume", "recovery", "boot"]
            .iter()
            .any(|s| p[p.len() - 1].starts_with(s))
    {
        return Err("Es parte del sistema y Maestro no lo toca.".into());
    }
    if home.is_empty() || home.starts_with(&p) {
        return Err("Ahí está tu carpeta de usuario.".into());
    }
    if let Some(inside) = p.strip_prefix(home.as_slice()) {
        let temp = ["appdata", "local", "temp"];
        if inside[0] == "appdata" && !(inside.len() > 3 && inside[..3] == temp) {
            return Err("Son datos de un programa. Desinstálalo o límpialo desde el propio programa.".into());
        }
        if inside.len() == 1 && path.is_dir() {
            return Err("Es una carpeta principal de tu usuario. Entra y elige qué quitar.".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mide_navega_y_descuenta() {
        let root = env::temp_dir().join(format!("maestro-espacio-{}", std::process::id()));
        let mb = |n: usize| vec![7u8; n << 20];
        fs::create_dir_all(root.join("a/b")).unwrap();
        fs::write(root.join("a/b/grande.bin"), mb(3)).unwrap();
        fs::write(root.join("a/otro.bin"), mb(2)).unwrap();
        fs::write(root.join("nota.txt"), "hola").unwrap();
        let mut s = Scan::new(&root, &Progress::default()).unwrap();
        let top = s.folder(&root).unwrap();
        assert_eq!((top.files, top.items[0].name.as_str(), top.items[0].dir), (3, "a", true));
        assert!(top.items.last().unwrap().path.is_none() && top.size > 5 << 20);
        let a = s.folder(&root.join("a")).unwrap();
        assert_eq!(a.items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["b", "otro.bin"]);
        assert!(s.folder(&root.join("a/../..")).is_none() && s.folder(Path::new("otra")).is_none());
        s.forget(&["a".into(), "b".into()]);
        assert_eq!(s.folder(&root.join("a")).unwrap().files, 1);
        assert_eq!(s.folder(&root).unwrap().files, 2);
        let stopped = Progress { stop: true.into(), ..Default::default() };
        assert!(Scan::new(&root, &stopped).is_err());
        fs::remove_dir_all(&root).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn un_archivo_hueco_no_cuenta_por_lo_que_dice() {
        let dir = env::temp_dir().join(format!("maestro-hueco-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("disco.img");
        fs::File::create(&file).unwrap();
        assert!(
            std::process::Command::new("fsutil")
                .args(["sparse", "setflag"])
                .arg(&file)
                .output()
                .unwrap()
                .status
                .success()
        );
        fs::OpenOptions::new().write(true).open(&file).unwrap().set_len(8 << 30).unwrap();
        let s = Scan::new(&dir, &Progress::default()).unwrap();
        assert!(s.tree.size < 1 << 20, "{}", s.tree.size);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn en_un_disco_de_bloques_grandes_cuenta_el_bloque() {
        let dir = crate::store::test_home().join("bloques");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("dentro")).unwrap();
        for f in ["a.txt", "dentro/b.txt", "dentro/c.txt"] {
            fs::write(dir.join(f), "x").unwrap();
        }
        // Tres archivos y dos carpetas.
        assert_eq!(walk(&dir, String::new(), &Progress::default(), 1 << 20).size, 5 << 20);
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn no_toca_el_sistema_ni_las_carpetas_principales() {
        let at =
            Places { home: r"C:\Users\ana".into(), system: vec![r"C:\Windows".into(), r"C:\Program Files".into()] };
        for bad in [
            r"C:\",
            r"c:\windows\System32\x.dll",
            r"C:\Program Files",
            r"C:\Users",
            r"C:\Users\Ana",
            r"C:\$Recycle.Bin",
            r"C:\pagefile.sys",
            r"C:\Users\ana\AppData\Local\Programa",
            r"C:\Users\ana\AppData\Local\Temp",
            r"C:\Users\ana\Downloads\..\..\..\Windows",
            r"relativa\x",
        ] {
            assert!(protected(Path::new(bad), &at).is_err(), "{bad}");
        }
        for ok in [
            r"C:\Users\ana\Downloads\viejo.iso",
            r"C:\Users\ana\AppData\Local\Temp\x",
            r"D:\juegos",
            r"C:\Windowsillo\x",
        ] {
            assert!(protected(Path::new(ok), &at).is_ok(), "{ok}");
        }
    }
}
