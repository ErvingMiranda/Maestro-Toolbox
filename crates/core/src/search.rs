//! Buscar en Spotify, YouTube Music y YouTube. Maestro arma la dirección y la abre: sin cuentas ni claves.
//! Solo `--r` pregunta antes a YouTube, en `youtube`.

use crate::{apps, system, youtube};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Site {
    Spotify,
    YtMusic,
    Youtube,
}

impl Site {
    /// `verb` llega en minúsculas.
    pub fn parse(verb: &str) -> Option<Self> {
        Some(match verb {
            "spotify" => Self::Spotify,
            "ytmusic" => Self::YtMusic,
            "youtube" => Self::Youtube,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Spotify => "Spotify",
            Self::YtMusic => "YouTube Music",
            Self::Youtube => "YouTube",
        }
    }

    pub fn url(self, query: &str) -> String {
        let q = encode(query);
        match self {
            Self::Spotify => format!("https://open.spotify.com/search/{q}"),
            Self::YtMusic => format!("https://music.youtube.com/search?q={q}"),
            Self::Youtube => format!("https://www.youtube.com/results?search_query={q}"),
        }
    }
}

/// Spotify se abre en su aplicación si Maestro la encuentra instalada; lo demás, en el navegador.
pub fn open(site: Site, query: &str) -> Result<String, String> {
    if site == Site::Spotify && has_spotify() {
        system::open_spotify_search(&encode(query))?;
    } else {
        system::open_url(&site.url(query))?;
    }
    Ok(format!("Buscando «{query}» en {}", site.name()))
}

/// Elige un video y lo abre donde se pidió.
pub fn open_random(site: Site, query: &str) -> Result<String, String> {
    let v = youtube::random(site, query)?;
    let host = if site == Site::YtMusic { "music" } else { "www" };
    system::open_url(&format!("https://{host}.youtube.com/watch?v={}", v.id))?;
    Ok(format!("Abriendo «{}», de {}", v.title, v.channel))
}

fn has_spotify() -> bool {
    // La lista guardada puede ser de antes de instalarla o de quitarla.
    apps::AVAILABLE && apps::refresh().is_ok_and(|l| l.iter().any(|a| crate::plain(&a.name) == "spotify"))
}

fn encode(s: &str) -> String {
    s.bytes().fold(String::new(), |mut out, b| {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out += &format!("%{b:02X}");
        }
        out
    })
}

#[cfg(test)]
mod tests {
    use super::Site;
    use crate::{Thing, describe, detect, run};

    #[test]
    fn busca_en_cada_sitio() {
        let found = |s: &str| match detect(s) {
            Thing::Search(site, q) => site.url(&q),
            t => panic!("{s}: {t:?}"),
        };
        assert_eq!(found("spotify boleros"), "https://open.spotify.com/search/boleros");
        assert_eq!(
            found("ytMusic Las cuatro estaciones"),
            "https://music.youtube.com/search?q=Las%20cuatro%20estaciones"
        );
        assert_eq!(found("YouTube gatos"), "https://www.youtube.com/results?search_query=gatos");
        // Nada de lo escrito puede añadir parámetros ni cambiar de página.
        assert_eq!(found("spotify AC/DC"), "https://open.spotify.com/search/AC%2FDC");
        assert_eq!(
            found("youtube \"canción\" a&b=c#d"),
            "https://www.youtube.com/results?search_query=%22canci%C3%B3n%22%20a%26b%3Dc%23d"
        );
    }

    #[test]
    fn sin_nada_que_buscar_da_un_ejemplo() {
        for (s, example) in [
            ("spotify", "spotify las mañanitas"),
            ("ytmusic", "ytmusic las mañanitas"),
            ("youtube", "youtube gatos"),
            ("yotube", "youtube"),
        ] {
            assert_eq!(detect(s), Thing::Unknown(s.into(), Some(example)));
        }
        // Las frases que solo mencionan el sitio siguen siendo notas.
        assert!(matches!(detect("quiero oír las mañanitas en spotify"), Thing::Note(_)));
    }

    #[test]
    fn la_clave_no_se_convierte_en_nota_ni_se_repite() {
        for s in [
            "conectar youtube dato-inventado",
            "Conectar  YouTube\tdato-inventado",
            "desconectar youtube dato-inventado",
            "mst conectar youtube dato-inventado",
        ] {
            let t = detect(s);
            assert!(!matches!(t, Thing::Note(_)));
            assert!(!describe(&t).1.contains("dato-inventado"));
            assert!(!run(&t).unwrap_err().contains("dato-inventado"));
        }
    }

    #[test]
    fn con_r_se_elige_al_azar() {
        for s in ["youtube los gatos --r", "youtube --r los gatos", "YouTube los --R gatos"] {
            assert_eq!(detect(s), Thing::Random(Site::Youtube, "los gatos".into()), "{s}");
        }
        assert_eq!(detect("ytMusic --r las mañanitas"), Thing::Random(Site::YtMusic, "las mañanitas".into()));
        assert!(matches!(detect("youtube --r"), Thing::Unknown(_, Some("youtube gatos --r"))));
        assert!(matches!(detect("ytmusic --r"), Thing::Unknown(_, Some("ytmusic las mañanitas --r"))));
        assert!(matches!(detect("spotify --r"), Thing::Unknown(_, Some("spotify las mañanitas"))));
        // Spotify pediría cuenta y Premium: se dice antes y después de pulsar Enter.
        let t = detect("spotify las mañanitas --r");
        assert!(run(&t).unwrap_err().contains(&describe(&t).1));
        assert!(matches!(detect("youtube a--r"), Thing::Search(..)));
    }
}
