//! Enlaces de YouTube y YouTube Music pegados por el usuario.

/// Lo que señala un enlace.
#[derive(Debug, PartialEq)]
pub enum Shared {
    /// Una canción o un vídeo, por su identificador.
    Song(String),
    /// Una lista, por su identificador sin el «VL» del catálogo.
    Playlist(String),
}

/// Entiende `watch?v=`, `youtu.be/`, `shorts/`, `playlist?list=` y las
/// direcciones de YouTube Music. Una lista manda sobre la canción, salvo las
/// mezclas automáticas («RD…»), que no se pueden abrir como lista.
pub fn read(text: &str) -> Option<Shared> {
    let text = text.trim();
    let rest = text
        .strip_prefix("https://")
        .or_else(|| text.strip_prefix("http://"))
        .unwrap_or(text);
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.trim_start_matches("www.").trim_start_matches("m.");
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    let param = |name: &str| {
        query
            .split(['&', '#'])
            .find_map(|pair| pair.strip_prefix(name)?.strip_prefix('='))
            .filter(|value| valid(value))
            .map(str::to_owned)
    };
    match host {
        "youtu.be" => {
            let id = path.split(['/', '#']).next().filter(|id| valid(id))?;
            return Some(Shared::Song(id.to_owned()));
        }
        "youtube.com" | "music.youtube.com" => {}
        _ => return None,
    }
    if let Some(list) = param("list").filter(|list| !list.starts_with("RD")) {
        return Some(Shared::Playlist(list));
    }
    if let Some(id) = param("v") {
        return Some(Shared::Song(id));
    }
    let id = path
        .strip_prefix("shorts/")
        .or_else(|| path.strip_prefix("live/"))?;
    let id = id.split(['/', '#']).next().filter(|id| valid(id))?;
    Some(Shared::Song(id.to_owned()))
}

fn valid(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[cfg(test)]
mod tests {
    use super::{Shared, read};

    #[test]
    fn reads_songs_and_playlists() {
        let song = Some(Shared::Song("dQw4w9WgXcQ".into()));
        assert_eq!(
            read("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=5"),
            song
        );
        assert_eq!(read("https://youtu.be/dQw4w9WgXcQ?si=abc"), song);
        assert_eq!(read("music.youtube.com/watch?v=dQw4w9WgXcQ"), song);
        assert_eq!(read("https://youtube.com/shorts/dQw4w9WgXcQ"), song);
        let list = Some(Shared::Playlist("PLx_1".into()));
        assert_eq!(read("https://music.youtube.com/playlist?list=PLx_1"), list);
        assert_eq!(
            read("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PLx_1"),
            list
        );
        assert_eq!(
            read("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=RDdQw4w9WgXcQ"),
            song
        );
        assert_eq!(read("https://example.com/watch?v=dQw4w9WgXcQ"), None);
        assert_eq!(read("hola"), None);
    }
}
