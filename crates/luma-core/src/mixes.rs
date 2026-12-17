//! Recomendaciones hechas en el equipo, a partir de lo que escucha el usuario.
//!
//! Aquí se elige de qué canciones partir; las parecidas a cada una las da el
//! catálogo. Las mezclas son tarjetas normales cuyo identificador lleva dentro
//! esas canciones, así que se abren, se reproducen y se guardan como una lista.

use crate::genres::{self, Genre};
use crate::i18n::{fill, t};
use crate::model::{Card, CardKind, Item, Link, Page, Shelf, Track, TrackKind};
use std::collections::{HashMap, HashSet};

const SONGS: &str = "luma:mix:";
const ARTIST: &str = "luma:artist:";
const GENRE: &str = "luma:genre:";
/// Canciones de las que parte una mezcla.
const SEEDS: usize = 3;
const ARTIST_MIXES: usize = 6;
/// Más de esto es una sesión o un disco entero, no una canción.
const LONGEST: u32 = 15 * 60;

/// De dónde parte una mezcla.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seeds {
    Songs(Vec<String>),
    /// Las más conocidas de un artista.
    Artist(String),
    /// Artistas que representan un género.
    Genre(&'static Genre),
}

/// Identificador de la mezcla de un género.
pub fn genre_id(key: &str) -> String {
    format!("{GENRE}{key}")
}

/// Lee el identificador de una mezcla; `None` si es de otra cosa.
pub fn seeds(id: &str) -> Option<Seeds> {
    if let Some(artist) = id.strip_prefix(ARTIST) {
        return Some(Seeds::Artist(artist.into()));
    }
    if let Some(key) = id.strip_prefix(GENRE) {
        return genres::genre(key).map(Seeds::Genre);
    }
    let songs = id.strip_prefix(SONGS)?.split(',').map(str::to_owned);
    Some(Seeds::Songs(songs.collect()))
}

/// La tarjeta de un género con el nombre en el idioma de la interfaz.
fn localized(card: &Card) -> Card {
    let mut card = card.clone();
    if let Some(Seeds::Genre(genre)) = seeds(&card.id) {
        card.title = fill("Mezcla de {}", &[&t(genre.name)]);
        card.subtitle = t("Uno de tus géneros favoritos").into();
    }
    card
}

/// Título sin lo que cambia entre versiones, y artista principal.
fn song_key(track: &Track) -> (String, String) {
    let artist = track.artists.first();
    let artist = artist.map_or(String::new(), |artist| artist.name.to_lowercase());
    let full = track.title.to_lowercase();
    let mut title = full.as_str();
    // Muchos vídeos se titulan «Artista - Canción».
    if let Some((before, after)) = title.split_once(" - ")
        && !artist.is_empty()
        && before.contains(&artist)
    {
        title = after;
    }
    for mark in ["(", "[", " - ", " ft.", " ft ", " feat.", " feat "] {
        if let Some((before, _)) = title.split_once(mark)
            && !before.trim().is_empty()
        {
            title = before;
        }
    }
    (title.trim().to_owned(), artist)
}

/// Quita lo que ya está en `known`, otras versiones de lo mismo, los
/// episodios y las grabaciones larguísimas.
pub fn varied(tracks: Vec<Track>, known: &[Track]) -> Vec<Track> {
    let mut ids: HashSet<String> = known.iter().map(|track| track.id.clone()).collect();
    let mut songs: HashSet<_> = known.iter().map(song_key).collect();
    tracks
        .into_iter()
        .filter(|track| {
            track.kind != TrackKind::Episode
                && track.seconds.is_none_or(|seconds| seconds <= LONGEST)
                && ids.insert(track.id.clone())
                && songs.insert(song_key(track))
        })
        .collect()
}

/// Alterna varias radios en una sola lista, sin abusar de ningún artista.
pub fn blend(radios: Vec<Vec<Track>>, limit: usize, per_artist: usize) -> Vec<Track> {
    let longest = radios.iter().map(Vec::len).max().unwrap_or(0);
    let mut mixed = Vec::new();
    for at in 0..longest {
        mixed.extend(radios.iter().filter_map(|radio| radio.get(at)).cloned());
    }
    let mut times: HashMap<String, usize> = HashMap::new();
    let mut songs = varied(mixed, &[]);
    songs.retain(|track| {
        let Some(artist) = track.artists.first() else {
            return true;
        };
        let times = times.entry(artist.name.to_lowercase()).or_default();
        *times += 1;
        *times <= per_artist
    });
    songs.truncate(limit);
    songs
}

/// Lo que se sabe del gusto del usuario, de más a menos significativo.
#[derive(Default)]
pub struct Taste {
    pub listened: Vec<Track>,
    pub favorites: Vec<Track>,
    pub recent: Vec<Track>,
    /// Artistas: primero los más escuchados, luego los que sigue.
    pub artists: Vec<Card>,
    /// Mezclas de sus géneros favoritos.
    pub genres: Vec<Card>,
}

impl Taste {
    fn songs(&self) -> impl Iterator<Item = &Track> {
        self.listened
            .iter()
            .chain(&self.favorites)
            .chain(&self.recent)
            .filter(|track| track.kind != TrackKind::Episode)
    }

    pub fn knows(&self, id: &str) -> bool {
        self.songs().any(|track| track.id == id)
    }

    /// Mezclas para el inicio. `day` hace que cambien de un día a otro.
    pub fn mixes(&self, day: u64) -> Vec<Card> {
        let mut cards = Vec::new();
        // Tres de las que más suenan, de artistas distintos.
        let top = distinct(self.songs(), 4 * SEEDS);
        if let Some(card) = mix(t("Tu mezcla"), t("Lo que más suena y parecidas"), &top, day) {
            cards.push(card);
        }
        let liked = distinct(self.favorites.iter(), usize::MAX);
        if let Some(card) = mix(
            t("Mezcla de favoritas"),
            t("A partir de tus favoritas"),
            &liked,
            day,
        ) {
            cards.push(card);
        }
        let artists = self.artists.iter().take(ARTIST_MIXES).map(|artist| Card {
            kind: CardKind::Playlist,
            id: format!("{ARTIST}{}", artist.id),
            title: fill("Mezcla de {}", &[&artist.title]),
            subtitle: fill("{} y artistas parecidos", &[&artist.title]),
            artwork: artist.artwork.clone().or_else(|| {
                let mut songs = self.songs();
                songs
                    .find(|track| is_by(track, &artist.id))
                    .and_then(|track| track.artwork.clone())
            }),
        });
        cards.extend(artists);
        cards.extend(self.genres.iter().map(localized));
        cards
    }

    /// Mezclas de géneros y artistas, alternadas.
    pub fn starters(&self, limit: usize) -> Vec<Card> {
        let mut artists = self.artists.iter().map(|artist| Card {
            id: format!("{ARTIST}{}", artist.id),
            kind: CardKind::Playlist,
            ..artist.clone()
        });
        let mut genres = self.genres.iter().map(localized);
        let mut cards = Vec::new();
        while cards.len() < limit {
            let pair = [genres.next(), artists.next()];
            if pair.iter().all(Option::is_none) {
                break;
            }
            cards.extend(pair.into_iter().flatten());
        }
        cards.truncate(limit);
        cards
    }

    /// Artistas de lo último escuchado y la canción de la que partir.
    pub fn reasons(&self, limit: usize) -> Vec<(Link, Track)> {
        let recent = self.recent.iter().chain(&self.listened);
        let songs = distinct(
            recent.filter(|track| track.kind != TrackKind::Episode),
            limit,
        );
        songs
            .into_iter()
            .filter_map(|track| Some((track.artists.first()?.clone(), track.clone())))
            .collect()
    }

    /// Estantería con lo parecido a una canción que aún no ha escuchado.
    pub fn because(&self, artist: &Link, radio: Vec<Track>, limit: usize) -> Option<Shelf> {
        let known: Vec<Track> = self.songs().cloned().collect();
        let mut songs = varied(radio, &known);
        songs.retain(|track| {
            let mut artists = track.artists.iter();
            artists.all(|other| other.name != artist.name)
        });
        let songs = blend(vec![songs], limit, 2);
        (songs.len() >= 4).then(|| Shelf {
            title: fill("Porque escuchaste a {}", &[&artist.name]),
            items: songs.into_iter().map(Item::Track).collect(),
            link: None,
        })
    }
}

/// Discos de varios artistas en una sola estantería, alternándolos.
pub fn records(pages: &[Page], each: usize) -> Option<Shelf> {
    let albums: Vec<Vec<&Card>> = pages
        .iter()
        .map(|page| {
            let items = page.shelves.iter().flat_map(|shelf| &shelf.items);
            let cards = items.filter_map(|item| match item {
                Item::Card(card) if card.kind == CardKind::Album => Some(card),
                _ => None,
            });
            cards.take(each).collect()
        })
        .collect();
    let mut items: Vec<Item> = Vec::new();
    for card in (0..each).flat_map(|at| albums.iter().filter_map(move |of| of.get(at))) {
        if items.iter().all(|known| known.id() != card.id) {
            items.push(Item::Card((*card).clone()));
        }
    }
    (items.len() >= 4).then(|| Shelf {
        title: t("Discos de tus artistas").into(),
        items,
        link: None,
    })
}

fn is_by(track: &Track, artist: &str) -> bool {
    let mut artists = track.artists.iter();
    artists.any(|link| link.id.as_deref() == Some(artist))
}

/// Una canción por artista, en el mismo orden.
fn distinct<'a>(tracks: impl Iterator<Item = &'a Track>, limit: usize) -> Vec<&'a Track> {
    let mut seen = HashSet::new();
    tracks
        .filter(|track| {
            let artist = track.artists.first();
            artist.is_some_and(|artist| seen.insert(artist.name.as_str()))
        })
        .take(limit)
        .collect()
}

fn mix(title: &str, subtitle: &str, from: &[&Track], day: u64) -> Option<Card> {
    let first = from.first()?;
    let groups = from.len().div_ceil(SEEDS);
    let chosen: Vec<&&Track> = from
        .iter()
        .skip(day as usize % groups * SEEDS)
        .take(SEEDS)
        .collect();
    let ids: Vec<&str> = chosen.iter().map(|track| track.id.as_str()).collect();
    Some(Card {
        kind: CardKind::Playlist,
        id: format!("{SONGS}{}", ids.join(",")),
        title: title.into(),
        subtitle: subtitle.into(),
        artwork: chosen.first().unwrap_or(&first).artwork.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: &str, title: &str, artist: &str) -> Track {
        Track {
            id: id.into(),
            title: title.into(),
            artists: vec![Link {
                name: artist.into(),
                id: Some(artist.into()),
            }],
            ..Track::default()
        }
    }

    #[test]
    fn versions_of_a_song_count_once() {
        let found = vec![
            song("1", "Save Your Tears", "The Weeknd"),
            song("2", "Save Your Tears (Live)", "The Weeknd"),
            song("3", "The Weeknd - Save Your Tears [Official]", "The Weeknd"),
            song("4", "The Weeknd - Blinding Lights", "The Weeknd"),
            song("5", "Save Your Tears", "Otra banda"),
            song("6", "(Intro)", "The Weeknd"),
            song("7", "Yellow - Remaster", "Coldplay"),
        ];
        let known = [song("k", "Yellow", "Coldplay")];
        let ids: Vec<_> = varied(found, &known).into_iter().map(|t| t.id).collect();
        assert_eq!(ids, ["1", "4", "5", "6"]);
    }

    #[test]
    fn radios_alternate_without_abusing_an_artist() {
        let radio = |name: &str| -> Vec<Track> {
            (0..5)
                .map(|n| song(&format!("{name}{n}"), &format!("{name}{n}"), name))
                .collect()
        };
        let mixed = blend(vec![radio("a"), radio("b")], 10, 2);
        let ids: Vec<_> = mixed.into_iter().map(|t| t.id).collect();
        assert_eq!(ids, ["a0", "b0", "a1", "b1"]);
    }

    #[test]
    fn favorite_genres_are_mixes_and_a_place_to_start() {
        let taste = Taste {
            genres: vec![Card {
                kind: CardKind::Playlist,
                id: genre_id("salsa"),
                title: "Mezcla de Salsa".into(),
                subtitle: String::new(),
                artwork: None,
            }],
            ..Taste::default()
        };
        assert_eq!(taste.starters(4).len(), 1);
        let card = &taste.mixes(0)[0];
        assert!(matches!(seeds(&card.id), Some(Seeds::Genre(genre)) if genre.name == "Salsa"));
        assert_eq!(seeds(&genre_id("nada")), None);
    }

    #[test]
    fn mixes_carry_their_seeds() {
        let taste = Taste {
            listened: vec![song("1", "Uno", "a"), song("2", "Dos", "a")],
            favorites: vec![song("3", "Tres", "b")],
            recent: Vec::new(),
            artists: vec![Card {
                kind: CardKind::Artist,
                id: "UCa".into(),
                title: "a".into(),
                subtitle: String::new(),
                artwork: None,
            }],
            genres: Vec::new(),
        };
        let found: Vec<_> = taste.mixes(0).iter().filter_map(|c| seeds(&c.id)).collect();
        assert_eq!(
            found,
            [
                Seeds::Songs(vec!["1".into(), "3".into()]),
                Seeds::Songs(vec!["3".into()]),
                Seeds::Artist("UCa".into()),
            ]
        );
        assert_eq!(seeds("VLPL123"), None);
        // Nunca se queda sin canciones, sea el día que sea.
        for day in 0..9 {
            let card = &taste.mixes(day)[0];
            assert!(matches!(seeds(&card.id), Some(Seeds::Songs(ids)) if !ids[0].is_empty()));
        }
    }
}
