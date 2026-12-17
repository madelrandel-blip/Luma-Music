//! Que la música siga: completar la cola y recomendar según lo escuchado.

use crate::luma::{Content, Luma, Route};
use gpui::Context;
use luma_core::i18n::t;
use luma_core::{
    catalog::Catalog,
    local,
    mixes::{self, Taste},
    model::{Card, CardKind, Item, Link, Page, Shelf, Track},
    queue::Repeat,
};
use std::time::{Duration, Instant, UNIX_EPOCH};

const TRIES: u64 = 3;
/// Tras no encontrar nada, lo que se tarda en volver a buscar.
const REST: Duration = Duration::from_secs(30);
/// Estanterías «Porque escuchaste a…» y canciones de cada una.
const REASONS: usize = 4;
const REASON_SONGS: usize = 20;
/// Mezclas de las que sale «Para empezar».
const STARTERS: usize = 4;
/// Canciones propias en una estantería.
const MINE: usize = 20;
/// Artistas de los que se enseñan discos, y cuántos de cada uno.
const ARTISTS: usize = 5;
const RECORDS: usize = 4;
/// Discos recién salidos.
/// Lo que duran antes de rehacerlas con lo último escuchado.
const FRESH: Duration = Duration::from_secs(15 * 60);

/// Canciones de una tarjeta y el testigo de las que faltan, si es larga.
#[derive(Clone, Default)]
pub struct Songs {
    pub tracks: Vec<Track>,
    pub more: Option<String>,
}

impl Songs {
    pub fn of(page: &Page, kind: CardKind) -> Self {
        Self {
            tracks: page.songs(),
            // En lo demás lo que continúa es la página, no sus canciones.
            more: page.more.clone().filter(|_| kind == CardKind::Playlist),
        }
    }
}

impl From<Vec<Track>> for Songs {
    fn from(tracks: Vec<Track>) -> Self {
        Self { tracks, more: None }
    }
}

/// Estado de lo que se pide para que la cola no se acabe.
#[derive(Default)]
pub struct Flow {
    /// Cambia con cada cola nueva: lo pedido para otra ya no vale.
    turn: u64,
    /// Se está completando la lista que suena.
    filling: bool,
    seeking: bool,
    /// No quedaban canciones: en cuanto lleguen, suena la primera.
    waiting: bool,
    rest_until: Option<Instant>,
    /// De qué salió el inicio y cuándo, y si aún se está preguntando.
    from: Option<Vec<String>>,
    asking: bool,
    made: Option<Instant>,
}

impl Luma {
    /// Sustituye la cola; lo que se estuviera pidiendo para la otra no vale.
    pub fn new_queue(&mut self, tracks: Vec<Track>, start: usize) {
        self.flow.turn += 1;
        self.flow.filling = false;
        self.flow.seeking = false;
        self.flow.waiting = false;
        self.flow.rest_until = None;
        self.queue.replace(tracks, start);
    }

    /// Ya suena otra: no hay que esperar a ninguna.
    pub fn stop_waiting(&mut self) {
        self.flow.waiting = false;
    }

    /// Pasa a la siguiente o, si no quedan, espera a las parecidas.
    pub fn go_on(&mut self, natural: bool, cx: &mut Context<Self>) {
        if self.queue.advance(natural).is_some() {
            self.start(cx);
        } else if (self.settings.autoplay || self.flow.filling) && self.queue.current().is_some() {
            self.flow.waiting = true;
            if !self.flow.filling {
                self.add_similar(cx);
            }
        }
    }

    fn stop_wait_with(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.flow.waiting) && self.queue.advance(false).is_some() {
            self.start(cx);
        }
    }

    /// Pide parecidas cuando está a punto de acabarse la cola.
    pub fn keep_queue_full(&mut self, cx: &mut Context<Self>) {
        let resting = self.flow.rest_until.is_some_and(|at| Instant::now() < at);
        if self.settings.autoplay
            && self.queue.repeat() == Repeat::Off
            && self.queue.upcoming() <= 1
            && !self.flow.filling
            && !resting
        {
            self.add_similar(cx);
        }
    }

    /// Alarga la cola con canciones parecidas. Insiste si falla.
    pub fn add_similar(&mut self, cx: &mut Context<Self>) {
        if self.queue.current().is_none() || std::mem::replace(&mut self.flow.seeking, true) {
            return;
        }
        let (catalog, turn) = (self.catalog.clone(), self.flow.turn);
        // Se parte de lo último: que no sea algo suelto que añadió el usuario.
        let mut queued = self.queue.tracks().to_vec();
        let first = self.queue.position() + 1;
        queued[..first + self.queue.added()].rotate_right(self.queue.added());
        cx.spawn(async move |this, cx| {
            let mut found = Vec::new();
            for attempt in 1..=TRIES {
                let (catalog, queued) = (catalog.clone(), queued.clone());
                let work = cx
                    .background_executor()
                    .spawn(async move { catalog.keep_going(&queued) });
                match work.await {
                    Ok(tracks) => {
                        found = tracks;
                        break;
                    }
                    Err(error) => log::warn!("No se encontraron canciones parecidas: {error:#}"),
                }
                if attempt < TRIES {
                    let pause = Duration::from_secs(2 * attempt);
                    cx.background_executor().timer(pause).await;
                }
            }
            this.update(cx, |this, cx| {
                if this.flow.turn != turn {
                    return;
                }
                this.flow.seeking = false;
                if found.is_empty() {
                    this.flow.rest_until = Some(Instant::now() + REST);
                    if std::mem::take(&mut this.flow.waiting) {
                        this.notice(t("No se encontraron más canciones").into(), cx);
                    }
                    return;
                }
                this.queue.extend(found);
                this.queue_changed(cx);
                this.stop_wait_with(cx);
            })
        })
        .detach();
    }

    /// Completa la lista que acaba de empezar a sonar.
    pub fn fill_queue(&mut self, more: Option<String>, cx: &mut Context<Self>) {
        let Some(token) = more else { return };
        self.flow.filling = true;
        let (catalog, turn) = (self.catalog.clone(), self.flow.turn);
        let work = cx
            .background_executor()
            .spawn(async move { catalog.rest(&token) });
        cx.spawn(async move |this, cx| {
            let tracks = work.await;
            this.update(cx, |this, cx| {
                if this.flow.turn != turn {
                    return;
                }
                this.flow.filling = false;
                if !tracks.is_empty() {
                    this.queue.grow(tracks);
                    this.queue_changed(cx);
                }
                if this.flow.waiting {
                    this.flow.waiting = false;
                    this.go_on(false, cx);
                }
            })
        })
        .detach();
    }

    /// El testigo de lo que falta, si `tracks` es la lista abierta.
    pub fn rest_of_page(&self, tracks: &[Track]) -> Option<String> {
        let (Content::Page(page), Route::Card(card)) = (&self.content, &self.route) else {
            return None;
        };
        let songs = Songs::of(page, card.kind);
        let same = songs.tracks.len() == tracks.len()
            && songs.tracks.first().map(|track| &track.id) == tracks.first().map(|t| &t.id);
        songs.more.filter(|_| same)
    }

    // Recomendaciones del inicio

    fn taste(&self) -> Taste {
        let mut artists = self.listened.top_artists(6);
        for card in &self.library.saved {
            if card.kind == CardKind::Artist && artists.iter().all(|known| known.id != card.id) {
                artists.push(card.clone());
            }
        }
        for artist in &mut artists {
            if artist.artwork.is_none() {
                let mut saved = self.library.saved.iter();
                artist.artwork = saved
                    .find(|card| card.id == artist.id)
                    .and_then(|card| card.artwork.clone());
            }
        }
        // Las del equipo no tienen radio: no sirven para recomendar.
        let online = |tracks: Vec<Track>| -> Vec<Track> {
            tracks
                .into_iter()
                .filter(|t| !local::is_local(&t.id))
                .collect()
        };
        Taste {
            listened: online(self.listened.top_tracks(200)),
            favorites: online(self.library.favorites.clone()),
            recent: online(self.library.recent.clone()),
            artists,
            genres: self.library.genres.clone(),
        }
    }

    /// Rehace el inicio: al momento lo que ya se sabe y, en cuanto llega, lo
    /// que hay que preguntar.
    pub fn recommend(&mut self, cx: &mut Context<Self>) {
        let taste = self.taste();
        let day = UNIX_EPOCH.elapsed().map_or(0, |now| now.as_secs() / 86_400);
        let cards = taste.mixes(day).into_iter().map(Item::Card).collect();
        self.mixes = shelf(t("Hecho para ti"), cards, 1);
        let songs = |title, tracks: &[Track]| {
            let tracks = tracks.iter().take(MINE).cloned();
            shelf(title, tracks.map(Item::Track).collect(), 3)
        };
        self.mine = [
            songs(t("Escuchado hace poco"), &taste.recent),
            songs(t("Lo que más escuchas este mes"), &taste.listened),
            songs(t("Tus favoritas"), &taste.favorites),
        ]
        .into_iter()
        .flatten()
        .collect();

        let reasons = taste.reasons(REASONS);
        let artists: Vec<Card> = taste.artists.iter().take(ARTISTS).cloned().collect();
        let songs = reasons.iter().map(|reason| reason.1.id.clone());
        let from: Vec<String> = songs
            .chain(artists.iter().map(|artist| artist.id.clone()))
            .chain(taste.genres.iter().map(|genre| genre.id.clone()))
            .collect();
        // Lo primero que se escucha cambia el inicio sin esperar.
        let fresh = self.flow.made.is_some_and(|made| made.elapsed() < FRESH)
            && self.flow.from.as_ref().is_some_and(|from| !from.is_empty());
        let same = self.flow.from.as_ref() == Some(&from);
        if !self.because.is_empty() && (same || fresh) {
            return;
        }
        if same && self.flow.asking {
            return;
        }
        // Sin nada escuchado no hay de qué partir: el inicio invita a buscar.
        if from.is_empty() {
            self.because.clear();
            self.home_error = None;
            self.flow.from = Some(from);
            return cx.notify();
        }
        self.flow.from = Some(from.clone());
        self.flow.made = Some(Instant::now());
        self.flow.asking = true;
        self.home_error = None;
        let catalog = self.catalog.clone();
        let work = cx
            .background_executor()
            .spawn(async move { discover(&catalog, &taste, &reasons, &artists) });
        cx.spawn(async move |this, cx| {
            let shelves = work.await;
            this.update(cx, |this, cx| {
                if this.flow.from.as_ref() != Some(&from) {
                    return;
                }
                this.flow.asking = false;
                if shelves.is_empty() {
                    let text = t("No se pudieron cargar las recomendaciones.");
                    this.home_error = Some(text.into());
                } else {
                    this.because = shelves;
                }
                cx.notify();
            })
        })
        .detach();
        cx.notify();
    }
}

fn shelf(title: &str, items: Vec<Item>, least: usize) -> Option<Shelf> {
    (items.len() >= least).then(|| Shelf {
        title: title.into(),
        items,
        link: None,
    })
}

/// Pregunta a la vez todo lo que el inicio propone escuchar.
fn discover(
    catalog: &Catalog,
    taste: &Taste,
    reasons: &[(Link, Track)],
    artists: &[Card],
) -> Vec<Shelf> {
    std::thread::scope(|scope| {
        let radios: Vec<_> = reasons
            .iter()
            .map(|(artist, track)| (artist, scope.spawn(|| catalog.similar(&track.id))))
            .collect();
        let pages: Vec<_> = artists
            .iter()
            .map(|artist| scope.spawn(|| catalog.page(&artist.id)))
            .collect();
        // Quien aún no ha oído nada empieza por lo que dijo que le gusta.
        let starters: Vec<_> = taste
            .starters(STARTERS)
            .into_iter()
            .filter(|_| reasons.is_empty())
            .map(|card| scope.spawn(move || catalog.open(&card)))
            .collect();

        let mut shelves: Vec<Shelf> = radios
            .into_iter()
            .filter_map(|(artist, radio)| {
                let radio = answer(radio.join())?;
                taste.because(artist, radio, REASON_SONGS)
            })
            .collect();
        let starters: Vec<_> = starters
            .into_iter()
            .filter_map(|page| Some(answer(page.join())?.songs()))
            .collect();
        let songs = mixes::blend(starters, REASON_SONGS, 2).into_iter();
        shelves.extend(shelf(
            t("Para empezar"),
            songs.map(Item::Track).collect(),
            4,
        ));
        let pages: Vec<Page> = pages
            .into_iter()
            .filter_map(|page| answer(page.join()))
            .collect();
        let at = shelves.len().min(1);
        if let Some(records) = mixes::records(&pages, RECORDS) {
            shelves.insert(at, records);
        }
        shelves
    })
}

fn answer<T>(result: std::thread::Result<anyhow::Result<T>>) -> Option<T> {
    match result.expect("la petición no entra en pánico") {
        Ok(value) => Some(value),
        Err(error) => {
            log::warn!("Falta una recomendación: {error:#}");
            None
        }
    }
}
