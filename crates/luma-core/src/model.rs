//! Tipos de dominio de Luma, independientes de cualquier servicio.

use serde::{Deserialize, Serialize};

/// Enlace con nombre a otra entidad del catálogo. Sin `id` es solo texto.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Link {
    pub name: String,
    pub id: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrackKind {
    #[default]
    Song,
    Video,
    Episode,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artists: Vec<Link>,
    pub album: Option<Link>,
    pub seconds: Option<u32>,
    pub artwork: Option<String>,
    #[serde(default)]
    pub kind: TrackKind,
    /// Marcada por su contenido explícito.
    #[serde(default)]
    pub explicit: bool,
}

impl Track {
    pub fn artist_line(&self) -> String {
        let names: Vec<&str> = self.artists.iter().map(|a| a.name.as_str()).collect();
        names.join(", ")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CardKind {
    Album,
    Playlist,
    Artist,
}

/// Entidad navegable: un álbum, una lista o un artista.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card {
    pub kind: CardKind,
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub artwork: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Item {
    Track(Track),
    Card(Card),
}

impl Item {
    pub fn id(&self) -> &str {
        match self {
            Self::Track(track) => &track.id,
            Self::Card(card) => &card.id,
        }
    }

    pub fn title(&self) -> &str {
        match self {
            Self::Track(track) => &track.title,
            Self::Card(card) => &card.title,
        }
    }

    pub fn artwork(&self) -> Option<&str> {
        match self {
            Self::Track(track) => track.artwork.as_deref(),
            Self::Card(card) => card.artwork.as_deref(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shelf {
    pub title: String,
    pub items: Vec<Item>,
    /// Lista con la estantería completa, si el catálogo solo da el principio.
    pub link: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Header {
    pub title: String,
    pub subtitle: String,
    pub artwork: Option<String>,
    pub artists: Vec<Link>,
}

/// Cualquier pantalla del catálogo: álbum, lista o artista.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    pub header: Option<Header>,
    pub shelves: Vec<Shelf>,
    /// Testigo para pedir más contenido, si lo hay.
    pub more: Option<String>,
}

impl Page {
    /// Las de la primera estantería que tenga: el disco, la lista o lo más
    /// escuchado del artista.
    pub fn songs(&self) -> Vec<Track> {
        let songs = |shelf: &Shelf| -> Vec<Track> {
            let items = shelf.items.iter();
            items
                .filter_map(|item| match item {
                    Item::Track(track) => Some(track.clone()),
                    Item::Card(_) => None,
                })
                .collect()
        };
        let mut shelves = self.shelves.iter().map(songs);
        shelves
            .find(|tracks| !tracks.is_empty())
            .unwrap_or_default()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filter {
    pub label: String,
    pub token: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchResults {
    pub top: Option<Item>,
    pub items: Vec<Item>,
    pub filters: Vec<Filter>,
}

/// Lo que el catálogo propone para un texto a medio escribir.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Suggestions {
    pub queries: Vec<String>,
    pub items: Vec<Item>,
}

/// `3:07`, o `1:02:03` a partir de una hora.
pub fn clock(seconds: u32) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Inversa de [`clock`]; `None` si el texto no es una duración.
pub fn parse_clock(text: &str) -> Option<u32> {
    let parts: Vec<&str> = text.trim().split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    parts.iter().try_fold(0u32, |total, part| {
        let digits = (1..=3).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_digit());
        let value: u32 = if digits {
            part.parse().ok()?
        } else {
            return None;
        };
        Some(total * 60 + value)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_round_trips() {
        for (text, secs) in [("0:07", 7), ("3:07", 187), ("1:02:03", 3723)] {
            assert_eq!(clock(secs), text);
            assert_eq!(parse_clock(text), Some(secs));
        }
        for text in ["", "AC:DC", "12", "8,1 M", ":", "1:2:3:4"] {
            assert_eq!(parse_clock(text), None, "{text}");
        }
    }
}
