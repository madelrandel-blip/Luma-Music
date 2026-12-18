//! Estado de la aplicación y ventana principal.

use crate::{
    assets::Icon,
    context::{ContextMenu, Sleep},
    crop::Crop,
    field::{Above, Below, Submitted, TextField},
    flow::{Flow, Songs},
    hover::Lit,
    library::Shown,
    mini::MiniWindow,
    playing::SIDE_WIDTH,
    playlists::{Adding, ListDraft},
    profile::Draft,
    results::Featured,
    system::{self, Startup},
    theme::{self, px},
    welcome::Welcome,
    wheel::Wheel,
    widgets::{SliderTrack, glow, icon_button, keycap, scanlines, tinted_button},
};
use gpui::{
    Animation, AnimationExt, AnyWindowHandle, App, Context, Div, Entity, FocusHandle, Focusable,
    GpuSpecs, KeyBinding, MouseButton, MouseMoveEvent, Pixels, Point, ScrollHandle, SharedString,
    UniformListScrollHandle, Window, WindowControlArea, actions, div, ease_out_quint, point,
    prelude::*,
};
use luma_core::i18n::{fill, t};
use luma_core::{
    audio::{MAX_GAIN, Output, Phase, Player, Status, outputs},
    catalog::Catalog,
    history::{self, History},
    lyrics::{self, Line},
    model::{Card, CardKind, Filter, Header, Item, Page, SearchResults, Shelf, Suggestions, Track},
    queue::Queue,
    store::{Library, Paths, Settings},
};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, VecDeque},
    sync::Arc,
    time::{Duration, Instant},
};

pub const SETTINGS: &str = "settings.json";
const LIBRARY: &str = "library.json";
const SESSION: &str = "session.json";
const HISTORY: &str = "history.json";
/// Volumen al quitar el silencio si estaba a cero.
const UNMUTED: f32 = 0.5;
/// Fundido más largo que se puede elegir, en segundos.
pub const MAX_CROSSFADE: u8 = 12;
const MAX_SKIPPED: u8 = 3;
const REFRESH: Duration = Duration::from_millis(200);
/// La siguiente se prepara cuando ya parece que esta se va a escuchar.
const PREPARE_AFTER: Duration = Duration::from_secs(4);

actions!(
    luma,
    [
        TogglePlay,
        NextTrack,
        PreviousTrack,
        FocusSearch,
        GoBack,
        Dismiss,
        ZoomIn,
        ZoomOut,
        ZoomReset
    ]
);

pub fn key_bindings() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("space", TogglePlay, Some("Luma && !TextField")),
        KeyBinding::new(shortcut!("right"), NextTrack, Some("Luma && !TextField")),
        KeyBinding::new(shortcut!("left"), PreviousTrack, Some("Luma && !TextField")),
        KeyBinding::new(shortcut!("f"), FocusSearch, Some("Luma")),
        KeyBinding::new(shortcut!("l"), FocusSearch, Some("Luma")),
        KeyBinding::new(shortcut!("k"), FocusSearch, Some("Luma")),
        KeyBinding::new("alt-left", GoBack, Some("Luma")),
        KeyBinding::new("escape", Dismiss, Some("Luma")),
        // El signo + está en teclas distintas según el teclado.
        KeyBinding::new(shortcut!("+"), ZoomIn, Some("Luma")),
        KeyBinding::new(shortcut!("="), ZoomIn, Some("Luma")),
        KeyBinding::new(shortcut!("-"), ZoomOut, Some("Luma")),
        KeyBinding::new(shortcut!("0"), ZoomReset, Some("Luma")),
    ]
}

#[derive(Clone, PartialEq)]
pub enum Route {
    Home,
    Library,
    Favorites,
    /// Lista propia, por su identificador.
    Playlist(u64),
    Profile,
    Settings,
    Help,
    /// Novedades y listas de éxitos del catálogo.
    Explore,
    /// Una estantería entera, abierta con «Mostrar todo».
    Shelf(Shelf),
    Search {
        query: String,
        filter: Option<String>,
    },
    Card(Card),
}

pub enum Content {
    /// El inicio y la biblioteca se dibujan del estado general.
    Home,
    Library,
    Favorites,
    Playlist(u64),
    Profile,
    Settings,
    Help,
    Loading,
    Failed(String),
    Page(Page),
    Search(SearchResults),
}

/// Qué muestra el panel derecho.
#[derive(Clone, Copy, PartialEq)]
pub enum Side {
    Playing,
    Queue,
    Friends,
}

pub enum Lyrics {
    Loading,
    Missing,
    Found(Vec<Line>),
}

#[derive(Clone, Copy, PartialEq)]
pub enum Slider {
    Progress,
    Volume,
    /// Banda del ecualizador.
    Band(usize),
    /// Segundos de fundido entre canciones.
    Crossfade,
    /// Barra de desplazamiento de la página.
    Page,
    /// Cuánto se acerca la imagen al recortarla.
    CropZoom,
}

pub struct Luma {
    pub focus: FocusHandle,
    pub paths: Paths,
    pub settings: Settings,
    pub library: Library,
    pub queue: Queue,
    pub player: Player,
    pub status: Status,
    /// Sesiones ya atendidas, para actuar una sola vez por canción.
    finished: u64,
    prepared: u64,
    /// Canciones seguidas que no se pudieron oír.
    skipped: u8,
    /// Última canción que se volvió a intentar.
    retried: Option<String>,
    pub catalog: Arc<Catalog>,
    pub route: Route,
    pub history: Vec<Route>,
    /// Rutas de las que se volvió, para avanzar otra vez.
    pub future: Vec<Route>,
    pub content: Content,
    /// Cambia con cada navegación; descarta respuestas que llegan tarde.
    pub visit: usize,
    pub loading_more: bool,
    /// Por qué falta parte del inicio.
    pub home_error: Option<String>,
    /// Desplazamiento de cada estantería de la página.
    pub carousels: RefCell<HashMap<usize, ScrollHandle>>,
    /// Por dónde van los filtros de una búsqueda.
    pub filters_place: ScrollHandle,
    pub side: Side,
    pub lyrics: Lyrics,
    pub lyrics_scroll: ScrollHandle,
    /// La muestra del panel derecho, que se mueve igual.
    pub preview_scroll: ScrollHandle,
    pub preview_follow: bool,
    pub lyrics_open: bool,
    /// La letra todavía se está desplazando hacia la línea actual.
    pub lyrics_follow: bool,
    pub queue_recent: bool,
    pub library_shown: Shown,
    /// Se plegó o desplegó alguna vez: antes de eso no hay nada que animar.
    pub library_moved: bool,
    pub pill_hover: bool,
    /// Interruptor recién pulsado.
    pub flipped: Option<&'static str>,
    pub open_select: Option<&'static str>,
    pub audio_bytes: u64,
    /// Salidas de audio conectadas al abrir la configuración.
    pub outputs: Option<Vec<Output>>,
    pub equalizer: SliderTrack,
    pub crossfade: SliderTrack,
    /// El panel central tiene poco sitio.
    pub narrow: bool,
    pub lyrics_line: Option<usize>,
    pub menu_open: bool,
    /// Sin guardar lo que se escucha; dura hasta cerrar la aplicación.
    pub private: bool,
    pub confirm_clear: bool,
    /// Canción cuyo enlace se acaba de copiar.
    pub copied: Option<String>,
    pub name_field: Entity<TextField>,
    /// Menú del botón derecho.
    pub context: Option<ContextMenu>,
    pub sleep: Option<Sleep>,
    /// De qué disco, lista o artista salió la cola.
    pub source: Option<String>,
    /// Tarjeta cuyas canciones se están pidiendo para reproducirlas.
    pub fetching: Option<String>,
    /// Lo que hay bajo el ratón, para animar su entrada y su salida.
    pub pointed_card: Option<SharedString>,
    /// Canción o tarjeta señalada, que quizá se vaya a reproducir.
    pub aimed: Option<String>,
    /// Canciones de las últimas tarjetas señaladas.
    pub foreseen: VecDeque<(String, Songs)>,
    pub flow: Flow,
    /// Mezclas hechas para el usuario y lo parecido a lo último que oyó.
    pub mixes: Option<Shelf>,
    pub because: Vec<Shelf>,
    /// Lo que más suena, lo reciente y las favoritas.
    pub mine: Vec<Shelf>,
    pub pointed_shelf: Option<usize>,
    pub pointed_slider: Option<(Slider, f32)>,
    pub pointed_bar: bool,
    pub page_bar: SliderTrack,
    /// Posición de la página, cuándo cambió y si hace poco de eso.
    pub scrolled: Cell<(f32, Instant, bool)>,
    /// Desplegable del campo de búsqueda: si se ve, lo escrito, las últimas
    /// sugerencias con su texto y la fila marcada.
    pub search_open: bool,
    pub typed: String,
    pub suggestions: (String, Suggestions),
    pub found_pick: Option<usize>,
    pub found_scroll: ScrollHandle,
    pub listened: History,
    /// Reproducción ya anotada como escuchada.
    heard: u64,
    /// Lo más escuchado, calculado al abrir el perfil.
    pub top_artists: Vec<Card>,
    pub top_tracks: Vec<Track>,
    /// Se están cambiando el nombre y la foto.
    pub editing_profile: bool,
    /// Fotos elegidas en el editor que aún no se han guardado.
    pub draft: Draft,
    /// Imagen que se está encuadrando.
    pub crop: Option<Crop>,
    pub crop_zoom: SliderTrack,
    /// Preguntas de la primera vez, mientras están a la vista.
    pub welcome: Option<Welcome>,
    /// Ancho de la página, sin sus márgenes.
    pub page_width: f32,
    /// Última búsqueda y los filtros que admite.
    pub filters: (String, Vec<Filter>),
    pub featured: Featured,
    /// Populares del artista, completas, y si se enseñan.
    pub popular: Option<Vec<Track>>,
    pub popular_open: bool,
    /// Parte elegida de su discografía.
    pub record_kind: usize,
    /// Canciones para las que se está eligiendo lista.
    pub adding: Option<Adding>,
    /// Lista a la que se le está cambiando el nombre.
    pub renaming: Option<u64>,
    pub list_draft: ListDraft,
    /// Windows usa el modo oscuro para las aplicaciones.
    pub system_dark: bool,
    /// La ventana para pegar un enlace de YouTube, y si ya se está cargando.
    pub link_open: bool,
    /// Pide confirmación antes de borrarlo todo; tras borrar, ya no se guarda nada.
    pub confirm_reset: bool,
    /// Versión nueva publicada, mientras se ofrece o se instala.
    pub update: Option<crate::update::Update>,
    pub wiped: bool,
    pub link_busy: bool,
    pub link_field: Entity<TextField>,
    pub playlist_field: Entity<TextField>,
    /// El campo con el foco desapareció: hay que recuperarlo.
    pub refocus: bool,
    /// Ventana principal, para mostrarla desde fuera de ella.
    main: AnyWindowHandle,
    pub mini: Option<MiniWindow>,
    pub startup: Startup,
    /// Lo que está dibujando la ventana.
    pub graphics: Option<GpuSpecs>,
    pub wheel: Wheel,
    /// Aviso pasajero y su número, para no borrar uno posterior.
    pub toast: Option<(usize, String)>,
    pub search: Entity<TextField>,
    pub scroll: ScrollHandle,
    pub queue_scroll: UniformListScrollHandle,
    pub progress: SliderTrack,
    pub volume: SliderTrack,
    /// Control que se está arrastrando y su valor provisional.
    pub drag: Option<(Slider, f32)>,
}

fn is_list(item: &Item) -> bool {
    matches!(item, Item::Card(card) if card.kind == CardKind::Playlist)
}

impl Luma {
    pub fn new(paths: Paths, main: AnyWindowHandle, cx: &mut Context<Self>) -> Self {
        let settings: Settings = paths.load(SETTINGS).unwrap_or_else(|| {
            // La primera vez, en el idioma y el país del sistema.
            let mut settings = Settings::default();
            if let Some(locale) = system::locale() {
                let (language, country) = system::from_locale(&locale);
                settings.language = language.into();
                if let Some(country) = country.filter(|c| crate::settings::is_country(c)) {
                    settings.country = country;
                }
            }
            settings
        });
        luma_core::i18n::set_language(&settings.language);
        let library: Library = paths.load(LIBRARY).unwrap_or_default();
        let player = Player::new(
            paths.audio(),
            paths.tools(),
            settings.cache_limit_mb << 20,
            settings.loudness(),
        );
        player.set_sound(settings.sound.clone());
        player.set_output(&settings.output);
        player.set_data_saver(settings.data_saver);
        let search = cx.new(|cx| TextField::new("¿Qué quieres reproducir?", cx));
        cx.subscribe(&search, |this, _, Submitted(query), cx| {
            this.submit_search(query, cx);
        })
        .detach();
        cx.observe(&search, |this, _, cx| this.search_typed(cx))
            .detach();
        let name_field = cx.new(|cx| {
            let mut field = TextField::new("Tu nombre", cx);
            field.set_text(&settings.name, cx);
            field
        });
        cx.subscribe(&name_field, |this, _, Submitted(name), cx| {
            if this.welcome.is_some() {
                return this.next_question(cx);
            }
            let _ = name;
            this.save_profile(cx);
        })
        .detach();
        let link_field = cx.new(|cx| TextField::new("https://music.youtube.com/…", cx));
        cx.subscribe(&link_field, |this, _, Submitted(_), cx| this.load_link(cx))
            .detach();
        let playlist_field = cx.new(|cx| TextField::new("Nombre de la lista", cx));
        cx.subscribe(&playlist_field, |this, _, Submitted(_), cx| {
            this.finish_rename(cx);
        })
        .detach();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(REFRESH).await;
                if this.update(cx, Self::refresh).is_err() {
                    return;
                }
            }
        })
        .detach();

        // La primera vez se parte de las recientes, que no tienen fecha.
        let listened = paths
            .load(HISTORY)
            .unwrap_or_else(|| History::from_recent(&library.recent));
        let mut this = Self {
            focus: cx.focus_handle(),
            queue: paths.load(SESSION).unwrap_or_default(),
            catalog: Arc::new(Catalog::new(&settings.language, &settings.country)),
            paths,
            settings,
            library,
            player,
            status: Status::default(),
            finished: 0,
            prepared: 0,
            skipped: 0,
            retried: None,
            route: Route::Home,
            history: Vec::new(),
            future: Vec::new(),
            content: Content::Home,
            home_error: None,
            carousels: RefCell::default(),
            filters_place: ScrollHandle::new(),
            side: Side::Playing,
            lyrics: Lyrics::Missing,
            lyrics_scroll: ScrollHandle::new(),
            lyrics_line: None,
            preview_scroll: ScrollHandle::new(),
            preview_follow: true,
            lyrics_open: false,
            lyrics_follow: true,
            queue_recent: false,
            library_shown: Shown::All,
            library_moved: false,
            pill_hover: false,
            flipped: None,
            open_select: None,
            audio_bytes: 0,
            outputs: None,
            equalizer: SliderTrack::default(),
            crossfade: SliderTrack::default(),
            narrow: false,
            menu_open: false,
            private: false,
            confirm_clear: false,
            copied: None,
            name_field,
            context: None,
            sleep: None,
            source: None,
            fetching: None,
            pointed_card: None,
            aimed: None,
            foreseen: VecDeque::new(),
            flow: Flow::default(),
            mixes: None,
            because: Vec::new(),
            mine: Vec::new(),
            pointed_shelf: None,
            pointed_slider: None,
            pointed_bar: false,
            page_bar: SliderTrack::default(),
            scrolled: Cell::new((0., Instant::now(), false)),
            search_open: false,
            typed: String::new(),
            suggestions: Default::default(),
            found_pick: None,
            found_scroll: ScrollHandle::new(),
            filters: Default::default(),
            featured: Featured::Nothing,
            listened,
            heard: 0,
            top_artists: Vec::new(),
            top_tracks: Vec::new(),
            editing_profile: false,
            draft: Draft::default(),
            crop: None,
            crop_zoom: SliderTrack::default(),
            welcome: None,
            page_width: 0.,
            popular: None,
            popular_open: false,
            record_kind: 0,
            adding: None,
            renaming: None,
            list_draft: ListDraft::default(),
            system_dark: system::prefers_dark(),
            link_open: false,
            confirm_reset: false,
            update: None,
            wiped: false,
            link_busy: false,
            link_field,
            playlist_field,
            refocus: false,
            main,
            mini: None,
            startup: Startup::Off,
            graphics: None,
            wheel: Wheel::default(),
            toast: None,
            visit: 0,
            loading_more: false,
            search,
            scroll: ScrollHandle::new(),
            queue_scroll: UniformListScrollHandle::new(),
            progress: SliderTrack::default(),
            volume: SliderTrack::default(),
            drag: None,
        };
        this.load(cx);
        this.greet(cx);
        if let Some(track) = this.queue.current() {
            this.player.expect(&track.id);
        }
        this.load_lyrics(cx);
        this.check_for_update(cx);
        this
    }

    // Navegación

    pub fn open(&mut self, route: Route, cx: &mut Context<Self>) {
        crate::hover::reset();
        if let Route::Card(card) = &route {
            self.note_search(&Item::Card(card.clone()));
        }
        if self.route != route {
            let previous = std::mem::replace(&mut self.route, route);
            self.history.push(previous);
            self.future.clear();
        }
        self.load(cx);
    }

    pub fn back(&mut self, cx: &mut Context<Self>) {
        if let Some(route) = self.history.pop() {
            self.future.push(std::mem::replace(&mut self.route, route));
            self.load(cx);
        }
    }

    pub fn forward(&mut self, cx: &mut Context<Self>) {
        if let Some(route) = self.future.pop() {
            self.history.push(std::mem::replace(&mut self.route, route));
            self.load(cx);
        }
    }

    /// Carga el contenido de la ruta actual.
    pub fn load(&mut self, cx: &mut Context<Self>) {
        self.cancel_rename();
        self.visit += 1;
        self.wheel.stop();
        self.loading_more = false;
        self.scroll = ScrollHandle::new();
        self.scrolled.set((0., Instant::now(), false));
        self.carousels.take();
        self.pointed_card = None;
        self.pointed_shelf = None;
        self.search_open = false;
        self.found_pick = None;
        self.featured = Featured::Nothing;
        self.popular = None;
        self.popular_open = false;
        self.record_kind = 0;
        self.content = Content::Loading;
        self.confirm_clear = false;
        self.lyrics_open = false;
        self.flipped = None;
        self.open_select = None;
        self.measure_audio();
        cx.notify();

        let (visit, catalog, route) = (self.visit, self.catalog.clone(), self.route.clone());
        let query = if let Route::Search { query, .. } = &route {
            query
        } else {
            ""
        };
        self.search
            .update(cx, |field, cx| field.set_text(query, cx));
        match route.clone() {
            Route::Home => {
                self.content = Content::Home;
                self.recommend(cx);
                return;
            }
            Route::Library => {
                self.content = Content::Library;
                return;
            }
            Route::Favorites => {
                self.content = Content::Favorites;
                self.foresee_page();
                return;
            }
            Route::Playlist(id) => {
                self.content = Content::Playlist(id);
                self.foresee_page();
                return;
            }
            Route::Profile => {
                self.content = Content::Profile;
                self.load_top(cx);
                return;
            }
            Route::Settings => {
                self.content = Content::Settings;
                self.find_outputs(cx);
                self.startup = system::startup();
                return;
            }
            Route::Help => {
                self.content = Content::Help;
                return;
            }
            Route::Shelf(shelf) => {
                let artwork = shelf.items.first().and_then(|item| match item {
                    Item::Track(track) => track.artwork.clone(),
                    Item::Card(card) => card.artwork.clone(),
                });
                let header = Header {
                    title: shelf.title,
                    subtitle: fill("{} elementos", &[&shelf.items.len()]),
                    artwork,
                    artists: Vec::new(),
                };
                self.content = Content::Page(Page {
                    header: Some(header),
                    // Sin título se muestra en cuadrícula y no en una fila.
                    shelves: vec![Shelf {
                        items: shelf.items,
                        ..Shelf::default()
                    }],
                    ..Page::default()
                });
                return;
            }
            Route::Search { .. } | Route::Card(_) | Route::Explore => {}
        }
        let work = cx.background_executor().spawn(async move {
            match route {
                Route::Search { query, filter } => catalog
                    .search(&query, filter.as_deref())
                    .map(Content::Search),
                Route::Card(card) => catalog.open(&card).map(Content::Page),
                Route::Explore => catalog.page("FEmusic_explore").map(|mut page| {
                    // Las listas de éxitos son un añadido: pueden faltar.
                    match catalog.page("FEmusic_charts") {
                        Ok(charts) => page.shelves.extend(charts.shelves),
                        Err(error) => log::warn!("Sin listas de éxitos: {error:#}"),
                    }
                    // Nada de listas hechas por el servicio.
                    for shelf in &mut page.shelves {
                        shelf.items.retain(|item| !is_list(item));
                    }
                    page.shelves.retain(|shelf| !shelf.items.is_empty());
                    Content::Page(page)
                }),
                _ => unreachable!("las demás rutas no usan la red"),
            }
        });
        cx.spawn(async move |this, cx| {
            let content = work.await.unwrap_or_else(|error| {
                log::error!("No se pudo cargar la página: {error:#}");
                Content::Failed(error.to_string())
            });
            this.update(cx, |this, cx| {
                if this.visit == visit {
                    this.content = content;
                    this.settle_search(cx);
                    this.foresee_page();
                    cx.notify();
                }
            })
        })
        .detach();
    }

    pub fn load_more(&mut self, cx: &mut Context<Self>) {
        let Content::Page(Page {
            more: Some(token), ..
        }) = &self.content
        else {
            return;
        };
        if std::mem::replace(&mut self.loading_more, true) {
            return;
        }
        let (visit, catalog, token) = (self.visit, self.catalog.clone(), token.clone());
        let work = cx
            .background_executor()
            .spawn(async move { catalog.more(&token) });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            this.update(cx, |this, cx| {
                if this.visit != visit {
                    return;
                }
                this.loading_more = false;
                let Content::Page(page) = &mut this.content else {
                    return;
                };
                match result {
                    Ok(next) => {
                        page.more = next.more;
                        for shelf in next.shelves {
                            // Sin título continúa la estantería anterior.
                            match page.shelves.last_mut() {
                                Some(last) if shelf.title.is_empty() => {
                                    last.items.extend(shelf.items);
                                }
                                _ => page.shelves.push(shelf),
                            }
                        }
                    }
                    Err(error) => log::error!("No se pudo cargar más: {error:#}"),
                }
                cx.notify();
            })
        })
        .detach();
        cx.notify();
    }

    // Reproducción

    pub fn play_all(&mut self, tracks: Vec<Track>, start: usize, cx: &mut Context<Self>) {
        if let Some(track) = tracks.get(start) {
            self.note_search(&Item::Track(track.clone()));
        }
        self.source = None;
        // Lo que se estuviera pidiendo ya no manda.
        self.fetching = None;
        self.new_queue(tracks, start);
        if self.settings.show_playing {
            self.side = Side::Playing;
        }
        self.start(cx);
    }

    pub fn jump(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.queue.jump(index).is_some() {
            self.start(cx);
        }
    }

    pub fn start(&mut self, cx: &mut Context<Self>) {
        self.start_blended(Duration::ZERO, cx);
    }

    /// Empieza la canción actual solapada con la que estaba sonando.
    fn start_blended(&mut self, blend: Duration, cx: &mut Context<Self>) {
        self.stop_waiting();
        if let Some(track) = self.queue.current() {
            self.player.blend(&track.id, blend);
            if !self.private {
                self.library.remember(track);
            }
            self.queue_scroll
                .scroll_to_item(0, gpui::ScrollStrategy::Top);
            self.status = self.player.status();
            self.foresee_next(cx);
            self.save_library();
            self.load_lyrics(cx);
        }
        self.queue_changed(cx);
    }

    fn load_lyrics(&mut self, cx: &mut Context<Self>) {
        let Some(track) = self.queue.current().cloned() else {
            return;
        };
        // Un archivo sin artista daría con la letra de cualquier canción del mismo título.
        if luma_core::local::is_local(&track.id) && track.artists.is_empty() {
            self.lyrics = Lyrics::Missing;
            cx.notify();
            return;
        }
        self.lyrics = Lyrics::Loading;
        self.lyrics_scroll = ScrollHandle::new();
        self.preview_scroll = ScrollHandle::new();
        self.lyrics_line = None;
        cx.spawn(async move |this, cx| {
            // Sin duración no se puede saber si los tiempos encajan: se espera
            // un momento a que la dé el audio.
            let mut seconds = track.seconds.map(|seconds| seconds as f32);
            for _ in 0..40 {
                if seconds.is_some() {
                    break;
                }
                cx.background_executor().timer(REFRESH).await;
                let current = this.update(cx, |this, _| {
                    this.is_current(&track).then(|| this.duration())
                })?;
                match current {
                    Some(duration) => seconds = duration,
                    None => return Ok(()),
                }
            }
            let wanted = track.clone();
            let found = cx
                .background_executor()
                .spawn(async move { lyrics::fetch(&wanted, seconds) })
                .await;
            this.update(cx, |this, cx| {
                if this.is_current(&track) {
                    this.lyrics = match found {
                        Ok(lines) if !lines.is_empty() => Lyrics::Found(lines),
                        Ok(_) => Lyrics::Missing,
                        Err(error) => {
                            log::warn!("No se pudo obtener la letra: {error:#}");
                            Lyrics::Missing
                        }
                    };
                    cx.notify();
                }
            })
        })
        .detach();
    }

    /// Línea que se está cantando, si la letra está sincronizada.
    pub fn current_line(&self) -> Option<usize> {
        let Lyrics::Found(lines) = &self.lyrics else {
            return None;
        };
        lines
            .iter()
            .rposition(|line| line.at.is_some_and(|at| at <= self.status.position))
    }

    pub fn seek(&mut self, to: Duration, cx: &mut Context<Self>) {
        self.player.seek(to);
        // Evita que la barra vuelva atrás hasta el próximo refresco.
        self.status.position = to;
        cx.notify();
    }

    pub fn toggle_play(&mut self, cx: &mut Context<Self>) {
        match self.status.phase {
            Phase::Playing => self.player.set_paused(true),
            Phase::Paused => self.player.set_paused(false),
            Phase::Loading => {}
            Phase::Idle | Phase::Finished | Phase::Failed(_) => self.start(cx),
        }
    }

    pub fn next(&mut self, cx: &mut Context<Self>) {
        self.go_on(false, cx);
    }

    pub fn previous(&mut self, cx: &mut Context<Self>) {
        // Como en cualquier reproductor: primero vuelve al inicio.
        if self.status.position > Duration::from_secs(3) || self.queue.back().is_none() {
            self.player.seek(Duration::ZERO);
        } else {
            self.start(cx);
        }
    }

    pub fn queue_changed(&mut self, cx: &mut Context<Self>) {
        // La siguiente puede ser otra: vuelve a prepararla si toca.
        self.prepared = 0;
        if !self.private {
            self.save(SESSION, &self.queue);
        }
        cx.notify();
    }

    /// Anota la canción actual cuando ya ha sonado un rato.
    fn note_heard(&mut self) {
        let Status {
            session, position, ..
        } = self.status;
        let length = self.duration().map(Duration::from_secs_f32);
        if self.private || self.heard == session || !history::is_heard(position, length) {
            return;
        }
        self.heard = session;
        if let Some(track) = self.queue.current() {
            self.listened.add(track);
            self.save_history();
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.check_sleep(cx);
        let status = self.player.status();
        if status == self.status {
            return;
        }
        self.status = status;
        let session = self.status.session;
        if self.status.phase == Phase::Finished && self.finished != session {
            self.finished = session;
            if self.sleep == Some(Sleep::TrackEnd) {
                self.sleep = None;
                self.notice(t("Temporizador: música en pausa").into(), cx);
            } else {
                self.go_on(true, cx);
            }
        }
        match self.status.phase {
            Phase::Playing => {
                self.skipped = 0;
                self.retried = None;
                self.note_heard();
                self.keep_queue_full(cx);
            }
            Phase::Failed(_) if self.finished != session => {
                self.finished = session;
                self.skip_failed(cx);
            }
            _ => {}
        }
        if self.status.position > PREPARE_AFTER && self.prepared != session {
            self.prepared = session;
            if let Some(next) = self.queue.peek_next() {
                self.player.prepare(&next.id);
            }
        }
        if let Some(blend) = self.blend_due()
            && self.queue.advance(true).is_some()
        {
            self.start_blended(blend, cx);
        }
        let line = self.current_line();
        if line != self.lyrics_line {
            self.lyrics_line = line;
            self.lyrics_follow = true;
            self.preview_follow = true;
        }
        cx.notify();
    }

    /// Una canción que no se puede oír no detiene la cola. Varias seguidas
    /// sí: lo más probable es que falle la conexión.
    fn skip_failed(&mut self, cx: &mut Context<Self>) {
        let Some(track) = self.queue.current().cloned() else {
            return;
        };
        // YouTube rechaza a veces una descarga que al momento sí permite.
        if self.retried.replace(track.id.clone()).as_ref() != Some(&track.id) {
            self.start(cx);
            return;
        }
        if self.skipped < MAX_SKIPPED {
            self.skipped += 1;
            self.notice(fill("«{}» no está disponible", &[&track.title]), cx);
            self.go_on(false, cx);
        }
    }

    /// Si ya toca mezclar con la siguiente, lo que queda de esta.
    fn blend_due(&self) -> Option<Duration> {
        let wanted = Duration::from_secs(self.settings.crossfade.into());
        let duration = self.status.duration?;
        let next = self.queue.peek_next()?;
        let left = duration.saturating_sub(self.status.position);
        let due = self.status.phase == Phase::Playing
            // En una canción muy corta el fundido no debe ocuparla entera.
            && left <= wanted.min(duration / 3)
            && left > Duration::from_millis(300)
            // Repetir la misma no se mezcla, ni se salta mientras se busca
            // un punto con la barra.
            && !self.is_current(next)
            && self.sleep != Some(Sleep::TrackEnd)
            && !matches!(self.drag, Some((Slider::Progress, _)));
        due.then_some(left)
    }

    // Biblioteca

    pub fn toggle_favorite(&mut self, track: &Track, cx: &mut Context<Self>) {
        self.library.toggle_favorite(track);
        self.save_library();
        cx.notify();
    }

    pub fn toggle_saved(&mut self, card: &Card, cx: &mut Context<Self>) {
        self.library.toggle_saved(card);
        self.save_library();
        cx.notify();
    }

    pub fn save_library(&self) {
        self.save(LIBRARY, &self.library);
    }

    pub fn save_history(&self) {
        self.save(HISTORY, &self.listened);
    }

    fn save<T: serde::Serialize>(&self, name: &str, value: &T) {
        if self.wiped {
            return;
        }
        if let Err(error) = self.paths.save(name, value) {
            log::error!("No se pudo guardar {name}: {error}");
        }
    }

    // Deslizadores

    /// Duración de la canción actual: la del audio o, si aún no suena, la
    /// que informó el catálogo.
    pub fn duration(&self) -> Option<f32> {
        let listed = self.queue.current()?.seconds.map(|seconds| seconds as f32);
        let actual = self.status.duration.map(|duration| duration.as_secs_f32());
        actual.or(listed).filter(|seconds| *seconds > 0.)
    }

    pub fn begin_drag(&mut self, slider: Slider, at: Point<Pixels>, cx: &mut Context<Self>) {
        if slider == Slider::Progress && self.duration().is_none() {
            return;
        }
        self.drag = Some((slider, 0.));
        self.drag_to(at, cx);
    }

    pub fn drag_to(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some((slider, _)) = self.drag else { return };
        let value = match slider {
            Slider::Progress => self.progress.fraction(at.x),
            Slider::Volume => self.volume.fraction(at.x),
            Slider::Band(_) => self.equalizer.height(at.y),
            Slider::Crossfade => self.crossfade.fraction(at.x),
            Slider::Page => 1. - self.page_bar.height(at.y),
            Slider::CropZoom => self.crop_zoom.fraction(at.x),
        };
        self.drag = Some((slider, value));
        match slider {
            Slider::Progress => {}
            Slider::CropZoom => return self.set_crop_zoom(value, cx),
            Slider::Page => {
                let hidden = self.scroll.max_offset().y.abs();
                self.scroll.set_offset(point(px(0.), -hidden * value));
            }
            Slider::Volume => {
                self.settings.volume = value;
                self.settings.muted = false;
                self.player.set_volume(value);
            }
            Slider::Crossfade => {
                self.settings.crossfade = (value * f32::from(MAX_CROSSFADE)).round() as u8;
            }
            Slider::Band(band) => {
                let sound = &mut self.settings.sound;
                sound.equalizer = true;
                // De medio en medio decibelio.
                sound.bands[band] = ((value * 2. - 1.) * MAX_GAIN * 2.).round() / 2.;
                self.player.set_sound(sound.clone());
            }
        }
        cx.notify();
    }

    /// Calla la música o la devuelve al volumen que tenía.
    pub fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        let settings = &mut self.settings;
        settings.muted = settings.loudness() > 0.;
        // Se había bajado a mano hasta cero: algo tiene que oírse.
        if !settings.muted && settings.volume <= 0. {
            settings.volume = UNMUTED;
        }
        self.player.set_volume(settings.loudness());
        self.save(SETTINGS, &self.settings);
        cx.notify();
    }

    pub fn end_drag(&mut self, cx: &mut Context<Self>) {
        match self.drag.take() {
            Some((Slider::Progress, value)) => {
                if let Some(duration) = self.duration() {
                    let target = Duration::from_secs_f32(value * duration);
                    self.seek(target, cx);
                }
            }
            Some((Slider::Volume | Slider::Band(_) | Slider::Crossfade, _)) => {
                self.save(SETTINGS, &self.settings)
            }
            Some((Slider::Page | Slider::CropZoom, _)) => {}
            None => return,
        }
        cx.notify();
    }

    /// Quita el foco a los campos de texto.
    pub fn take_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
    }

    /// Trae al frente la ventana principal.
    pub fn show_main(&mut self, cx: &mut Context<Self>) {
        let main = self.main;
        cx.defer(move |cx| {
            let _ = main.update(cx, |_, window, _| window.activate_window());
        });
    }

    fn find_outputs(&mut self, cx: &mut Context<Self>) {
        let work = cx.background_executor().spawn(async { outputs() });
        cx.spawn(async move |this, cx| {
            let found = work.await;
            this.update(cx, |this, cx| {
                this.outputs = Some(found);
                cx.notify();
            })
        })
        .detach();
    }

    pub fn save_settings(&self) {
        self.save(SETTINGS, &self.settings);
    }

    // Cabecera

    fn header(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let home = self.route == Route::Home;
        // Deja sitio a los botones de ambos lados.
        let (_, search) = search_place(window);
        let step = |id, icon, label, enabled: bool| {
            icon_button(id, icon, label).when(!enabled, |button| button.opacity(0.35))
        };
        div()
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap_2()
            .w_full()
            .h(px(60.))
            .when(window.is_maximized(), |header| header.mt_1())
            .window_control_area(WindowControlArea::Drag)
            .child(
                div()
                    .absolute()
                    .left(px(18.))
                    .flex()
                    .child(
                        step("back", Icon::Back, t("Atrás"), !self.history.is_empty())
                            .on_click(cx.listener(|this, _, _, cx| this.back(cx))),
                    )
                    .child(
                        step(
                            "forward",
                            Icon::Forward,
                            t("Adelante"),
                            !self.future.is_empty(),
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.forward(cx))),
                    ),
            )
            .child(
                tinted_button(
                    "home",
                    Icon::Home,
                    t("Inicio"),
                    if home { theme::DEEP } else { theme::TEXT },
                )
                .size(px(44.))
                .bg(theme::color(theme::PANEL))
                .border_2()
                .border_color(theme::color(if home { theme::GLOW } else { theme::LINE }))
                .on_click(cx.listener(|this, _, _, cx| this.open(Route::Home, cx))),
            )
            .child(
                div()
                    .id("search")
                    .occlude()
                    .flex()
                    .w(px(search))
                    .items_center()
                    .gap_2()
                    .h(px(44.))
                    .px_4()
                    .rounded_full()
                    .bg(theme::color(theme::PANEL))
                    .border_2()
                    .border_color(theme::color(if self.search_open {
                        theme::GLOW
                    } else {
                        theme::LINE
                    }))
                    .when(self.search_open, |field| field.shadow(glow()))
                    .when(!self.search_open, |field| {
                        field.lit(|el, amount| {
                            el.border_color(theme::mix(theme::LINE, theme::GLOW, amount))
                        })
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.search_open = true;
                            cx.notify();
                        }),
                    )
                    .child(crate::widgets::icon(Icon::Search, 18., theme::DEEP))
                    .child(self.search.clone())
                    .when(!self.typed.is_empty(), |field| {
                        field.child(
                            tinted_button("clear-search", Icon::Close, t("Borrar"), theme::TEXT)
                                .size(px(30.))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.search.update(cx, |field, cx| field.set_text("", cx));
                                    this.focus_search(window, cx);
                                })),
                        )
                    })
                    .when(
                        search > 300. && self.search.read(cx).text().is_empty(),
                        |field| field.children(["Ctrl", "L"].map(keycap)),
                    )
                    .child(
                        div()
                            .flex_none()
                            .w(px(2.))
                            .h(px(22.))
                            .bg(theme::color(theme::RAISED)),
                    )
                    .child(
                        tinted_button(
                            "explore",
                            Icon::Explore,
                            t("Explorar"),
                            if self.route == Route::Explore {
                                theme::DEEP
                            } else {
                                theme::TEXT
                            },
                        )
                        .mr(px(-10.))
                        .on_click(cx.listener(|this, _, _, cx| this.open(Route::Explore, cx))),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .right_0()
                    .h_full()
                    .flex()
                    .child(self.header_actions(cx).pr_3())
                    .child(window_button("min", Icon::Minimize, WindowControlArea::Min))
                    .child(window_button("max", Icon::Maximize, WindowControlArea::Max))
                    .child(window_button(
                        "close",
                        Icon::Close,
                        WindowControlArea::Close,
                    )),
            )
    }
}

/// Dónde queda el campo de búsqueda: borde izquierdo y ancho.
fn search_place(window: &Window) -> (f32, f32) {
    let width = window.viewport_size().width / px(1.);
    let search = (width - 730.).clamp(180., 440.);
    // Va centrado junto al botón de inicio, de 44, y su separación.
    ((width - 52. - search) / 2. + 52., search)
}

/// Cabecera de la bienvenida: solo el nombre y los botones de la ventana.
fn bare_header(window: &Window) -> Div {
    div()
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w_full()
        .h(px(60.))
        .when(window.is_maximized(), |header| header.mt_1())
        .window_control_area(WindowControlArea::Drag)
        .child(
            div()
                .text_size(px(18.))
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(theme::color(theme::DEEP))
                .child("Luma Music"),
        )
        .child(
            div()
                .absolute()
                .top_0()
                .right_0()
                .h_full()
                .flex()
                .child(window_button("min", Icon::Minimize, WindowControlArea::Min))
                .child(window_button("max", Icon::Maximize, WindowControlArea::Max))
                .child(window_button(
                    "close",
                    Icon::Close,
                    WindowControlArea::Close,
                )),
        )
}

fn window_button(id: &'static str, icon: Icon, area: WindowControlArea) -> impl IntoElement {
    let close = area == WindowControlArea::Close;
    div()
        .id(id)
        .occlude()
        .flex()
        .items_center()
        .justify_center()
        .w(px(46.))
        .h(px(36.))
        .window_control_area(area)
        .lit(move |el, amount| {
            el.bg(if close {
                let mut red = gpui::rgb(0xf2a59d);
                red.a = amount;
                red
            } else {
                theme::veil_at(amount)
            })
        })
        .child(crate::widgets::icon(icon, 18., theme::TEXT))
}

impl Focusable for Luma {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Luma {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::images::set_density(window.scale_factor() * self.settings.zoom);
        theme::set_amoled(self.settings.theme == "amoled");
        theme::set_dark(match self.settings.theme.as_str() {
            "dark" | "amoled" => true,
            "light" => false,
            _ => self.system_dark,
        });
        theme::set_zoom(self.settings.zoom);
        window.set_rem_size(px(16.));
        let width = window.viewport_size().width / px(1.);
        self.page_width = width - self.library_width() - SIDE_WIDTH - 84.;
        self.narrow = width - self.library_width() - SIDE_WIDTH < 800.;
        let (search_left, search_width) = search_place(window);
        self.glide_lyrics(window);
        if crate::hover::busy() {
            window.request_animation_frame();
        }
        if self.graphics.is_none() {
            self.graphics = window.gpu_specs();
        }
        if std::mem::take(&mut self.refocus) {
            window.focus(&self.resting_focus(cx), cx);
        }
        let root = div()
            .key_context("Luma")
            .track_focus(&self.focus)
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .font_family(theme::FONT)
            .text_sm()
            .text_color(theme::color(theme::TEXT))
            .bg(theme::color(theme::GROUND))
            .on_action(cx.listener(|this, _: &TogglePlay, _, cx| this.toggle_play(cx)))
            .on_action(cx.listener(|this, _: &NextTrack, _, cx| this.next(cx)))
            .on_action(cx.listener(|this, _: &PreviousTrack, _, cx| this.previous(cx)))
            .on_action(cx.listener(|this, _: &GoBack, _, cx| this.back(cx)))
            .on_action(cx.listener(|this, _: &Dismiss, _, cx| {
                if this.crop.is_some() {
                    return this.close_crop(cx);
                }
                if this.editing_profile {
                    return this.close_editor(cx);
                }
                if this.cancel_rename() {
                    return cx.notify();
                }
                if this.link_open {
                    return this.close_link_dialog(cx);
                }
                if this.update.as_ref().is_some_and(|update| {
                    !matches!(update.step, crate::update::Step::Downloading(_))
                }) {
                    this.update = None;
                    return cx.notify();
                }
                if this.confirm_reset {
                    this.confirm_reset = false;
                    return cx.notify();
                }
                if this.welcome.is_some() {
                    return;
                }
                // Primero lo que está más arriba.
                if this.context.take().is_none()
                    && this.adding.take().is_none()
                    && !std::mem::take(&mut this.search_open)
                    && !this.cancel_rename()
                {
                    this.menu_open = false;
                    this.lyrics_open = false;
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ZoomIn, _, cx| {
                this.set_zoom(this.settings.zoom + 0.1, cx);
            }))
            .on_action(cx.listener(|this, _: &ZoomOut, _, cx| {
                this.set_zoom(this.settings.zoom - 0.1, cx);
            }))
            .on_action(cx.listener(|this, _: &ZoomReset, _, cx| this.set_zoom(1., cx)))
            .on_action(cx.listener(|this, _: &Above, window, cx| {
                if this.search.focus_handle(cx).is_focused(window) {
                    this.step_found(false, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Below, window, cx| {
                if this.search.focus_handle(cx).is_focused(window) {
                    this.step_found(true, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &FocusSearch, window, cx| {
                if this.welcome.is_none() {
                    this.focus_search(window, cx);
                }
            }))
            .on_key_down(cx.listener(Self::context_key))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                this.drag_to(event.position, cx);
                this.pan_crop(event.position, cx);
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.end_pan();
                    this.end_drag(cx);
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.end_pan();
                    this.end_drag(cx);
                }),
            )
            .child(self.wheel.catcher())
            .child(scanlines());
        if let Some(welcome) = &self.welcome {
            return root
                .child(bare_header(window))
                .child(self.welcome_view(welcome, cx))
                .children(self.crop.as_ref().map(|crop| self.crop_view(crop, cx)))
                .children(self.toast());
        }
        root.child(self.header(window, cx))
            .child(
                div()
                    .relative()
                    .overflow_hidden()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .gap_2()
                    .px_2()
                    .pb_2()
                    .child(panel().flex_none().child(self.rail(cx)))
                    .child(
                        panel()
                            .flex_1()
                            .min_w_0()
                            .child(
                                // Cada página aparece con un fundido breve.
                                div().size_full().child(self.page(cx)).with_animation(
                                    ("screen", self.visit),
                                    Animation::new(Duration::from_millis(220))
                                        .with_easing(ease_out_quint()),
                                    |screen, progress| screen.opacity(progress),
                                ),
                            )
                            .children(corners()),
                    )
                    .child(
                        panel()
                            .flex_none()
                            .w(px(SIDE_WIDTH))
                            // Al cambiar de panel, un fundido breve.
                            .child(div().size_full().child(self.side_panel(cx)).with_animation(
                                ("side", self.side as usize),
                                Animation::new(Duration::from_millis(200)),
                                |side, progress| side.opacity(progress),
                            )),
                    )
                    .when(self.lyrics_open, |area| {
                        area.child(
                            div()
                                .absolute()
                                .top_0()
                                .bottom(px(8.))
                                .left(px(8.))
                                .right(px(8.))
                                .child(self.lyrics_view(cx)),
                        )
                    }),
            )
            .child(self.player_bar(cx))
            .when(self.menu_open, |window| window.child(self.profile_menu(cx)))
            .children(self.search_menu(search_left, search_width, window, cx))
            .when_some(self.adding.as_ref(), |window, adding| {
                window.child(self.playlist_menu(adding, cx))
            })
            .children(
                self.context
                    .as_ref()
                    .map(|menu| self.context_view(menu, window, cx)),
            )
            // Al encuadrar una imagen, solo se ve ese diálogo.
            .when(self.editing_profile && self.crop.is_none(), |window| {
                window.child(self.profile_editor(cx))
            })
            .when(self.link_open, |window| window.child(self.link_dialog(cx)))
            .when(self.update.is_some(), |window| {
                window.child(self.update_dialog(cx))
            })
            .when(self.confirm_reset, |window| {
                window.child(self.reset_dialog(cx))
            })
            .when_some(
                self.renaming.filter(|_| self.crop.is_none()),
                |window, id| window.child(self.list_editor(id, cx)),
            )
            .children(self.crop.as_ref().map(|crop| self.crop_view(crop, cx)))
            .children(self.toast())
    }
}

/// Repasa el marco de un panel y tapa lo que asoma por sus esquinas: el
/// recorte del contenido es rectangular.
fn corners() -> [Div; 2] {
    let frame = |width: f32, reach: f32, color: u32| {
        div()
            .absolute()
            .top(px(-reach))
            .bottom(px(-reach))
            .left(px(-reach))
            .right(px(-reach))
            .rounded(px(16. + reach))
            .border(px(width))
            .border_color(theme::color(color))
    };
    [frame(8., 8., theme::GROUND), frame(2., 2., theme::LINE)]
}

fn panel() -> Div {
    div()
        .h_full()
        .rounded(px(18.))
        .overflow_hidden()
        .bg(theme::color(theme::PANEL))
        .border_2()
        .border_color(theme::color(theme::LINE))
}
