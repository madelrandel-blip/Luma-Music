//! Menú del botón derecho y lo que se puede hacer desde él.

use crate::{
    assets::Icon,
    flow::Songs,
    hover::Lit,
    luma::{Luma, Route},
    playlists::cover,
    theme::{self, px},
    widgets::icon,
};
use gpui::{
    AnyElement, App, ClipboardItem, Context, Div, KeyDownEvent, MouseDownEvent, Pixels, Point,
    SharedString, Stateful, Window, anchored, div, point, prelude::*,
};
use luma_core::i18n::{fill, t};
use luma_core::{
    audio::Phase,
    local, mixes,
    model::{Card, CardKind, Item, Link, Track},
};
use std::time::{Duration, Instant};

const WIDTH: f32 = 290.;
const ROW: f32 = 36.;
const MINUTES: [u64; 6] = [5, 10, 15, 30, 45, 60];

/// Sobre qué se abrió el menú.
#[derive(Clone)]
pub enum Target {
    Track {
        track: Track,
        /// Lista propia en la que está la fila señalada.
        playlist: Option<u64>,
        /// Su sitio en la cola, si se señaló allí.
        queued: Option<usize>,
    },
    Card(Card),
    Playlist(u64),
    /// Tu propio perfil.
    Profile,
    /// El botón de crear: lista nueva o carpeta del equipo.
    Create,
}

impl Target {
    pub fn track(track: &Track) -> Self {
        Self::Track {
            track: track.clone(),
            playlist: None,
            queued: None,
        }
    }

    pub fn item(item: &Item) -> Self {
        match item {
            Item::Track(track) => Self::track(track),
            Item::Card(card) => Self::Card(card.clone()),
        }
    }
}

pub struct ContextMenu {
    target: Target,
    at: Point<Pixels>,
    open: Option<Submenu>,
}

#[derive(Clone, Copy, PartialEq)]
enum Submenu {
    Lists,
    Artists,
    Sleep,
}

/// Cuándo se para la música sola.
#[derive(Clone, Copy, PartialEq)]
pub enum Sleep {
    /// A una hora, y los minutos que se pidieron.
    At(Instant, u64),
    TrackEnd,
}

#[derive(Clone)]
enum Action {
    Play,
    PlayNext,
    Enqueue,
    Favorite,
    Save,
    /// Añadir a una lista propia, o a una nueva.
    AddTo(Option<u64>),
    RemoveFromList(u64),
    RemoveFromQueue(usize),
    Radio,
    Open(Card),
    Rename(u64),
    EditProfile,
    PickPhoto,
    RemovePhoto,
    CopyLink,
    Sleep(Option<u64>),
    SleepAtEnd,
    NewPlaylist,
    ImportFolder,
    LoadLink,
    DeletePlaylist(u64),
}

#[derive(Clone)]
enum Choice {
    Do(Action),
    More(Submenu),
}

struct Entry {
    icon: Icon,
    label: &'static str,
    /// Tecla que la elige con el menú abierto.
    key: &'static str,
    choice: Choice,
    /// Empieza un grupo nuevo.
    apart: bool,
}

fn entry(icon: Icon, label: &'static str, key: &'static str, action: Action) -> Entry {
    Entry {
        icon,
        label,
        key,
        choice: Choice::Do(action),
        apart: false,
    }
}

fn more(icon: Icon, label: &'static str, key: &'static str, menu: Submenu) -> Entry {
    Entry {
        icon,
        label,
        key,
        choice: Choice::More(menu),
        apart: false,
    }
}

impl Entry {
    fn apart(mut self) -> Self {
        self.apart = true;
        self
    }
}

pub fn card_to(kind: CardKind, link: &Link) -> Option<Card> {
    Some(Card {
        kind,
        id: link.id.clone()?,
        title: link.name.clone(),
        subtitle: String::new(),
        artwork: None,
    })
}

fn address(target: &Target) -> Option<String> {
    let path = match target {
        // Las del equipo no tienen dirección.
        Target::Track { track, .. } if local::is_local(&track.id) => return None,
        Target::Track { track, .. } => format!("watch?v={}", track.id),
        // Las mezclas solo existen en Luma.
        Target::Card(card) if mixes::seeds(&card.id).is_some() => return None,
        Target::Card(card) => match card.kind {
            CardKind::Artist => format!("channel/{}", card.id),
            CardKind::Album => format!("browse/{}", card.id),
            CardKind::Playlist => format!(
                "playlist?list={}",
                card.id.strip_prefix("VL").unwrap_or(&card.id)
            ),
        },
        Target::Playlist(_) | Target::Profile | Target::Create => return None,
    };
    Some(format!("https://music.youtube.com/{path}"))
}

impl Luma {
    /// Para el botón derecho: abre el menú junto al cursor.
    pub fn on_context(
        &self,
        target: Target,
        cx: &mut Context<Self>,
    ) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static + use<> {
        let this = cx.weak_entity();
        move |event, window, cx| {
            cx.stop_propagation();
            let _ = this.update(cx, |this, cx| {
                this.open_context(target.clone(), event.position, window, cx);
            });
        }
    }

    pub fn open_context(
        &mut self,
        target: Target,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.context = Some(ContextMenu {
            target,
            at,
            open: None,
        });
        self.search_open = false;
        // Las letras del menú no deben escribirse en un campo de texto.
        self.take_focus(window, cx);
        cx.notify();
    }

    fn entries(&self, target: &Target) -> Vec<Entry> {
        let link = entry(Icon::Share, t("Copiar enlace"), "E", Action::CopyLink).apart();
        let enqueue = entry(Icon::Queue, t("Añadir a la cola"), "C", Action::Enqueue);
        match target {
            Target::Track {
                track,
                playlist,
                queued,
            } => {
                let current = self.is_current(track);
                let mut entries = vec![
                    more(Icon::Plus, t("Añadir a una lista"), "A", Submenu::Lists),
                    if self.library.is_favorite(&track.id) {
                        let label = t("Quitar de favoritas");
                        entry(Icon::HeartFull, label, "F", Action::Favorite)
                    } else {
                        entry(
                            Icon::Heart,
                            t("Guardar en favoritas"),
                            "F",
                            Action::Favorite,
                        )
                    },
                ];
                if let Some(list) = playlist {
                    let action = Action::RemoveFromList(*list);
                    entries.push(entry(Icon::Close, t("Quitar de esta lista"), "Q", action));
                }
                if current {
                    entries.push(enqueue);
                    let label = t("Apagado automático");
                    entries.push(more(Icon::Moon, label, "T", Submenu::Sleep));
                } else {
                    let label = t("Reproducir a continuación");
                    entries.push(entry(Icon::PlayNext, label, "N", Action::PlayNext));
                    entries.push(match queued {
                        Some(index) => {
                            let action = Action::RemoveFromQueue(*index);
                            entry(Icon::Close, t("Quitar de la cola"), "Q", action)
                        }
                        None => enqueue,
                    });
                }
                let label = t("Ir a la radio de la canción");
                entries.push(entry(Icon::Radio, label, "R", Action::Radio).apart());
                let artists = artists_of(track);
                let label = t("Ir al artista");
                match &artists[..] {
                    [] => {}
                    [artist] => {
                        let action = Action::Open(artist.clone());
                        entries.push(entry(Icon::Person, label, "I", action));
                    }
                    _ => entries.push(more(Icon::Person, label, "I", Submenu::Artists)),
                }
                let album = track.album.as_ref();
                if let Some(album) = album.and_then(|a| card_to(CardKind::Album, a)) {
                    entries.push(entry(
                        Icon::Disc,
                        t("Ir al disco"),
                        "D",
                        Action::Open(album),
                    ));
                }
                entries.push(link);
                entries
            }
            Target::Card(card) => {
                let saved = self.library.is_saved(&card.id);
                let artist = card.kind == CardKind::Artist;
                let save = match (artist, saved) {
                    (true, true) => t("Dejar de seguir"),
                    (true, false) => t("Seguir"),
                    (false, true) => t("Quitar de tu biblioteca"),
                    (false, false) => t("Guardar en tu biblioteca"),
                };
                let mark = if saved { Icon::Check } else { Icon::Library };
                let mut entries = vec![
                    entry(Icon::Play, t("Reproducir"), "P", Action::Play),
                    entry(mark, save, "G", Action::Save),
                ];
                if artist {
                    let label = t("Ir a la radio del artista");
                    entries.push(entry(Icon::Radio, label, "R", Action::Radio));
                } else {
                    entries.push(enqueue);
                    let label = t("Añadir a una lista");
                    entries.push(more(Icon::Plus, label, "A", Submenu::Lists));
                }
                if address(target).is_some() {
                    entries.push(link);
                }
                entries
            }
            Target::Playlist(id) => vec![
                entry(Icon::Play, t("Reproducir"), "P", Action::Play),
                enqueue,
                more(Icon::Plus, t("Añadir a otra lista"), "A", Submenu::Lists),
                entry(Icon::Pencil, t("Editar lista"), "E", Action::Rename(*id)).apart(),
                entry(
                    Icon::Trash,
                    t("Borrar lista"),
                    "B",
                    Action::DeletePlaylist(*id),
                ),
            ],
            Target::Create => vec![
                entry(Icon::Plus, t("Crear una lista"), "L", Action::NewPlaylist),
                entry(
                    Icon::Folder,
                    t("Importar una carpeta"),
                    "I",
                    Action::ImportFolder,
                ),
                entry(Icon::Link, t("Cargar un enlace"), "E", Action::LoadLink),
            ],
            Target::Profile => {
                let mut entries = vec![
                    entry(Icon::Pencil, t("Editar perfil"), "E", Action::EditProfile),
                    entry(Icon::Person, t("Cambiar foto"), "F", Action::PickPhoto),
                ];
                if self.settings.photo.is_some() {
                    let label = t("Quitar foto");
                    entries.push(entry(Icon::Close, label, "Q", Action::RemovePhoto));
                }
                entries
            }
        }
    }

    /// Letra pulsada con el menú abierto.
    pub fn context_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(menu) = &self.context else {
            return;
        };
        let pressed = &event.keystroke;
        if pressed.modifiers.modified() {
            return;
        }
        let entries = self.entries(&menu.target);
        let Some(entry) = entries
            .into_iter()
            .find(|entry| entry.key.eq_ignore_ascii_case(&pressed.key))
        else {
            return;
        };
        cx.stop_propagation();
        match entry.choice {
            Choice::Do(action) => self.act(action, window, cx),
            Choice::More(submenu) => {
                if let Some(menu) = &mut self.context {
                    menu.open = Some(submenu);
                }
                cx.notify();
            }
        }
    }

    fn act(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ContextMenu { target, .. }) = self.context.take() else {
            return;
        };
        cx.notify();
        match action {
            Action::Play => match target {
                Target::Card(card) => self.play_card(card, cx),
                Target::Playlist(id) => self.play_list(id, cx),
                Target::Track { track, .. } => self.play_all(vec![track], 0, cx),
                Target::Profile | Target::Create => {}
            },
            Action::EditProfile => self.edit_profile(window, cx),
            Action::NewPlaylist => self.new_playlist(window, cx),
            Action::ImportFolder => self.import_folder(window, cx),
            Action::LoadLink => self.open_link_dialog(window, cx),
            Action::DeletePlaylist(id) => self.forget_playlist(id, cx),
            Action::PickPhoto => self.pick_photo(cx),
            Action::RemovePhoto => self.set_photo(None, cx),
            Action::PlayNext => {
                if let Target::Track { track, queued, .. } = target {
                    // Si ya estaba en la cola, solo cambia de sitio.
                    match queued.and_then(|index| self.queue_place(index, &track.id)) {
                        Some(index) => {
                            let next = self.queue.position() + 1;
                            self.queue.move_to(index, next);
                        }
                        None => self.queue.play_next(track),
                    }
                    self.queue_changed(cx);
                    self.notice(t("Sonará a continuación").into(), cx);
                }
            }
            Action::Enqueue => self.with_songs(target, true, cx, |this, songs, cx| {
                let tracks = songs.tracks;
                let silent = this.queue.current().is_none();
                let text = match tracks.len() {
                    1 => t("Añadida a la cola").into(),
                    count => fill("{count} canciones añadidas a la cola", &[&count]),
                };
                this.queue.append(tracks);
                this.queue_changed(cx);
                this.notice(text, cx);
                if silent {
                    this.jump(0, cx);
                }
            }),
            Action::Favorite => {
                if let Target::Track { track, .. } = &target {
                    self.toggle_favorite(track, cx);
                }
            }
            Action::Save => {
                if let Target::Card(card) = &target {
                    self.toggle_saved(card, cx);
                }
            }
            Action::AddTo(list) => self.with_songs(target, true, cx, move |this, songs, cx| {
                this.add_tracks(list, &songs.tracks, cx);
            }),
            Action::RemoveFromList(list) => {
                if let Target::Track { track, .. } = &target {
                    self.edit_playlist(list, cx, |list| list.remove(&track.id));
                }
            }
            Action::RemoveFromQueue(index) => {
                // La cola pudo avanzar con el menú abierto.
                if let Target::Track { track, .. } = &target
                    && let Some(index) = self.queue_place(index, &track.id)
                {
                    self.queue.remove(index);
                    self.queue_changed(cx);
                }
            }
            Action::Radio => self.with_songs(target, false, cx, |this, songs, cx| {
                if let Some(track) = songs.tracks.into_iter().next() {
                    this.start_radio(track, cx);
                }
            }),
            Action::Open(card) => self.open(Route::Card(card), cx),
            Action::Rename(id) => {
                self.begin_rename(id, window, cx);
            }
            Action::CopyLink => {
                if let Some(address) = address(&target) {
                    cx.write_to_clipboard(ClipboardItem::new_string(address));
                    self.notice(t("Enlace copiado").into(), cx);
                }
            }
            Action::Sleep(None) => {
                self.sleep = None;
                self.notice(t("Temporizador desactivado").into(), cx);
            }
            Action::Sleep(Some(minutes)) => {
                let at = Instant::now() + Duration::from_secs(minutes * 60);
                self.sleep = Some(Sleep::At(at, minutes));
                self.notice(
                    fill("La música se parará en {minutes} minutos", &[&minutes]),
                    cx,
                );
            }
            Action::SleepAtEnd => {
                self.sleep = Some(Sleep::TrackEnd);
                self.notice(t("La música se parará al acabar esta canción").into(), cx);
            }
        }
    }

    // Reproducir sin entrar en la página

    /// Consigue las canciones de lo señalado y sigue con ellas. Si mientras
    /// tanto se pide otra cosa, se olvida de esta. Con `whole` espera a tener
    /// todas; si no, las que falten se indican en [`Songs::more`].
    fn with_songs(
        &mut self,
        target: Target,
        whole: bool,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Songs, &mut Context<Self>) + 'static,
    ) {
        self.fetching = None;
        let card = match target {
            Target::Track { track, .. } => return then(self, vec![track].into(), cx),
            Target::Playlist(id) => {
                let tracks = self.library.playlist(id).map(|list| list.tracks.clone());
                match tracks.filter(|tracks| !tracks.is_empty()) {
                    Some(tracks) => then(self, tracks.into(), cx),
                    None => self.notice(t("Esta lista está vacía").into(), cx),
                }
                return;
            }
            Target::Card(card) => card,
            Target::Profile | Target::Create => return,
        };
        let known = self.known_songs(&card.id).cloned();
        let known = known.filter(|songs| !songs.tracks.is_empty());
        if let Some(songs) = &known
            && !(whole && songs.more.is_some())
        {
            return then(self, songs.clone(), cx);
        }
        self.fetching = Some(card.id.clone());
        let (catalog, wanted) = (self.catalog.clone(), card.clone());
        let work = cx.background_executor().spawn(async move {
            let mut songs = match known {
                Some(songs) => songs,
                None => Songs::of(&catalog.open(&wanted)?, wanted.kind),
            };
            if whole && let Some(token) = songs.more.take() {
                songs.tracks.extend(catalog.rest(&token));
            }
            anyhow::Ok(songs)
        });
        cx.spawn(async move |this, cx| {
            let found = work.await;
            this.update(cx, |this, cx| {
                if this.fetching.as_ref() != Some(&card.id) {
                    return;
                }
                this.fetching = None;
                cx.notify();
                match found {
                    Ok(songs) if songs.tracks.is_empty() => {
                        this.notice(t("No hay canciones que reproducir").into(), cx);
                    }
                    Ok(songs) => then(this, songs, cx),
                    Err(error) => {
                        log::error!("No se pudieron cargar las canciones: {error:#}");
                        this.notice(t("No se pudieron cargar las canciones").into(), cx);
                    }
                }
            })
        })
        .detach();
        cx.notify();
    }

    /// Botón de una tarjeta: la reproduce, o la pausa si ya es la que suena.
    pub fn play_card(&mut self, card: Card, cx: &mut Context<Self>) {
        if self.resume(&card.id, cx) {
            return;
        }
        let id = card.id.clone();
        self.with_songs(Target::Card(card), false, cx, move |this, songs, cx| {
            this.play_all(songs.tracks, 0, cx);
            this.source = Some(id);
            this.fill_queue(songs.more, cx);
        });
    }

    pub fn play_list(&mut self, id: u64, cx: &mut Context<Self>) {
        let source = list_source(id);
        if self.resume(&source, cx) {
            return;
        }
        self.with_songs(Target::Playlist(id), false, cx, move |this, songs, cx| {
            this.play_all(songs.tracks, 0, cx);
            this.source = Some(source);
        });
    }

    /// Pausa o sigue si la cola ya salió de ahí.
    pub fn resume(&mut self, source: &str, cx: &mut Context<Self>) -> bool {
        let same = self.source.as_deref() == Some(source)
            && matches!(self.status.phase, Phase::Playing | Phase::Paused);
        if same {
            self.toggle_play(cx);
        }
        same
    }

    pub fn is_playing_from(&self, source: &str) -> bool {
        self.source.as_deref() == Some(source) && self.status.phase == Phase::Playing
    }

    /// Dónde está ahora una canción de la cola que estaba en `index`.
    pub fn queue_place(&self, index: usize, id: &str) -> Option<usize> {
        let tracks = self.queue.tracks();
        if tracks.get(index).is_some_and(|track| track.id == id) {
            return Some(index);
        }
        let first = self.queue.position() + 1;
        let mut waiting = tracks.iter().skip(first);
        waiting
            .position(|track| track.id == id)
            .map(|at| at + first)
    }

    /// La canción y, detrás, las que se le parecen. Si ya suena no se corta.
    fn start_radio(&mut self, track: Track, cx: &mut Context<Self>) {
        if self.is_current(&track) && self.status.phase == Phase::Playing {
            self.source = None;
            self.new_queue(vec![track], 0);
            self.queue_changed(cx);
        } else {
            self.play_all(vec![track], 0, cx);
        }
        self.add_similar(cx);
        self.notice(t("Radio en marcha").into(), cx);
    }

    /// Para la música si ha llegado la hora pedida.
    pub fn check_sleep(&mut self, cx: &mut Context<Self>) {
        if let Some(Sleep::At(at, _)) = self.sleep
            && Instant::now() >= at
        {
            self.sleep = None;
            self.player.set_paused(true);
            self.notice(t("Temporizador: música en pausa").into(), cx);
        }
    }

    // Vista

    pub fn context_view(
        &self,
        menu: &ContextMenu,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        // El submenú sale por el lado en el que cabe.
        let space = window.viewport_size().width - menu.at.x;
        let right = space > px(WIDTH * 2. + 16.);
        let entries = self.entries(&menu.target).into_iter().enumerate();
        let rows: Vec<AnyElement> = entries
            .map(|(index, entry)| {
                let submenu = match entry.choice {
                    Choice::More(submenu) => Some(submenu),
                    Choice::Do(_) => None,
                };
                let open = submenu.filter(|submenu| menu.open == Some(*submenu));
                // Señalar una fila abre su submenú y cierra el de otra.
                let aim = cx.listener(move |this, over: &bool, _, cx| {
                    if let Some(menu) = &mut this.context
                        && *over
                        && menu.open != submenu
                    {
                        menu.open = submenu;
                        cx.notify();
                    }
                });
                let line = row_with(("context", index), aim)
                    .when(open.is_some(), |row| row.bg(theme::color(theme::MIST)))
                    .child(icon(entry.icon, 17., theme::DEEP))
                    .child(div().flex_1().min_w_0().truncate().child(entry.label))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme::color(theme::DIM))
                            .child(entry.key),
                    )
                    .when(submenu.is_some(), |row| {
                        row.child(icon(Icon::Forward, 14., theme::DIM))
                    })
                    .when_some(open, |row, submenu| {
                        let x = if right { WIDTH - 10. } else { -WIDTH - 2. };
                        row.child(
                            div().absolute().top_0().left_0().child(
                                anchored()
                                    .offset(point(px(x), px(-8.)))
                                    .snap_to_window_with_margin(px(12.))
                                    .child(self.submenu(submenu, &menu.target, cx)),
                            ),
                        )
                    });
                let line = match entry.choice {
                    Choice::Do(action) => line.on_click(cx.listener(move |this, _, window, cx| {
                        this.act(action.clone(), window, cx);
                    })),
                    Choice::More(_) => line,
                };
                div()
                    .when(entry.apart, |group| {
                        group
                            .mt(px(5.))
                            .pt(px(5.))
                            .border_t_1()
                            .border_color(theme::color(theme::RAISED))
                    })
                    .child(line)
                    .into_any_element()
            })
            .collect();
        div()
            .id("context-backdrop")
            .occlude()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .on_any_mouse_down(cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.context = None;
                cx.notify();
            }))
            .child(
                anchored()
                    .position(menu.at)
                    .snap_to_window_with_margin(px(12.))
                    .child(sheet().children(rows)),
            )
    }

    fn submenu(&self, which: Submenu, target: &Target, cx: &mut Context<Self>) -> Div {
        // Dibujo, nombre, qué hace y si ya está elegida.
        let mut choices: Vec<(AnyElement, SharedString, Action, bool)> = Vec::new();
        let picture = |kind| icon(kind, 17., theme::DEEP).into_any_element();
        match which {
            Submenu::Lists => {
                let new = Action::AddTo(None);
                choices.push((picture(Icon::Plus), t("Lista nueva").into(), new, false));
                for list in &self.library.playlists {
                    // Una lista no se añade a sí misma.
                    if matches!(target, Target::Playlist(id) if *id == list.id) {
                        continue;
                    }
                    let there =
                        matches!(target, Target::Track { track, .. } if list.contains(&track.id));
                    choices.push((
                        cover(list, 24., 6.),
                        list.name.clone().into(),
                        Action::AddTo(Some(list.id)),
                        there,
                    ));
                }
            }
            Submenu::Artists => {
                if let Target::Track { track, .. } = target {
                    for artist in artists_of(track) {
                        let name = artist.title.clone().into();
                        choices.push((picture(Icon::Person), name, Action::Open(artist), false));
                    }
                }
            }
            Submenu::Sleep => {
                for minutes in MINUTES {
                    let label = match minutes {
                        60 => t("1 hora").to_owned(),
                        _ => fill("{minutes} minutos", &[&minutes]),
                    };
                    let chosen = matches!(self.sleep, Some(Sleep::At(_, m)) if m == minutes);
                    let action = Action::Sleep(Some(minutes));
                    choices.push((picture(Icon::Moon), label.into(), action, chosen));
                }
                choices.push((
                    picture(Icon::Note),
                    t("Al acabar esta canción").into(),
                    Action::SleepAtEnd,
                    self.sleep == Some(Sleep::TrackEnd),
                ));
                if self.sleep.is_some() {
                    let off = Action::Sleep(None);
                    choices.push((picture(Icon::Close), t("Desactivar").into(), off, false));
                }
            }
        }
        let rows = choices.into_iter().enumerate();
        sheet().child(
            div()
                .id("submenu")
                .flex()
                .flex_col()
                .max_h(px(340.))
                .overflow_y_scroll()
                .children(rows.map(|(index, (picture, label, action, chosen))| {
                    let picture = div()
                        .flex()
                        .flex_none()
                        .justify_center()
                        .w(px(24.))
                        .child(picture);
                    row(("choice", index))
                        .child(picture)
                        .child(div().flex_1().min_w_0().truncate().child(label))
                        .when(chosen, |row| row.child(icon(Icon::Check, 16., theme::DEEP)))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.act(action.clone(), window, cx);
                        }))
                })),
        )
    }
}

pub fn list_source(id: u64) -> String {
    format!("list-{id}")
}

fn artists_of(track: &Track) -> Vec<Card> {
    let artists = track.artists.iter();
    artists
        .filter_map(|artist| card_to(CardKind::Artist, artist))
        .collect()
}

fn sheet() -> Div {
    div()
        .occlude()
        .w(px(WIDTH))
        .p(px(6.))
        .rounded(px(16.))
        .bg(theme::color(theme::PANEL))
        .border_2()
        .border_color(theme::color(theme::GLOW))
        .shadow_lg()
}

fn row(id: (&'static str, usize)) -> Stateful<Div> {
    row_with(id, |_, _, _| {})
}

/// Una fila que además quiere saber del paso del ratón.
fn row_with(
    id: (&'static str, usize),
    also: impl Fn(&bool, &mut gpui::Window, &mut gpui::App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .gap_3()
        .h(px(ROW))
        .px_3()
        .rounded(px(10.))
        .cursor_pointer()
        .lit_and(|el, amount| el.bg(theme::tint(theme::MIST, amount)), also)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_match_what_they_point_to() {
        let link = |kind, id: &str| {
            address(&Target::Card(Card {
                kind,
                id: id.into(),
                title: String::new(),
                subtitle: String::new(),
                artwork: None,
            }))
            .unwrap()
        };
        assert!(link(CardKind::Playlist, "VLPL1").ends_with("/playlist?list=PL1"));
        assert!(link(CardKind::Artist, "UC1").ends_with("/channel/UC1"));
        assert!(link(CardKind::Album, "MPRE1").ends_with("/browse/MPRE1"));
    }
}
