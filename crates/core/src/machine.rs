//! Cómo va el equipo: procesador, memoria, discos y qué programas pesan más.

use serde::Serialize;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    thread,
};
use sysinfo::{Disks, MINIMUM_CPU_UPDATE_INTERVAL, ProcessRefreshKind, ProcessesToUpdate, System};

#[derive(Debug, Clone, Serialize)]
pub struct Machine {
    /// De 0 a 100, sobre todos los núcleos.
    pub cpu: f32,
    pub cores: usize,
    pub memory: Usage,
    pub uptime: u64,
    pub disks: Vec<Disk>,
    pub apps: Vec<App>,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Usage {
    pub used: u64,
    pub total: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Disk {
    pub path: PathBuf,
    pub usage: Usage,
}

/// Un programa con todos sus procesos sumados: un navegador abre decenas.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct App {
    pub name: String,
    pub memory: u64,
    pub cpu: f32,
    pub processes: usize,
}

/// El uso del procesador es una diferencia entre dos lecturas, por eso se conserva la anterior.
pub struct Monitor(System);

impl Monitor {
    pub fn new() -> Result<Self, String> {
        let mut m = Self(System::new().map_err(|e| format!("No pude consultar el equipo: {e}"))?);
        m.refresh();
        Ok(m)
    }

    fn refresh(&mut self) {
        self.0.refresh_cpu_usage();
        self.0.refresh_memory();
        let what = ProcessRefreshKind::nothing().with_cpu().with_memory();
        self.0.refresh_processes_specifics(ProcessesToUpdate::All, true, what);
    }

    pub fn read(&mut self) -> Machine {
        self.refresh();
        let cores = self.0.cpus().len().max(1);
        let list = self.0.processes().values();
        let rows = list.map(|p| (p.name().to_string_lossy().into_owned(), p.memory(), p.cpu_usage() / cores as f32));
        Machine {
            cpu: self.0.global_cpu_usage(),
            cores,
            memory: Usage { used: self.0.used_memory(), total: self.0.total_memory() },
            uptime: System::uptime().unwrap_or(0),
            disks: disks(),
            apps: heaviest(rows),
        }
    }
}

/// Una lectura suelta. Tarda lo mínimo para poder medir el procesador.
pub fn read() -> Result<Machine, String> {
    let mut m = Monitor::new()?;
    thread::sleep(MINIMUM_CPU_UPDATE_INTERVAL);
    Ok(m.read())
}

fn disks() -> Vec<Disk> {
    let Ok(list) = Disks::new_with_refreshed_list() else { return Vec::new() };
    let mut out: Vec<Disk> = list
        .iter()
        .filter(|d| d.total_space() > 0)
        .map(|d| Disk {
            path: d.mount_point().into(),
            usage: Usage { used: d.total_space() - d.available_space().min(d.total_space()), total: d.total_space() },
        })
        .collect();
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out.dedup_by(|a, b| a.path == b.path);
    out
}

/// Bytes libres en el disco donde está `path`, exista o no.
pub(crate) fn free(path: &Path) -> Option<u64> {
    let on = disks().into_iter().filter(|d| path.starts_with(&d.path));
    on.max_by_key(|d| d.path.as_os_str().len()).map(|d| d.usage.total - d.usage.used)
}

fn heaviest(rows: impl Iterator<Item = (String, u64, f32)>) -> Vec<App> {
    let mut by_name: HashMap<String, App> = HashMap::new();
    for (name, memory, cpu) in rows {
        let name = name.strip_suffix(".exe").unwrap_or(&name).to_string();
        let a = by_name.entry(name.clone()).or_insert(App { name, memory: 0, cpu: 0.0, processes: 0 });
        a.memory += memory;
        a.cpu += cpu;
        a.processes += 1;
    }
    let mut out: Vec<App> = by_name.into_values().collect();
    out.sort_by(|a, b| b.memory.cmp(&a.memory).then_with(|| a.name.cmp(&b.name)));
    out.truncate(8);
    out
}

#[test]
fn suma_los_procesos_de_cada_programa() {
    let row = |n: &str, m| (n.to_string(), m, 1.0);
    let many = (0..20).map(|i| row(&format!("p{i}"), i));
    let v = heaviest([row("nav.exe", 100), row("editor", 150), row("nav.exe", 90)].into_iter().chain(many));
    assert_eq!(v[0], App { name: "nav".into(), memory: 190, cpu: 2.0, processes: 2 });
    assert_eq!((v[1].name.as_str(), v.len()), ("editor", 8));
}

#[test]
fn lee_este_equipo() {
    let m = read().unwrap();
    assert!(m.memory.used > 0 && m.memory.used <= m.memory.total && m.cores > 0, "{m:?}");
    assert!((0.0..=100.0).contains(&m.cpu) && !m.apps.is_empty(), "{m:?}");
    assert!(free(&std::env::temp_dir().join("no-existe")).is_some_and(|n| n > 0));
}
