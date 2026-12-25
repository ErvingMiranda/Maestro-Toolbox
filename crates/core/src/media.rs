//! Lo que está sonando en el equipo, según el propio sistema. Solo en Windows.

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Playing {
    pub title: String,
    pub artist: String,
}

/// Una carátula: su tipo y sus bytes.
pub type Cover = (String, Vec<u8>);

/// `None` si no suena nada o está en pausa.
pub fn playing() -> Option<Playing> {
    system::playing().ok().flatten()
}

pub fn cover() -> Option<Cover> {
    system::cover().ok().flatten().filter(|(kind, bytes)| kind.starts_with("image/") && !bytes.is_empty())
}

#[cfg(not(windows))]
mod system {
    pub fn playing() -> Result<Option<super::Playing>, ()> {
        Ok(None)
    }
    pub fn cover() -> Result<Option<super::Cover>, ()> {
        Ok(None)
    }
}

#[cfg(windows)]
mod system {
    use windows::{
        Media::Control::{
            GlobalSystemMediaTransportControlsSessionManager as Manager,
            GlobalSystemMediaTransportControlsSessionMediaProperties as Properties,
            GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
        },
        Storage::Streams::DataReader,
        core::Result,
    };

    /// Ninguna carátula razonable pasa de aquí.
    const MAX_COVER: u64 = 4 << 20;

    /// La sesión que Windows considera actual o, si está en pausa, cualquiera que suene.
    fn properties() -> Result<Option<Properties>> {
        let manager = Manager::RequestAsync()?.join()?;
        let mut all: Vec<_> = manager.GetCurrentSession().into_iter().collect();
        all.extend(manager.GetSessions()?);
        let sounds = |i: &_| {
            let i: &windows::Media::Control::GlobalSystemMediaTransportControlsSession = i;
            i.GetPlaybackInfo().and_then(|p| p.PlaybackStatus()).is_ok_and(|s| s == Status::Playing)
        };
        all.iter().find(|s| sounds(s)).map(|s| s.TryGetMediaPropertiesAsync()?.join()).transpose()
    }

    pub fn playing() -> Result<Option<super::Playing>> {
        let Some(p) = properties()? else { return Ok(None) };
        let title = p.Title()?.to_string_lossy();
        Ok((!title.is_empty())
            .then_some(super::Playing { title, artist: p.Artist().unwrap_or_default().to_string_lossy() }))
    }

    pub fn cover() -> Result<Option<super::Cover>> {
        let Some(p) = properties()? else { return Ok(None) };
        let stream = p.Thumbnail()?.OpenReadAsync()?.join()?;
        let size = stream.Size()?;
        if size > MAX_COVER {
            return Ok(None);
        }
        let reader = DataReader::CreateDataReader(&stream)?;
        let read = reader.LoadAsync(size as u32)?.join()?;
        let mut bytes = vec![0; read as usize];
        reader.ReadBytes(&mut bytes)?;
        Ok(Some((stream.ContentType()?.to_string_lossy(), bytes)))
    }
}
