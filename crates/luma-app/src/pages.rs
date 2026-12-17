//! Contenido principal: inicio, búsqueda, álbum, lista, artista y biblioteca.

use crate::{
    artist::BANNER,
    assets::Icon,
    context::{Target, card_to, list_source},
    home::tracks_of,
    hover::Lit,
    luma::{Content, Luma, Route, Slider},
    theme::{self, px},
    widgets::{
        artwork, explicit_mark, fading, gradient, icon, icon_button, round_play, row_button,
        text_button,
    },
};
use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, MouseButton, MouseDownEvent, SharedString,
    Stateful, canvas, div, linear_color_stop, linear_gradient, prelude::*, retain_all,
};
use luma_core::i18n::t;
use luma_core::{
    audio::Phase,
    model::{Card, CardKind, Header, Item, Shelf, Track, clock},
};
use std::time::{Duration, Instant};

/// Alto de la barra de filtros.
const FILTER_BAR: f32 = 66.;
/// Ancho de la columna de números de una lista.
const NUMBER: f32 = 28.;
const BAR_MARGIN: f32 = 8.;
/// Lo que tarda en irse la barra de desplazamiento.
const SCROLLBAR: Duration = Duration::from_millis(900);

impl Luma {
    pub fn page(&self, cx: &mut Context<Self>) -> AnyElement {
        let body = match &self.content {
            Content::Loading => notice(t("Cargando…")),
            Content::Failed(error) => notice(error).child(
                text_button("retry", t("Reintentar"))
                    .on_click(cx.listener(|this, _, _, cx| this.load(cx))),
            ),
            Content::Page(page) => {
                let artist = match &self.route {
                    Route::Card(card) if card.kind == CardKind::Artist => Some(card),
                    _ => None,
                };
                let start = match (artist, &page.header) {
                    (Some(card), Some(_)) => self.artist_page(card, page, cx),
                    (_, header) => column()
                        .children(
                            header
                                .as_ref()
                                .map(|h| self.page_header(h, page.songs(), cx)),
                        )
                        .children(
                            page.shelves
                                .iter()
                                .enumerate()
                                .map(|(i, shelf)| self.shelf(i, shelf, cx)),
                        ),
                };
                start.when(page.more.is_some(), |column| {
                    let label = if self.loading_more {
                        t("Cargando…")
                    } else {
                        t("Mostrar más")
                    };
                    column.child(
                        div().flex().child(
                            text_button("more", label)
                                .on_click(cx.listener(|this, _, _, cx| this.load_more(cx))),
                        ),
                    )
                })
            }
            Content::Search(results) => self.search_results(results, cx),
            Content::Library => self.library_page(cx),
            Content::Home => self.home_page(cx),
            Content::Profile => self.profile_page(cx),
            Content::Favorites => self.favorites_page(cx),
            Content::Playlist(id) => self.playlist_page(*id, cx),
            Content::Settings => self.settings_page(cx),
            Content::Help => self.help_page(),
        };
        let offset = -self.scroll.offset().y / px(1.);
        // Los filtros de una búsqueda se quedan fijos arriba.
        let filters = self.search_filters(cx);
        let scrolled = self.note_scroll(offset, cx);
        div()
            .relative()
            .size_full()
            .child(
                div()
                    // Al cambiar de página se liberan sus carátulas.
                    .image_cache(retain_all(("page-images", self.visit)))
                    .id(("page", self.visit))
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .px_6()
                    .pt(px(if filters.is_some() { FILTER_BAR } else { 20. }))
                    .pb_8()
                    .child(body),
            )
            .children(filters.map(|filters| self.filter_bar(offset, filters, cx)))
            .children(self.sticky_title(offset, cx))
            .child(self.scrollbar(offset, scrolled, cx))
            .into_any_element()
    }

    /// Filtros de la página; al bajar, su fondo aparece poco a poco. Si no
    /// caben, se difuminan en el borde, junto a una flecha para ver más.
    fn filter_bar(&self, offset: f32, filters: Stateful<Div>, cx: &mut Context<Self>) -> Div {
        let handle = &self.filters_place;
        let (place, end) = (handle.offset().x.abs(), handle.max_offset().x.abs());
        let covered = offset > 6.;
        let back = theme::color(if covered { 0xd7f2fb } else { theme::PANEL });
        let edge = |forward: bool, cx: &mut Context<Self>| {
            let more = if forward {
                place + px(2.) < end
            } else {
                place > px(2.)
            };
            let (id, kind, label) = if forward {
                ("filters-next", Icon::Forward, t("Más filtros"))
            } else {
                ("filters-back", Icon::Back, t("Filtros anteriores"))
            };
            let handle = handle.clone();
            let arrow = icon_button(id, kind, label)
                .bg(theme::color(theme::PANEL))
                .border_2()
                .border_color(theme::color(theme::GLOW))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.glide_shelf(handle.clone(), forward, cx);
                }));
            more.then(|| {
                let clear = gpui::Hsla {
                    a: 0.,
                    ..back.into()
                };
                let side = div()
                    .absolute()
                    .top(px(8.))
                    .bottom(px(8.))
                    .w(px(96.))
                    .flex()
                    .items_center()
                    .bg(linear_gradient(
                        if forward { 90. } else { 270. },
                        linear_color_stop(clear, 0.),
                        linear_color_stop(back, 0.55),
                    ));
                if forward {
                    side.right_0().justify_end().pr(px(12.)).child(arrow)
                } else {
                    side.left_0().pl(px(12.)).child(arrow)
                }
            })
        };
        div()
            .absolute()
            .top_0()
            .left_0()
            .w_full()
            .child(fading("filter-veil", covered, 400, |shown| {
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .rounded_t(px(16.))
                    .bg(gradient(0xc4ecfa, 0xeaf8fd))
                    .border_b_2()
                    .border_color(theme::color(theme::GLOW))
                    .opacity(shown)
            }))
            .child(
                div()
                    .id("filter-bar")
                    .relative()
                    // Tapa las tarjetas de debajo, pero deja pasar la rueda.
                    .block_mouse_except_scroll()
                    .py(px(12.))
                    .child(filters),
            )
            .children(edge(false, cx))
            .children(edge(true, cx))
    }

    /// Nombre de la página y desde dónde hay que enseñarlo arriba.
    fn title_below(&self) -> Option<(String, f32)> {
        match &self.content {
            Content::Page(page) => {
                let title = page.header.as_ref()?.title.clone();
                let artist =
                    matches!(&self.route, Route::Card(card) if card.kind == CardKind::Artist);
                Some((title, if artist { BANNER + 40. } else { 170. }))
            }
            Content::Profile => Some((self.profile_name(), self.profile_banner_height() - 30.)),
            Content::Favorites => Some((t("Canciones favoritas").into(), 250.)),
            Content::Playlist(id) => Some((self.library.playlist(*id)?.name.clone(), 250.)),
            _ => None,
        }
    }

    /// Las canciones que reproduce el botón grande de la página.
    pub fn page_songs(&self) -> Vec<Track> {
        match &self.content {
            Content::Page(page) => page.songs(),
            Content::Favorites => self.library.favorites.clone(),
            Content::Playlist(id) => self
                .library
                .playlist(*id)
                .map(|list| list.tracks.clone())
                .unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    /// De dónde salen las canciones de esta página.
    pub fn page_source(&self) -> Option<String> {
        match &self.route {
            Route::Card(card) => Some(card.id.clone()),
            Route::Favorites => Some("favorites".into()),
            Route::Playlist(id) => Some(list_source(*id)),
            _ => None,
        }
    }

    pub fn is_playing_page(&self) -> bool {
        self.page_source()
            .is_some_and(|source| self.is_playing_from(&source))
    }

    /// Reproduce la página entera, o la pausa si ya es la que suena.
    pub fn play_page(&mut self, cx: &mut Context<Self>) {
        if self
            .page_source()
            .is_some_and(|source| self.resume(&source, cx))
        {
            return;
        }
        let tracks = self.page_songs();
        if !tracks.is_empty() {
            self.play_here(tracks, 0, cx);
        }
    }

    /// Reproduce canciones de esta página, para que su botón lo refleje.
    pub fn play_here(&mut self, tracks: Vec<Track>, start: usize, cx: &mut Context<Self>) {
        let more = self.rest_of_page(&tracks);
        self.play_all(tracks, start, cx);
        self.source = self.page_source();
        self.fill_queue(more, cx);
    }

    /// Cabecera pequeña que releva a la grande cuando deja de verse.
    fn sticky_title(
        &self,
        offset: f32,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let (title, from) = self.title_below()?;
        let play = (!self.page_songs().is_empty()).then(|| {
            round_play("sticky-play", 40., self.is_playing_page())
                .on_click(cx.listener(|this, _, _, cx| this.play_page(cx)))
        });
        Some(fading(
            ("sticky", self.visit),
            offset > from,
            220,
            move |shown| {
                div()
                    .id("sticky-bar")
                    .absolute()
                    .top_0()
                    .left_0()
                    .w_full()
                    .h(px(62.))
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_6()
                    .rounded_t(px(16.))
                    .bg(gradient(0xc4ecfa, 0xeaf8fd))
                    .border_b_2()
                    .border_color(theme::color(theme::GLOW))
                    .opacity(shown)
                    .block_mouse_except_scroll()
                    .children(play)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_xl()
                            .font_weight(FontWeight::BOLD)
                            .child(title),
                    )
            },
        ))
    }

    /// Dice si se está desplazando la página o se dejó de hacer hace nada.
    fn note_scroll(&self, offset: f32, cx: &mut Context<Self>) -> bool {
        let (last, _, waiting) = self.scrolled.get();
        if (last - offset).abs() < 0.5 {
            return waiting;
        }
        self.scrolled.set((offset, Instant::now(), true));
        if !waiting {
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(SCROLLBAR).await;
                    let done = this.update(cx, |this, cx| {
                        let (offset, at, _) = this.scrolled.get();
                        let done = at.elapsed() >= SCROLLBAR;
                        if done {
                            this.scrolled.set((offset, at, false));
                            cx.notify();
                        }
                        done
                    });
                    if done.unwrap_or(true) {
                        return;
                    }
                }
            })
            .detach();
        }
        true
    }

    /// Barra fina a la derecha: se ve al desplazar la página o al señalarla.
    fn scrollbar(
        &self,
        offset: f32,
        scrolled: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let height = self.scroll.bounds().size.height / px(1.);
        let hidden = self.scroll.max_offset().y.abs() / px(1.);
        let dragged = matches!(self.drag, Some((Slider::Page, _)));
        let shown = hidden > 1. && (scrolled || dragged || self.pointed_bar);
        let rail = (height - 2. * BAR_MARGIN).max(1.);
        let thumb = (rail * height / (height + hidden)).max(36.).min(rail);
        let top = (rail - thumb) * (offset / hidden.max(1.)).clamp(0., 1.);
        let wide = dragged || self.pointed_bar;
        let place = self.page_bar.clone();
        div()
            .id("page-bar")
            .absolute()
            .right_0()
            .top(px(BAR_MARGIN))
            .bottom(px(BAR_MARGIN))
            .w(px(12.))
            .when(hidden > 1., |bar| {
                bar.block_mouse_except_scroll()
                    .on_hover(cx.listener(|this, over: &bool, _, cx| {
                        this.pointed_bar = *over;
                        cx.notify();
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event: &MouseDownEvent, _, cx| {
                            this.begin_drag(Slider::Page, event.position, cx);
                        }),
                    )
            })
            .child(
                canvas(move |area, _, _| place.place(area), |_, (), _, _| {})
                    .absolute()
                    .size_full(),
            )
            .child(fading(
                ("page-thumb", self.visit),
                shown,
                250,
                move |shown| {
                    div()
                        .absolute()
                        .top(px(top))
                        .right(px(3.))
                        .w(px(if wide { 7. } else { 5. }))
                        .h(px(thumb))
                        .rounded_full()
                        .bg(theme::color(theme::GLOW))
                        .opacity(shown * 0.8)
                },
            ))
    }

    fn page_header(&self, header: &Header, tracks: Vec<Track>, cx: &mut Context<Self>) -> Div {
        let round = matches!(&self.route, Route::Card(card) if card.kind == CardKind::Artist);
        let side = 176.;
        let card = match &self.route {
            // La tarjeta de origen puede venir incompleta: manda la cabecera.
            Route::Card(card) => Some(Target::Card(Card {
                title: header.title.clone(),
                subtitle: header.subtitle.clone(),
                artwork: header.artwork.clone(),
                ..card.clone()
            })),
            _ => None,
        };
        div()
            .flex()
            .items_center()
            .gap_6()
            .child(artwork(
                header.artwork.as_deref(),
                side,
                if round { side / 2. } else { 12. },
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .line_clamp(2)
                            .text_3xl()
                            .font_weight(FontWeight::BOLD)
                            .child(header.title.clone()),
                    )
                    .child(
                        div()
                            .line_clamp(2)
                            .text_color(theme::color(theme::DIM))
                            .child(header.subtitle.clone()),
                    )
                    .child(self.page_actions(tracks, card, cx).pt_3()),
            )
    }

    /// Reproducir, mezclar, guardar, añadir y el resto en «···».
    pub fn page_actions(
        &self,
        tracks: Vec<Track>,
        target: Option<Target>,
        cx: &mut Context<Self>,
    ) -> Div {
        let save = match &target {
            Some(Target::Card(card)) => {
                let saved = self.library.is_saved(&card.id);
                let label = match (card.kind == CardKind::Artist, saved) {
                    (true, true) => t("Siguiendo"),
                    (true, false) => t("Seguir"),
                    (false, true) => t("En tu biblioteca"),
                    (false, false) => t("Guardar"),
                };
                let card = card.clone();
                Some(
                    text_button("save", label)
                        .when(saved, |button| {
                            button
                                .border_color(theme::color(theme::GLOW))
                                .text_color(theme::color(theme::DEEP))
                        })
                        .on_click(cx.listener(move |this, _, _, cx| this.toggle_saved(&card, cx))),
                )
            }
            _ => None,
        };
        self.play_buttons(&tracks, cx)
            .children(save)
            .when(!tracks.is_empty(), |row| {
                row.child(
                    icon_button("add-all", Icon::Plus, t("Añadir a una lista")).on_click(
                        cx.listener(move |this, event: &ClickEvent, _, cx| {
                            this.choose_playlist(tracks.clone(), event.position(), cx);
                        }),
                    ),
                )
            })
            .when_some(target, |row, target| {
                row.child(
                    icon_button("page-more", Icon::More, t("Más opciones")).on_click(cx.listener(
                        move |this, event: &ClickEvent, window, cx| {
                            this.open_context(target.clone(), event.position(), window, cx);
                        },
                    )),
                )
            })
    }

    /// Las canciones se listan; lo demás se muestra como carátulas.
    fn shelf(&self, index: usize, shelf: &Shelf, cx: &mut Context<Self>) -> Div {
        let tracks = tracks_of(&shelf.items);
        let only_cards = tracks.is_empty();
        if only_cards && !shelf.title.is_empty() {
            return self.carousel(index, shelf, cx);
        }
        let cards: Vec<&Card> = cards_of(&shelf.items);
        let scope = format!("shelf-{index}");
        section(&shelf.title)
            .when(!only_cards, |s| {
                s.child(self.track_list(&scope, &tracks, cx))
            })
            .when(!cards.is_empty(), |s| {
                s.child(self.card_grid(&scope, cards, cx))
            })
    }

    pub fn library_page(&self, cx: &mut Context<Self>) -> Div {
        let library = &self.library;
        let empty = library.saved.is_empty()
            && library.favorites.is_empty()
            && library.recent.is_empty()
            && library.playlists.is_empty();
        column()
            .when(empty, |c| {
                c.child(notice(t(
                    "Aquí verás tus canciones favoritas y lo que guardes.",
                )))
            })
            .when(!library.playlists.is_empty(), |c| {
                c.child(section(t("Tus listas")).child(self.playlist_cards(cx)))
            })
            .when(!library.saved.is_empty(), |c| {
                let cards = library.saved.iter().collect();
                c.child(section(t("Guardado")).child(self.card_grid("saved", cards, cx)))
            })
            .when(!library.favorites.is_empty(), |c| {
                let list = self.track_list("favorites", &library.favorites, cx);
                c.child(section(t("Favoritas")).child(list))
            })
            .when(!library.recent.is_empty(), |c| {
                let list = self.track_list("recent", &library.recent, cx);
                c.child(section(t("Escuchado hace poco")).child(list))
            })
    }

    pub fn card_grid(&self, scope: &str, cards: Vec<&Card>, cx: &mut Context<Self>) -> Div {
        let items: Vec<Item> = cards.into_iter().cloned().map(Item::Card).collect();
        div()
            .flex()
            .flex_wrap()
            .gap_2()
            .children(self.item_cards(scope, &items, cx))
    }

    /// `buttons` son los que aparecen al señalar una fila, sin el corazón.
    pub fn track_heading(&self, buttons: f32) -> Div {
        let name = |text: &'static str| div().child(text);
        div()
            .flex()
            .items_center()
            .gap_3()
            .px_2()
            .pb_2()
            .mb_1()
            .border_b_2()
            .border_color(theme::color(theme::RAISED))
            .text_size(px(13.))
            .text_color(theme::color(theme::DIM))
            .child(name("#").flex_none().w(px(NUMBER)).text_center())
            .child(name(t("Título")).flex_1())
            .when(!self.narrow, |row| row.child(name(t("Álbum")).w(px(180.))))
            .child(div().flex_none().w(px(48. + 36. * buttons)))
            .child(name(t("Duración")).w(px(64.)).text_right())
    }

    pub fn track_list(&self, scope: &str, tracks: &[Track], cx: &mut Context<Self>) -> Div {
        // Compartida por todas las filas: pulsar una reproduce la lista entera.
        let list: std::rc::Rc<[Track]> = tracks.into();
        div()
            .flex()
            .flex_col()
            .children((0..tracks.len()).map(|index| {
                let list = list.clone();
                self.track_row(scope, index + 1, &tracks[index], None, cx)
                    .id(SharedString::from(format!("{scope}-track-{index}")))
                    .lit_and(
                        |row, amount| row.bg(theme::veil_at(amount)),
                        self.on_aim(&tracks[index], cx),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if matches!(this.route, Route::Search { .. }) {
                            // Detrás van parecidas, no los demás resultados.
                            this.play_all(vec![list[index].clone()], 0, cx);
                        } else {
                            this.play_here(list.to_vec(), index, cx);
                        }
                    }))
            }))
    }

    /// En una lista propia lleva además el botón de quitarla.
    pub fn track_row(
        &self,
        scope: &str,
        number: usize,
        track: &Track,
        playlist: Option<u64>,
        cx: &mut Context<Self>,
    ) -> Div {
        let current = self.is_current(track);
        let liked = self.library.is_favorite(&track.id);
        let name = |part: &str| SharedString::from(format!("{scope}-{part}-{}", track.id));
        let (to_like, to_add) = (track.clone(), track.clone());
        let target = Target::Track {
            track: track.clone(),
            playlist,
            queued: None,
        };
        let to_remove = track.id.clone();
        let group = name("row");
        let album = track.album.as_ref().map(|album| {
            let card = card_to(CardKind::Album, album);
            self.link(name("album"), album.name.clone(), card, cx)
                .min_w_0()
                .truncate()
        });
        let playing = current && self.status.phase == Phase::Playing;
        // El número deja paso al botón al señalar la fila.
        let place = div()
            .id(name("number"))
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(NUMBER))
            .text_color(theme::color(theme::DIM))
            .child(
                div()
                    .group_hover(group.clone(), |style| style.invisible())
                    .map(|place| {
                        if playing {
                            place.child(icon(Icon::Volume, 18., theme::DEEP))
                        } else {
                            place.child(number.to_string())
                        }
                    }),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .invisible()
                    .group_hover(group.clone(), |style| style.visible())
                    .child(icon(
                        if playing { Icon::Pause } else { Icon::Play },
                        17.,
                        theme::DEEP,
                    )),
            )
            .when(current, |place| {
                place.on_click(cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.toggle_play(cx);
                }))
            });
        div()
            .group(group.clone())
            .flex()
            .items_center()
            .gap_3()
            .h(px(54.))
            .px_2()
            .rounded_lg()
            .cursor_pointer()
            .on_mouse_down(MouseButton::Right, self.on_context(target.clone(), cx))
            .child(place)
            .child(artwork(track.artwork.as_deref(), 40., 6.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .when(current, |title| title.text_color(theme::color(theme::DEEP)))
                            .child(track.title.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .when(track.explicit, |line| line.child(explicit_mark()))
                            .child(self.artist_links(name("artist"), track, cx))
                            .text_size(px(13.))
                            .text_color(theme::color(theme::DIM))
                            .group_hover(group.clone(), |style| {
                                style.text_color(theme::color(theme::TEXT))
                            }),
                    ),
            )
            .when(!self.narrow, |row| {
                row.child(
                    div()
                        .flex()
                        .flex_none()
                        .w(px(180.))
                        .text_color(theme::color(theme::DIM))
                        .group_hover(group.clone(), |style| {
                            style.text_color(theme::color(theme::TEXT))
                        })
                        .children(album),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_none()
                    .invisible()
                    .group_hover(group.clone(), |style| style.visible())
                    .child(
                        row_button(
                            name("add"),
                            Icon::Plus,
                            t("Añadir a una lista"),
                            theme::TEXT,
                        )
                        .on_click(cx.listener(
                            move |this, event: &ClickEvent, _, cx| {
                                cx.stop_propagation();
                                this.choose_playlist(vec![to_add.clone()], event.position(), cx);
                            },
                        )),
                    )
                    .child(
                        row_button(name("more"), Icon::More, t("Más opciones"), theme::TEXT)
                            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                                cx.stop_propagation();
                                this.open_context(target.clone(), event.position(), window, cx);
                            })),
                    )
                    .when_some(playlist, |buttons, list| {
                        buttons.child(
                            row_button(
                                name("remove"),
                                Icon::Close,
                                t("Quitar de esta lista"),
                                theme::TEXT,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.edit_playlist(list, cx, |list| list.remove(&to_remove));
                                },
                            )),
                        )
                    }),
            )
            .child(
                div()
                    .when(!liked, |button| {
                        button
                            .invisible()
                            .group_hover(group, |style| style.visible())
                    })
                    .child(
                        row_button(
                            name("like"),
                            if liked { Icon::HeartFull } else { Icon::Heart },
                            t("Favorita"),
                            if liked { theme::DEEP } else { theme::TEXT },
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.toggle_favorite(&to_like, cx);
                        })),
                    ),
            )
            .child(
                div()
                    .w(px(64.))
                    .text_right()
                    .text_color(theme::color(theme::DIM))
                    .child(track.seconds.map(clock).unwrap_or_default()),
            )
    }
}

/// Enlaces dentro de una línea de texto.
impl Luma {
    /// Se subraya al señalarlo si lleva a algún sitio.
    pub fn link(
        &self,
        id: impl Into<gpui::ElementId>,
        text: impl Into<SharedString>,
        card: Option<Card>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let link = div().id(id).child(text.into());
        let Some(card) = card else { return link };
        link.cursor_pointer()
            .hover(|style| style.underline())
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.open(Route::Card(card.clone()), cx);
            }))
    }

    /// Los artistas de una canción, cada uno con su enlace.
    pub fn artist_links(
        &self,
        id: impl Into<SharedString>,
        track: &Track,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = id.into();
        let last = track.artists.len().saturating_sub(1);
        let links = track.artists.iter().enumerate().map(|(index, artist)| {
            let card = card_to(CardKind::Artist, artist);
            let key = SharedString::from(format!("{id}-{index}"));
            let link = self.link(key, artist.name.clone(), card, cx);
            if index == last {
                // Si no caben todos se recorta el último.
                div().min_w_0().flex().child(link.min_w_0().truncate())
            } else {
                div().flex().flex_none().child(link).child(", ")
            }
        });
        div()
            .flex()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .children(links.collect::<Vec<_>>())
    }
}

pub fn cards_of(items: &[Item]) -> Vec<&Card> {
    items
        .iter()
        .filter_map(|item| match item {
            Item::Card(card) => Some(card),
            Item::Track(_) => None,
        })
        .collect()
}

pub fn column() -> Div {
    div().flex().flex_col().gap_8()
}

pub fn section(title: &str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .when(!title.is_empty(), |section| {
            section.child(
                div()
                    .text_xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title.to_owned()),
            )
        })
}

pub fn notice(message: &str) -> Div {
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap_3()
        .py_6()
        .text_color(theme::color(theme::DIM))
        .child(message.to_owned())
}
