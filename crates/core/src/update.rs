//! La consulta solo ocurre al pedirla. Descargar no instala ni abre archivos.
mod proof;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use ureq::{Agent, Body, http::Response};

const REPO: &str = "ErvingMiranda/Maestro-Toolbox";
const CURRENT: &str = env!("CARGO_PKG_VERSION");
const MAX: u64 = 160 * 1024 * 1024;
const BAD: &str = "GitHub no devolvió una publicación estable reconocible.";
const NETWORK: &str = "No pude conectar con GitHub. Revisa la conexión y vuelve a intentarlo.";
const REJECT: &str = "No pude verificar el origen y el contenido del paquete. Se descartó.";
const DISK: &str = "No pude guardar el paquete. Comprueba los permisos y el espacio disponible.";
const CANCEL: &str = "Descarga cancelada.";

#[derive(Debug, Serialize)]
pub struct Offer {
    pub message: String,
    pub packages: Vec<Package>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct Package {
    name: String,
    size: u64,
    digest: String,
    tag: String,
}

fn version(s: &str) -> Option<[u64; 3]> {
    let mut parts = s.split('.');
    let mut next = || {
        let n = parts.next()?;
        if (n.len() > 1 && n.starts_with('0')) || !n.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        n.parse().ok()
    };
    let result = [next()?, next()?, next()?];
    parts.next().is_none().then_some(result)
}

fn formats() -> &'static [&'static str] {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => &["x64-setup.exe"],
        ("macos", "aarch64") => &["aarch64.dmg"],
        ("linux", "x86_64") => &["amd64.AppImage", "amd64.deb"],
        _ => &[],
    }
}

fn hex(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

fn select(release: &Value, current: &str, suffixes: &[&str]) -> Result<Offer, &'static str> {
    if release["draft"] != false || release["prerelease"] != false {
        return Err(BAD);
    }
    let tag = release["tag_name"].as_str().ok_or(BAD)?;
    let v = tag.strip_prefix('v').ok_or(BAD)?;
    let date = release["published_at"]
        .as_str()
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .ok_or(BAD)?
        .date_naive();
    let message = format!("Tienes la {current}. Última versión estable en GitHub, {v} ({date}).");
    let mut packages = Vec::new();
    if version(v).ok_or(BAD)? <= version(current).ok_or(BAD)? {
        return Ok(Offer { message: format!("{message} No hay una versión más reciente."), packages });
    }
    if suffixes.is_empty() {
        return Err("No hay un paquete compatible con tu sistema y arquitectura.");
    }
    let assets = release["assets"].as_array().ok_or(BAD)?;
    for suffix in suffixes {
        let name = format!("Maestro_{v}_{suffix}");
        let mut found = assets.iter().filter(|a| a["name"] == name);
        let item = found.next().ok_or(BAD)?;
        if found.next().is_some() || item["state"] != "uploaded" {
            return Err(BAD);
        }
        let size = item["size"].as_u64().filter(|n| (1..=MAX).contains(n)).ok_or(BAD)?;
        let digest =
            item["digest"].as_str().and_then(|h| h.strip_prefix("sha256:")).filter(|h| hex(h, 64)).ok_or(BAD)?;
        packages.push(Package { name, size, digest: digest.to_owned(), tag: tag.to_owned() });
    }
    Ok(Offer { message, packages })
}

fn agent() -> Agent {
    let tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    let config = Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(180)))
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_body(Some(Duration::from_secs(30)))
        .https_only(true)
        .max_redirects(0)
        .http_status_as_error(false)
        .tls_config(tls)
        .build();
    Agent::new_with_config(config)
}

fn request(client: &Agent, url: &str) -> Result<Response<Body>, &'static str> {
    let response = client.get(url).header("User-Agent", "Maestro-Toolbox").call().map_err(|_| NETWORK)?;
    match response.status().as_u16() {
        200 | 301 | 302 | 303 | 307 | 308 => Ok(response),
        403 | 429 => Err("GitHub ha limitado las consultas. Vuelve a intentarlo más tarde."),
        _ => Err("GitHub no pudo entregar los datos. Vuelve a intentarlo más tarde."),
    }
}

fn api(client: &Agent, path: &str) -> Result<Value, &'static str> {
    let mut r = request(client, &format!("https://api.github.com/repos/{REPO}/{path}"))?;
    if r.status() != 200 {
        return Err(BAD);
    }
    let data = r.body_mut().with_config().limit(4 * 1024 * 1024).read_to_vec().map_err(|_| BAD)?;
    serde_json::from_slice(&data).map_err(|_| BAD)
}

fn latest(client: &Agent) -> Result<Offer, &'static str> {
    select(&api(client, "releases/latest")?, CURRENT, formats())
}

fn manual(e: &str) -> String {
    format!("{e} Puedes consultar las versiones en {}", crate::RELEASES)
}

pub fn check() -> Result<Offer, String> {
    latest(&agent()).map_err(manual)
}

pub fn summary() -> Result<String, String> {
    let offer = check()?;
    let mut info = offer.message;
    for p in offer.packages {
        info.push_str(&format!(
            "\nPara descargar y verificar sin instalar ({} MB) usa mst actualizar descargar {}",
            p.size.div_ceil(1_000_000),
            p.name
        ));
    }
    Ok(format!("{info}\nVía manual: {}", crate::RELEASES))
}

fn allowed(url: &str) -> bool {
    url.starts_with("https://release-assets.githubusercontent.com/") && !url.contains(['\\', '\r', '\n'])
}

fn asset(client: &Agent, p: &Package) -> Result<Response<Body>, &'static str> {
    let r = request(client, &format!("https://github.com/{REPO}/releases/download/{}/{}", p.tag, p.name))?;
    if r.status() == 200 {
        return Ok(r);
    }
    let url = r.headers().get("location").and_then(|h| h.to_str().ok()).filter(|u| allowed(u)).ok_or(BAD)?;
    let file = request(client, url)?;
    if file.status() != 200 {
        return Err(BAD);
    }
    Ok(file)
}

fn active(stop: &AtomicBool) -> Result<(), &'static str> {
    if stop.load(Ordering::Relaxed) { Err(CANCEL) } else { Ok(()) }
}

fn read_package(mut reader: impl Read, p: &Package, stop: &AtomicBool) -> Result<Vec<u8>, &'static str> {
    // Nada llega al disco hasta verificar la procedencia.
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(p.size as usize)
        .map_err(|_| "No hay memoria suficiente. Cierra otras aplicaciones y vuelve a intentarlo.")?;
    let mut buf = [0; 32768];
    let mut hash = Sha256::new();
    loop {
        active(stop)?;
        let n = reader.read(&mut buf).map_err(|_| NETWORK)?;
        if n == 0 {
            break;
        }
        if bytes.len() + n > p.size as usize {
            return Err(REJECT);
        }
        hash.update(&buf[..n]);
        bytes.extend_from_slice(&buf[..n]);
    }
    if bytes.len() != p.size as usize
        || hash.finalize().iter().map(|b| format!("{b:02x}")).collect::<String>() != p.digest
    {
        return Err(REJECT);
    }
    Ok(bytes)
}

fn save(root: &Path, name: &str, bytes: &[u8], stop: &AtomicBool) -> Result<String, &'static str> {
    let mut random = [0; 8];
    getrandom::getrandom(&mut random).map_err(|_| DISK)?;
    let dir = root.join(format!("{:016x}", u64::from_ne_bytes(random)));
    fs::create_dir_all(root).and_then(|_| fs::create_dir(&dir)).map_err(|_| DISK)?;
    let part = dir.join("paquete.part");
    let path = dir.join(name);
    let result = (|| {
        let mut file = fs::File::create_new(&part).map_err(|_| DISK)?;
        file.write_all(bytes).and_then(|_| file.sync_all()).map_err(|_| DISK)?;
        drop(file);
        // Conserva el aviso de Windows para los programas descargados de Internet.
        #[cfg(windows)]
        {
            let mut zone = part.as_os_str().to_os_string();
            zone.push(":Zone.Identifier");
            fs::write(zone, b"[ZoneTransfer]\r\nZoneId=3\r\n").map_err(|_| DISK)?;
        }
        active(stop)?;
        fs::rename(&part, &path).map_err(|_| DISK)?;
        Ok(format!("Paquete verificado y guardado en {}. No se ha instalado.", path.display()))
    })();
    if result.is_err() {
        let _ = fs::remove_file(part);
        let _ = fs::remove_dir(dir);
    }
    result
}

fn fetch(name: &str, stop: &AtomicBool) -> Result<String, &'static str> {
    active(stop)?;
    let client = agent();
    let p = latest(&client)?
        .packages
        .into_iter()
        .find(|a| a.name == name)
        .ok_or("La selección ya no está disponible. Consulta de nuevo con mst actualizar.")?;
    active(stop)?;
    let bytes = read_package(asset(&client, &p)?.body_mut().as_reader(), &p, stop)?;
    active(stop)?;
    let tag = api(&client, &format!("commits/refs/tags/{}", p.tag))?;
    let commit = tag["sha"].as_str().filter(|s| hex(s, 40)).ok_or(REJECT)?;
    active(stop)?;
    let evidence = api(&client, &format!("attestations/sha256:{}?per_page=20", p.digest))?;
    if !proof::accepts(&evidence, &p.name, &p.digest, commit) {
        return Err(REJECT);
    }
    active(stop)?;
    if !latest(&client)?.packages.contains(&p) {
        return Err(REJECT);
    }
    active(stop)?;
    save(&crate::store::home().join("descargas"), &p.name, &bytes, stop)
}

pub fn download(name: &str, stop: &AtomicBool) -> Result<String, String> {
    fetch(name, stop).map_err(|e| if e == CANCEL { e.to_string() } else { manual(e) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn release() -> Value {
        json!({"tag_name":"v2.10.0","draft":false,"prerelease":false,"published_at":"2026-01-01T00:00:00Z",
        "assets":[{"name":"Maestro_2.10.0_prueba","state":"uploaded","size":3,"digest":"sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"}]})
    }

    #[test]
    fn stable_numeric_only() {
        for v in ["1", "1.4", "v1.4.0", "1.04.0", "1.4.0-beta", "1.4.+1", "1.4.0.0", "1..0", "18446744073709551616.0.0"]
        {
            assert_eq!(version(v), None);
        }
        assert_eq!(select(&release(), "2.9.1", &["prueba"]).unwrap().packages.len(), 1);
        for local in ["2.10.0", "3.0.0"] {
            assert!(select(&release(), local, &["prueba"]).unwrap().packages.is_empty());
        }
    }

    #[test]
    fn only_complete_releases() {
        let fails = |r: &Value| select(r, "1.0.0", &["prueba"]).is_err();
        for (key, value) in [
            ("draft", json!(true)),
            ("prerelease", json!(true)),
            ("draft", Value::Null),
            ("tag_name", json!("v9.0.0")),
            ("published_at", json!("ayer")),
        ] {
            let mut r = release();
            r[key] = value;
            assert!(fails(&r));
        }
        for (key, value) in [
            ("size", json!(0)),
            ("size", json!(MAX + 1)),
            ("digest", json!("sha256:abc")),
            ("name", json!("../archivo")),
            ("state", json!("new")),
        ] {
            let mut r = release();
            r["assets"][0][key] = value;
            assert!(fails(&r));
        }
        let mut r = release();
        let duplicate = r["assets"][0].clone();
        r["assets"].as_array_mut().unwrap().push(duplicate);
        assert!(fails(&r));
        assert!(select(&release(), "1.0.0", &[]).is_err());
        assert!(select(&release(), "1.0.0", &["otra"]).is_err());
    }

    #[test]
    fn only_github_assets() {
        assert!(allowed("https://release-assets.githubusercontent.com/archivo"));
        for url in [
            "http://release-assets.githubusercontent.com/a",
            "https://release-assets.githubusercontent.com@otro/a",
            "https://release-assets.githubusercontent.com.otro/a",
            "file:///a",
            "/relativa",
            "https://otro/a",
        ] {
            assert!(!allowed(url));
        }
    }

    #[test]
    fn exact_bytes_and_cancellation() {
        let p = select(&release(), "1.0.0", &["prueba"]).unwrap().packages.remove(0);
        let stop = AtomicBool::new(false);
        assert_eq!(read_package(&b"abc"[..], &p, &stop).unwrap(), b"abc");
        for data in ["", "ab", "abd", "abcd"] {
            assert_eq!(read_package(data.as_bytes(), &p, &stop).unwrap_err(), REJECT);
        }
        stop.store(true, Ordering::Relaxed);
        assert_eq!(read_package(&b"abc"[..], &p, &stop).unwrap_err(), CANCEL);
        assert_eq!(fetch("prueba", &stop).unwrap_err(), CANCEL);
    }

    #[test]
    fn no_overwrite_or_partial_downloads() {
        let root = crate::store::test_home().join("descargas-prueba");
        fs::create_dir_all(&root).unwrap();
        let stop = AtomicBool::new(true);
        assert_eq!(save(&root, "ejemplo", b"abc", &stop).unwrap_err(), CANCEL);
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
        stop.store(false, Ordering::Relaxed);
        for _ in 0..2 {
            save(&root, "ejemplo", b"abc", &stop).unwrap();
        }
        assert_eq!(fs::read_dir(&root).unwrap().count(), 2);
        for dir in fs::read_dir(&root).unwrap() {
            let path = dir.unwrap().path().join("ejemplo");
            assert_eq!(fs::read(&path).unwrap(), b"abc");
            fs::remove_file(&path).unwrap();
            fs::remove_dir(path.parent().unwrap()).unwrap();
        }
        fs::remove_dir(root).unwrap();
    }
}
