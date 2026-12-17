//! Cliente del catálogo público de YouTube Music.
//!
//! Escrito para Luma a partir de las respuestas del servicio. En vez de
//! reflejar todo el árbol de la respuesta en tipos, `read` busca solo las
//! piezas que la app muestra, así que tolera cambios en la estructura.

mod read;

use crate::{
    genres::Genre,
    mixes::{self, Seeds},
    model::{Card, CardKind, Header, Item, Link, Page, SearchResults, Shelf, Suggestions, Track},
};
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::{
    sync::Mutex,
    time::{Duration, UNIX_EPOCH},
};

const ENDPOINT: &str = "https://music.youtube.com/youtubei/v1";
const ORIGIN: &str = "https://music.youtube.com";
/// Filtro de una búsqueda para que solo devuelva artistas.
const ONLY_ARTISTS: &str = "EgWKAQIgAWoKEAkQBRAKEAMQBA%3D%3D";
/// Artistas de los que parte la mezcla de un género.
const GENRE_SEEDS: usize = 3;
/// Canciones de una mezcla.
const MIX_SIZE: usize = 60;
/// Partes de cien canciones que se piden como mucho de una lista.
const MAX_PARTS: usize = 50;
/// Con menos parecidas que estas se buscan otras.
const ENOUGH: usize = 10;
const CLIENT_NAME: &str = "WEB_REMIX";
const CLIENT_VERSION: &str = "1.20261207.01.00";
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) \
    AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36";

pub struct Catalog {
    http: ureq::Agent,
    language: String,
    country: String,
    /// Identificador anónimo que asigna el servicio en la primera respuesta.
    visitor: Mutex<Option<String>>,
}

impl Catalog {
    pub fn new(language: &str, country: &str) -> Self {
        Self {
            http: agent(),
            language: language.into(),
            country: country.into(),
            visitor: Mutex::new(None),
        }
    }

    /// Página de un álbum, lista o artista según su identificador.
    pub fn page(&self, id: &str) -> Result<Page> {
        let page = read::page(&self.call("browse", json!({ "browseId": id }))?);
        if page.header.is_none() && page.shelves.is_empty() {
            bail!("La página no tiene contenido que Luma pueda mostrar");
        }
        Ok(page)
    }

    /// Página a la que lleva una tarjeta. En las de un disco cada canción
    /// enlaza con él, que el catálogo da por sabido.
    pub fn open(&self, card: &Card) -> Result<Page> {
        if let Some(seeds) = mixes::seeds(&card.id) {
            return self.mix(card, seeds);
        }
        let mut page = self.page(&card.id)?;
        if card.kind == CardKind::Album {
            let title = page.header.as_ref().map_or(&card.title, |h| &h.title);
            let album = Link {
                name: title.clone(),
                id: Some(card.id.clone()),
            };
            for item in page.shelves.iter_mut().flat_map(|shelf| &mut shelf.items) {
                if let Item::Track(track) = item {
                    track.album.get_or_insert_with(|| album.clone());
                }
            }
        }
        Ok(page)
    }

    /// Página de una mezcla hecha por Luma.
    fn mix(&self, card: &Card, seeds: Seeds) -> Result<Page> {
        let (ids, per_artist) = match seeds {
            Seeds::Songs(ids) => (ids, 4),
            Seeds::Genre(genre) => (self.genre_songs(genre), 4),
            Seeds::Artist(id) => {
                let songs = self.page(&id)?.songs().into_iter().take(3);
                (songs.map(|track| track.id).collect(), 8)
            }
        };
        let mut radios = Vec::new();
        let mut failure = None;
        for found in self.similar_to_each(&ids) {
            match found {
                Ok(tracks) => radios.push(tracks),
                Err(error) => failure = Some(error),
            }
        }
        // Con una que haya respondido ya hay mezcla.
        if let Some(error) = failure.filter(|_| radios.is_empty()) {
            return Err(error);
        }
        let tracks = mixes::blend(radios, MIX_SIZE, per_artist);
        if tracks.is_empty() {
            bail!("No se encontraron canciones para esta mezcla");
        }
        Ok(Page {
            header: Some(Header {
                title: card.title.clone(),
                subtitle: format!("{} • {} canciones", card.subtitle, tracks.len()),
                artwork: card.artwork.clone(),
                artists: Vec::new(),
            }),
            shelves: vec![Shelf {
                items: tracks.into_iter().map(Item::Track).collect(),
                ..Shelf::default()
            }],
            ..Page::default()
        })
    }

    /// La canción más conocida de varios artistas del género, distintos cada vez.
    fn genre_songs(&self, genre: &Genre) -> Vec<String> {
        let now = UNIX_EPOCH.elapsed().map_or(0, |now| now.as_secs() as usize);
        let names = (0..GENRE_SEEDS).map(|at| genre.artists[(now + at * 3) % genre.artists.len()]);
        std::thread::scope(|scope| {
            let asked: Vec<_> = names
                .map(|name| {
                    scope.spawn(move || -> Result<Option<String>> {
                        let Some(artist) = self.find_artists(name)?.into_iter().next() else {
                            return Ok(None);
                        };
                        let songs = self.page(&artist.id)?.songs();
                        Ok(songs.into_iter().next().map(|track| track.id))
                    })
                })
                .collect();
            let answers = asked
                .into_iter()
                .map(|asked| asked.join().expect("la petición no entra en pánico"));
            answers
                .filter_map(|answer| {
                    answer.unwrap_or_else(|error| {
                        log::warn!("Falta un artista de {}: {error:#}", genre.name);
                        None
                    })
                })
                .collect()
        })
    }

    /// Artistas que se llaman así o parecido.
    pub fn find_artists(&self, name: &str) -> Result<Vec<Card>> {
        let found = self.search(name, Some(ONLY_ARTISTS))?;
        Ok(artists_of(found.top.into_iter().chain(found.items)))
    }

    /// Los que suelen gustar a quien escucha a un artista.
    pub fn related_artists(&self, id: &str) -> Result<Vec<Card>> {
        let shelves = self.page(id)?.shelves.into_iter();
        let mut artists = artists_of(shelves.flat_map(|shelf| shelf.items));
        artists.retain(|artist| artist.id != id);
        Ok(artists)
    }

    /// Las parecidas a cada canción, pedidas a la vez.
    fn similar_to_each(&self, ids: &[String]) -> Vec<Result<Vec<Track>>> {
        std::thread::scope(|scope| {
            let asked: Vec<_> = ids
                .iter()
                .map(|id| scope.spawn(move || self.similar(id)))
                .collect();
            asked
                .into_iter()
                .map(|asked| asked.join().expect("la petición no entra en pánico"))
                .collect()
        })
    }

    /// Lo que falta de una lista larga, siguiendo sus testigos hasta el
    /// final. Si algo falla, lo que se haya conseguido.
    pub fn rest(&self, token: &str) -> Vec<Track> {
        let (mut tracks, mut next) = (Vec::new(), Some(token.to_owned()));
        for _ in 0..MAX_PARTS {
            let Some(token) = next.take() else { break };
            match self.more(&token) {
                Ok(page) => {
                    let songs = page.songs();
                    if !songs.is_empty() {
                        next = page.more;
                    }
                    tracks.extend(songs);
                }
                Err(error) => log::warn!("La lista ha quedado incompleta: {error:#}"),
            }
        }
        tracks
    }

    /// Canciones para seguir cuando se acabe la cola: parecidas a la última
    /// y, si casi todas están ya, a otras de la cola. Distintas de `queued`.
    pub fn keep_going(&self, queued: &[Track]) -> Result<Vec<Track>> {
        let mut found: Vec<Track> = Vec::new();
        let mut failure = None;
        let seeds = queued.iter().rev().step_by(7).take(3);
        for seed in seeds {
            match self.similar(&seed.id) {
                Ok(tracks) => {
                    let mut known = queued.to_vec();
                    known.extend(found.iter().cloned());
                    found.extend(mixes::varied(tracks, &known));
                }
                Err(error) => failure = Some(error),
            }
            if found.len() >= ENOUGH {
                break;
            }
        }
        match failure {
            Some(error) if found.is_empty() => Err(error),
            _ => Ok(found),
        }
    }

    /// Continúa una página con el testigo [`Page::more`].
    pub fn more(&self, token: &str) -> Result<Page> {
        Ok(read::page(
            &self.call("browse", json!({ "continuation": token }))?,
        ))
    }

    pub fn search(&self, query: &str, filter: Option<&str>) -> Result<SearchResults> {
        let mut body = json!({ "query": query });
        if let Some(filter) = filter {
            body["params"] = filter.into();
        }
        Ok(read::search(&self.call("search", body)?))
    }

    /// Búsquedas y resultados que empiezan como lo escrito.
    pub fn suggest(&self, typed: &str) -> Result<Suggestions> {
        let body = json!({ "input": typed });
        let answer = self.call("music/get_search_suggestions", body)?;
        Ok(read::suggestions(&answer))
    }

    /// Canciones parecidas a una, para seguir cuando se acaba la cola.
    pub fn similar(&self, id: &str) -> Result<Vec<Track>> {
        let body = json!({ "videoId": id, "playlistId": format!("RDAMVM{id}") });
        Ok(read::radio(&self.call("next", body)?))
    }

    fn call(&self, method: &str, mut body: Value) -> Result<Value> {
        let mut client = json!({
            "clientName": CLIENT_NAME,
            "clientVersion": CLIENT_VERSION,
            "hl": self.language,
            "gl": self.country,
        });
        if let Some(visitor) = self.visitor.lock().unwrap().as_deref() {
            client["visitorData"] = visitor.into();
        }
        body["context"] = json!({ "client": client });

        let mut response = self
            .http
            .post(format!("{ENDPOINT}/{method}?prettyPrint=false"))
            .header("origin", ORIGIN)
            .send_json(&body)
            .context("No se pudo conectar con YouTube Music")?;
        let value: Value = response
            .body_mut()
            .read_json()
            .context("YouTube Music devolvió una respuesta inesperada")?;

        if let Some(visitor) = value["responseContext"]["visitorData"].as_str() {
            self.visitor
                .lock()
                .unwrap()
                .get_or_insert_with(|| visitor.to_owned());
        }
        Ok(value)
    }
}

fn artists_of(items: impl Iterator<Item = Item>) -> Vec<Card> {
    items
        .filter_map(|item| match item {
            Item::Card(card) if card.kind == CardKind::Artist => Some(card),
            _ => None,
        })
        .collect()
}

/// Cliente HTTP con los tiempos de espera que usa todo Luma.
pub fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .user_agent(USER_AGENT)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(20)))
        .build()
        .into()
}
