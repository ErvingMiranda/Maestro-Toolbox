//! Un video al azar, con la API oficial de YouTube y la clave de cada persona.
//! La clave vive en el almacén de credenciales y viaja en una cabecera: nunca en una dirección ni en un error.

use crate::search::Site;
use serde_json::Value;
use std::time::Duration;

/// Dónde se crea la clave.
pub const CONSOLE: &str = "https://console.cloud.google.com/apis/library/youtube.googleapis.com";
const NO_KEY: &str = "Para elegir al azar hace falta una clave gratuita de YouTube. Ponla en Ajustes, en la ventana, o con: mst conectar youtube";
const ODD: &str = "YouTube respondió algo que no entiendo. Vuelve a probar en un rato.";
/// Cada orden enseña otra parte de un canal, porque de una vez solo se ven 50 videos.
const ORDERS: [&str; 5] = ["date", "rating", "relevance", "title", "viewCount"];

#[derive(Debug, PartialEq)]
pub struct Video {
    pub id: String,
    pub title: String,
    pub channel: String,
}

/// Comprueba la clave con YouTube y, si vale, la guarda.
pub fn connect(key: &str) -> Result<(), String> {
    let key = key.trim();
    if key.is_empty() || key.len() > 200 || !key.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("Eso no parece una clave de YouTube. Cópiala entera desde Google Cloud.".into());
    }
    // La consulta más barata: no gasta de las 100 búsquedas del día.
    ask(key, "videoCategories", &[("part", "snippet"), ("regionCode", "US")])?;
    vault::set(Some(key))
}

pub fn disconnect() -> Result<(), String> {
    vault::set(None)
}

pub fn connected() -> Result<bool, String> {
    vault::get().map(|k| k.is_some())
}

/// Un video al azar de lo que se busca. Si es el nombre de un canal, de ese canal.
pub fn random(site: Site, query: &str) -> Result<Video, String> {
    let key = vault::get()?.ok_or(NO_KEY)?;
    pick(site, query, |params| ask(&key, "search", params), roll)
}

type Params<'a> = [(&'a str, &'a str)];

fn pick(
    site: Site,
    query: &str,
    mut ask: impl FnMut(&Params) -> Result<Value, String>,
    mut roll: impl FnMut(usize) -> usize,
) -> Result<Video, String> {
    let base = [("part", "snippet"), ("maxResults", "50")];
    let mut search = |more: &Params| ask(&[&base, more].concat());
    let found = if site == Site::YtMusic {
        // 10 es la categoría Música.
        videos(&search(&[("q", query), ("type", "video"), ("videoCategoryId", "10")])?)
    } else {
        let mixed = search(&[("q", query), ("type", "video,channel")])?;
        let own = match channel(&mixed, query) {
            Some(id) => {
                let order = ORDERS[roll(ORDERS.len())];
                videos(&search(&[("channelId", &id), ("type", "video"), ("order", order)])?)
            }
            None => Vec::new(),
        };
        if own.is_empty() { videos(&mixed) } else { own }
    };
    let at = roll(found.len().max(1));
    found.into_iter().nth(at).ok_or_else(|| format!("No encontré videos de «{query}» en {}.", site.name()))
}

fn items(v: &Value) -> impl Iterator<Item = &Value> {
    v["items"].as_array().into_iter().flatten()
}

fn videos(v: &Value) -> Vec<Video> {
    let video = |i: &Value| {
        let id = i["id"]["videoId"].as_str().filter(|id| is_id(id))?;
        let word = |k: &str| clean(i["snippet"][k].as_str().unwrap_or_default());
        Some(Video { id: id.into(), title: word("title"), channel: word("channelTitle") })
    };
    items(v).filter_map(video).collect()
}

/// El canal que se llama justo así, sin contar espacios, tildes ni mayúsculas.
fn channel(v: &Value, query: &str) -> Option<String> {
    let bare = |s: &str| crate::plain(s).split_whitespace().collect::<String>();
    let same = |i: &&Value| i["snippet"]["title"].as_str().is_some_and(|t| bare(&clean(t)) == bare(query));
    let id = |i: &Value| i["id"]["channelId"].as_str().filter(|id| is_id(id)).map(String::from);
    items(v).filter(same).find_map(id)
}

/// Acaba en una dirección que se abre: solo lo que usa YouTube.
fn is_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
}

/// La API manda los títulos con entidades HTML, y uno ajeno no debe poder dar órdenes a la terminal.
fn clean(s: &str) -> String {
    let s = s.replace("&quot;", "\"").replace("&#39;", "'").replace("&lt;", "<").replace("&gt;", ">");
    s.replace("&amp;", "&").chars().filter(|c| !c.is_control()).collect()
}

fn roll(n: usize) -> usize {
    let mut b = [0; 4];
    // Sin azar del sistema sale el primero: mejor un video que un error.
    let _ = getrandom::getrandom(&mut b);
    u32::from_le_bytes(b) as usize % n.max(1)
}

fn ask(key: &str, what: &str, params: &Params) -> Result<Value, String> {
    let tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .https_only(true)
        .max_redirects(0)
        .http_status_as_error(false);
    let agent = ureq::Agent::new_with_config(config.tls_config(tls).build());
    let mut request = agent.get(format!("https://www.googleapis.com/youtube/v3/{what}")).header("X-Goog-Api-Key", key);
    for (k, v) in params {
        request = request.query(k, v);
    }
    let mut r = request.call().map_err(|_| "No hay conexión con YouTube.")?;
    let status = r.status().as_u16();
    let body = r.body_mut().read_to_string().map_err(|_| ODD)?;
    let v = serde_json::from_str(&body).unwrap_or_default();
    if status == 200 && matches!(v, Value::Object(_)) { Ok(v) } else { Err(explain(&v).into()) }
}

fn explain(v: &Value) -> &'static str {
    let e = &v["error"];
    let list = |k: &str| e[k].as_array().into_iter().flatten().filter_map(|x| x["reason"].as_str()).collect::<Vec<_>>();
    let why = [list("errors"), list("details")].concat();
    let any = |known: &[&str]| why.iter().any(|w| known.contains(w));
    if any(&["API_KEY_INVALID", "keyInvalid", "keyExpired"]) {
        "YouTube no reconoce la clave. Revísala en Google Cloud y vuelve a ponerla en Ajustes o con: mst conectar youtube"
    } else if any(&["quotaExceeded", "dailyLimitExceeded", "rateLimitExceeded", "RATE_LIMIT_EXCEEDED"]) {
        "Tu clave gastó las búsquedas que YouTube permite por ahora. Prueba más tarde, o sin --r."
    } else if any(&["accessNotConfigured", "SERVICE_DISABLED"]) {
        "Falta activar «YouTube Data API v3» en el proyecto de tu clave, en Google Cloud."
    } else if e["code"] == 403 {
        "Tu clave no tiene permiso para usar YouTube Data API v3. Revisa sus restricciones en Google Cloud."
    } else {
        ODD
    }
}

mod vault {
    const SERVICE: &str = "ErvingMiranda.Maestro.YouTube";

    fn entry() -> keyring::Result<keyring::Entry> {
        let name = crate::routines::credential(std::env::var_os("MAESTRO_HOME"), "youtube", "clave");
        if cfg!(windows) {
            keyring::Entry::new_with_target(&format!("{SERVICE}/{name}"), SERVICE, &name)
        } else {
            keyring::Entry::new(SERVICE, &name)
        }
    }
    pub fn get() -> Result<Option<String>, String> {
        match entry().and_then(|e| e.get_password()) {
            Ok(k) => Ok(Some(k)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err("Tu sistema no dejó leer su almacén de credenciales.".into()),
        }
    }
    pub fn set(key: Option<&str>) -> Result<(), String> {
        let done = entry().and_then(|e| match key {
            Some(k) => e.set_password(k),
            None => e.delete_credential(),
        });
        match done {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err("Tu sistema no pudo cambiar la clave en su almacén de credenciales.".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn video(id: &str) -> Value {
        json!({"id": {"videoId": id}, "snippet": {"title": "T\u{1b}[2J &quot;uno&quot; &amp; dos", "channelTitle": "Ana"}})
    }
    fn canal(id: &str, title: &str) -> Value {
        json!({"id": {"channelId": id}, "snippet": {"title": title}})
    }
    fn get<'a>(p: &'a Params, k: &str) -> &'a str {
        p.iter().find(|x| x.0 == k).map_or("", |x| x.1)
    }

    #[test]
    fn con_el_nombre_de_un_canal_sale_un_video_suyo() {
        let mut asked = Vec::new();
        let ask = |p: &Params| {
            asked.push((get(p, "type").to_string(), get(p, "channelId").to_string()));
            Ok(if get(p, "channelId").is_empty() {
                json!({"items": [video("ajeno"), canal("UC-otro", "Gatos clips"), canal("UC-suyo", "Gátos")]})
            } else {
                json!({"items": [video("a"), video("b")]})
            })
        };
        let v = pick(Site::Youtube, "gatos", ask, |n| n - 1).unwrap();
        assert_eq!((v.id.as_str(), v.title.as_str(), v.channel.as_str()), ("b", "T[2J \"uno\" & dos", "Ana"));
        assert_eq!(asked, [("video,channel".into(), String::new()), ("video".into(), "UC-suyo".into())]);
    }

    #[test]
    fn sin_canal_o_con_uno_vacio_sale_de_lo_buscado() {
        for items in [json!([video("a")]), json!([canal("UC", "gatos"), video("a")])] {
            let ask = |p: &Params| Ok(if get(p, "channelId").is_empty() { json!({"items": items}) } else { json!({}) });
            assert_eq!(pick(Site::Youtube, "gatos", ask, |_| 0).unwrap().id, "a");
        }
        let ask = |p: &Params| {
            assert_eq!((get(p, "type"), get(p, "videoCategoryId")), ("video", "10"));
            Ok(json!({"items": [canal("UC", "las mañanitas"), video("a")]}))
        };
        assert_eq!(pick(Site::YtMusic, "las mañanitas", ask, |_| 0).unwrap().id, "a");
    }

    #[test]
    fn sin_videos_validos_lo_dice() {
        for items in [json!(null), json!([]), json!([video("a&list=x"), video("../x"), video("")])] {
            let e = pick(Site::Youtube, "nada", |_| Ok(json!({"items": items})), |_| 0).unwrap_err();
            assert!(e.contains("No encontré"), "{e}");
        }
        assert!((0..50).all(|_| roll(3) < 3) && roll(0) == 0);
    }

    #[test]
    fn cada_rechazo_dice_que_hacer() {
        // La forma real de una clave que no vale: el motivo está en `details`.
        let bad = json!({"error": {"code": 400, "errors": [{"reason": "badRequest"}], "details": [{"reason": "API_KEY_INVALID"}]}});
        assert!(explain(&bad).contains("no reconoce la clave"));
        let with = |r: &str| explain(&json!({"error": {"code": 403, "errors": [{"reason": r}]}}));
        assert!(with("quotaExceeded").contains("más tarde"));
        assert!(with("accessNotConfigured").contains("activar"));
        assert!(with("forbidden").contains("permiso"));
        assert_eq!(explain(&Value::Null), ODD);
        for k in ["", "con espacios", "tildé", &"a".repeat(201)] {
            assert!(connect(k).unwrap_err().contains("no parece"), "{k}");
        }
    }
}
