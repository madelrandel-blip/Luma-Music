//! Inicio: accesos rápidos, destacado y estanterías.

use crate::{
    assets::Icon,
    context::Target,
    hover::Lit,
    luma::{Luma, Route, Side},
    theme::{self, px},
    widgets::{artwork, fading, gradient, round_play, row_button, text_button},
};
use gpui::{
    App, Context, Div, FontWeight, MouseButton, ScrollHandle, SharedString, Stateful, Window, div,
    point, prelude::*, relative,
};
use luma_core::i18n::t;
use luma_core::{
    audio::Phase,
    model::{Card, CardKind, Item, Shelf, Track},
};
use std::{
    rc::Rc,
    time::{Duration, Instant},
};

pub const CARD: f32 = 150.;
const QUICK: usize = 8;
/// Segundos que tarda una estantería en desplazarse.
const GLIDE: f32 = 0.35;

impl Luma {
    /// Todo lo que sale aquí lo elige Luma con lo que escucha el usuario.
    pub fn home_page(&self, cx: &mut Context<Self>) -> Div {
        let mut shelves: Vec<&Shelf> = self.mixes.iter().collect();
        // Lo propio se alterna con lo que está por descubrir.
        for at in 0..self.because.len().max(self.mine.len()) {
            shelves.extend(self.because.get(at));
            shelves.extend(self.mine.get(at));
        }
        let mut rest = shelves.into_iter().enumerate();
        // La primera estantería comparte fila con el destacado.
        let first = rest.next();

        div()
            .flex()
            .flex_col()
            .gap_8()
            .child(self.quick_access(cx))
            .child(
                div()
                    .flex()
                    .gap_6()
                    .child(self.highlight(cx))
                    .children(first.map(|(index, shelf)| {
                        self.carousel(index, shelf, cx)
                            .min_w_0()
                            .when(!self.narrow, |shelf| shelf.flex_1())
                    })),
            )
            .children(rest.map(|(index, shelf)| self.carousel(index, shelf, cx)))
            .when_some(self.home_error.clone(), |page, error| {
                page.child(
                    div().flex().items_center().gap_3().child(error).child(
                        text_button("home-retry", t("Reintentar"))
                            .on_click(cx.listener(|this, _, _, cx| this.recommend(cx))),
                    ),
                )
            })
    }

    /// Lo último que escuchaste y lo guardado; si falta, mezclas.
    fn quick_access(&self, cx: &mut Context<Self>) -> Div {
        let recent = self.library.recent.iter().take(5).cloned().map(Item::Track);
        let saved = self.library.saved.iter().cloned().map(Item::Card);
        let suggested = self.mixes.iter().flat_map(|shelf| &shelf.items).cloned();
        let mut items: Vec<Item> = Vec::new();
        for item in recent.chain(saved).chain(suggested) {
            if items.len() == QUICK {
                break;
            }
            if !items.contains(&item) {
                items.push(item);
            }
        }
        let mut tiles = items
            .into_iter()
            .enumerate()
            .map(|(index, item)| self.quick_tile(index, item, cx));
        let columns = if self.narrow { 2 } else { 4 };
        let mut rows: Vec<Vec<Stateful<Div>>> = Vec::new();
        loop {
            let row: Vec<_> = tiles.by_ref().take(columns).collect();
            if row.is_empty() {
                break;
            }
            rows.push(row);
        }
        let row = |tiles: Vec<Stateful<Div>>| {
            let missing = columns - tiles.len();
            div()
                .flex()
                .gap_2()
                .children(tiles)
                // Mantiene el ancho de columna cuando la fila no está llena.
                .children((0..missing).map(|_| div().flex_1()))
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .children(rows.into_iter().map(row))
    }

    fn quick_tile(&self, index: usize, item: Item, cx: &mut Context<Self>) -> Stateful<Div> {
        let (title, art) = match &item {
            Item::Track(track) => (track.title.clone(), track.artwork.clone()),
            Item::Card(card) => (card.title.clone(), card.artwork.clone()),
        };
        let current = matches!(&item, Item::Track(track) if self.is_current(track));
        let menu = self.on_context(Target::item(&item), cx);
        let key = SharedString::from(format!("quick-{index}"));
        let play = match &item {
            Item::Card(card) => Some(self.card_play(&key, card, 34., cx)),
            Item::Track(_) => None,
        };
        div()
            .id(("quick", index))
            .relative()
            .on_mouse_down(MouseButton::Right, menu)
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap_2()
            .h(px(52.))
            .p(px(3.))
            .pr_2()
            .rounded(px(12.))
            .cursor_pointer()
            .bg(gradient(theme::PANEL, theme::SCAN))
            .border_2()
            .border_color(theme::color(theme::RAISED))
            .lit_and(
                |el, amount| {
                    el.border_color(theme::mix(theme::RAISED, theme::GLOW, amount))
                        .shadow(crate::widgets::glow_at(amount))
                },
                self.on_card_hover(key, &item, cx),
            )
            .child(artwork(art.as_deref(), 42., 8.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .line_clamp(2)
                    .line_height(relative(1.15))
                    .font_weight(FontWeight::SEMIBOLD)
                    .when(current, |title| title.text_color(theme::color(theme::DEEP)))
                    .child(title),
            )
            .children(play)
            .on_click(cx.listener(move |this, _, _, cx| match &item {
                Item::Track(track) => this.play_recent(&track.id, cx),
                Item::Card(card) => this.open(Route::Card(card.clone()), cx),
            }))
    }

    /// Tarjeta grande: retomar lo que sonaba o empezar a buscar.
    fn highlight(&self, cx: &mut Context<Self>) -> Div {
        let track = self.queue.current().cloned();
        let playing = self.status.phase == Phase::Playing;
        let (heading, title, detail) = match &track {
            Some(track) => (
                t("Sigue escuchando"),
                track.title.clone(),
                track.artist_line(),
            ),
            None => (
                t("¡Comencemos!"),
                t("Encuentra tu primera canción").to_owned(),
                t("Busca por artista, disco o título.").to_owned(),
            ),
        };
        let action = match (&track, playing) {
            (None, _) => t("Buscar"),
            (Some(_), true) => t("Pausar"),
            (Some(_), false) => t("Reproducir"),
        };
        let has_track = track.is_some();
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(relative(if self.narrow { 1. } else { 0.4 }))
            .gap_3()
            .child(shelf_title(heading))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .gap_3()
                    .p_5()
                    .h(px(CARD + 56.))
                    .rounded(px(18.))
                    .bg(gradient(0x1597c9, 0x08749d))
                    .text_color(theme::color(theme::WHITE))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .line_clamp(3)
                                    .text_xl()
                                    .line_height(relative(1.15))
                                    .font_weight(FontWeight::BOLD)
                                    .child(title),
                            )
                            .child(div().pt_1().line_clamp(2).child(detail))
                            .child(
                                div().flex().gap_2().mt_auto().child(
                                    text_button("highlight-play", action)
                                        .text_color(theme::color(theme::DEEP))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            if has_track {
                                                this.toggle_play(cx);
                                            } else {
                                                this.focus_search(window, cx);
                                            }
                                        })),
                                ),
                            ),
                    )
                    .children(track.map(|track| artwork(track.artwork.as_deref(), 116., 12.))),
            )
    }

    /// Estantería de una sola fila que se desplaza en horizontal.
    pub fn carousel(&self, index: usize, shelf: &Shelf, cx: &mut Context<Self>) -> Div {
        let handle = self
            .carousels
            .borrow_mut()
            .entry(index)
            .or_default()
            .clone();
        let place = handle.offset().x.abs();
        let pointed = self.pointed_shelf == Some(index);
        // Las flechas salen en los bordes al señalar la estantería, solo hacia
        // donde queda algo por ver.
        let arrow = |kind, label, forward: bool, cx: &mut Context<Self>| {
            let handle = handle.clone();
            let more = if forward {
                place + px(2.) < handle.max_offset().x.abs()
            } else {
                place > px(2.)
            };
            let button = row_button((label, index), kind, label, theme::DEEP)
                .bg(theme::color(theme::PANEL))
                .border_2()
                .border_color(theme::color(theme::GLOW))
                .shadow_lg()
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.glide_shelf(handle.clone(), forward, cx);
                }));
            fading(
                ("shelf-arrow", index * 2 + usize::from(forward)),
                pointed && more,
                180,
                move |shown| {
                    div()
                        .absolute()
                        .top(px(CARD / 2. - 12.))
                        .map(|place| {
                            if forward {
                                place.right(px(2.))
                            } else {
                                place.left(px(2.))
                            }
                        })
                        .opacity(shown)
                        .child(button)
                },
            )
        };
        let scope = format!("carousel-{index}");
        div()
            .flex()
            .flex_col()
            .gap_3()
            .when(!shelf.title.is_empty(), |section| {
                section.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(shelf_title(&shelf.title).flex_1().min_w_0().truncate())
                        .child(self.show_all(("shelf-all", index), shelf, cx)),
                )
            })
            .child(
                div()
                    .id(("shelf-area", index))
                    .relative()
                    .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                        if *over {
                            this.pointed_shelf = Some(index);
                        } else if this.pointed_shelf == Some(index) {
                            this.pointed_shelf = None;
                        }
                        cx.notify();
                    }))
                    .child(
                        div()
                            .id(("carousel", index))
                            .flex()
                            .gap_2()
                            .overflow_x_scroll()
                            // La rueda vertical sigue moviendo la página.
                            .restrict_scroll_to_axis()
                            .track_scroll(&handle)
                            .children(self.item_cards(&scope, &shelf.items, cx)),
                    )
                    .child(arrow(Icon::Back, t("Retroceder"), false, cx))
                    .child(arrow(Icon::Forward, t("Avanzar"), true, cx)),
            )
    }

    /// Desplaza una estantería casi una pantalla, con suavidad.
    pub fn glide_shelf(&mut self, handle: ScrollHandle, forward: bool, cx: &mut Context<Self>) {
        let step = handle.bounds().size.width * if forward { -0.8 } else { 0.8 };
        let from = handle.offset().x;
        let to = (from + step).clamp(-handle.max_offset().x.abs(), px(0.));
        let start = Instant::now();
        cx.spawn(async move |this, cx| {
            loop {
                let time = (start.elapsed().as_secs_f32() / GLIDE).min(1.);
                let eased = 1. - (1. - time).powi(3);
                handle.set_offset(point(from + (to - from) * eased, px(0.)));
                if this.update(cx, |_, cx| cx.notify()).is_err() || time >= 1. {
                    return;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(12))
                    .await;
            }
        })
        .detach();
    }

    fn on_card_hover(
        &self,
        key: SharedString,
        item: &Item,
        cx: &mut Context<Self>,
    ) -> impl Fn(&bool, &mut Window, &mut App) + 'static + use<> {
        let this = cx.weak_entity();
        let item = item.clone();
        move |over, _, cx| {
            let _ = this.update(cx, |this, cx| {
                this.aim(&item, *over, cx);
                if *over {
                    this.pointed_card = Some(key.clone());
                } else if this.pointed_card.as_ref() == Some(&key) {
                    this.pointed_card = None;
                }
                cx.notify();
            });
        }
    }

    /// Botón de reproducir de una tarjeta: sube y aparece al señalarla, y se
    /// queda a la vista mientras suena.
    fn card_play(
        &self,
        key: &SharedString,
        card: &Card,
        side: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let playing = self.is_playing_from(&card.id);
        let waiting = self.fetching.as_ref() == Some(&card.id);
        let shown = playing || waiting || self.pointed_card.as_ref() == Some(key);
        let card = card.clone();
        let button = round_play("card-play", side, playing)
            .shadow_lg()
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.play_card(card.clone(), cx);
            }));
        fading(
            SharedString::from(format!("{key}-play")),
            shown,
            160,
            move |shown| {
                div()
                    .absolute()
                    .right(px(8.))
                    .bottom(px(8. * shown))
                    .opacity(if waiting { shown * 0.6 } else { shown })
                    .child(button)
            },
        )
    }

    /// Tarjetas con carátula para canciones, discos, listas y artistas.
    pub fn item_cards(
        &self,
        scope: &str,
        items: &[Item],
        cx: &mut Context<Self>,
    ) -> Vec<Stateful<Div>> {
        let tracks: Rc<[Track]> = tracks_of(items).into();
        let mut position = 0;
        items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                let (title, detail, art, round) = match item {
                    Item::Track(t) => (t.title.clone(), t.artist_line(), &t.artwork, false),
                    Item::Card(c) => (
                        c.title.clone(),
                        c.subtitle.clone(),
                        &c.artwork,
                        c.kind == CardKind::Artist,
                    ),
                };
                let current = matches!(item, Item::Track(track) if self.is_current(track));
                let key = SharedString::from(format!("{scope}-{index}"));
                let play = match item {
                    Item::Card(card) => self.card_play(&key, card, 44., cx).into_any_element(),
                    Item::Track(track) => self.track_play(&key, track).into_any_element(),
                };
                let card = div()
                    .id(key.clone())
                    .on_mouse_down(MouseButton::Right, self.on_context(Target::item(item), cx))
                    .flex()
                    .flex_col()
                    .flex_none()
                    .w(px(CARD + 12.))
                    .p(px(6.))
                    .rounded(px(16.))
                    .cursor_pointer()
                    .lit_and(
                        |el, amount| el.bg(theme::tint(theme::MIST, amount)),
                        self.on_card_hover(key, item, cx),
                    )
                    .child(
                        div()
                            .relative()
                            .size(px(CARD))
                            .child(artwork(
                                art.as_deref(),
                                CARD,
                                if round { CARD / 2. } else { 12. },
                            ))
                            .child(play),
                    )
                    .child(
                        div()
                            .pt_2()
                            .truncate()
                            .when(round, |line| line.text_center())
                            .when(current, |line| line.text_color(theme::color(theme::DEEP)))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(
                        div()
                            .truncate()
                            .when(round, |line| line.text_center())
                            .text_size(px(13.))
                            .text_color(theme::color(theme::DIM))
                            .child(detail),
                    );
                match item {
                    Item::Card(target) => {
                        let target: Card = target.clone();
                        card.on_click(cx.listener(move |this, _, _, cx| {
                            this.open(Route::Card(target.clone()), cx);
                        }))
                    }
                    Item::Track(_) => {
                        let (tracks, start) = (tracks.clone(), position);
                        position += 1;
                        card.on_click(cx.listener(move |this, _, _, cx| {
                            // La que ya suena se pausa, como dice su botón.
                            if this.is_current(&tracks[start]) {
                                this.toggle_play(cx);
                            } else {
                                this.play_all(tracks.to_vec(), start, cx);
                            }
                        }))
                    }
                }
            })
            .collect()
    }

    /// En una canción la tarjeta entera la reproduce: el botón solo lo dice.
    fn track_play(&self, key: &SharedString, track: &Track) -> impl IntoElement + use<> {
        let playing = self.is_current(track) && self.status.phase == Phase::Playing;
        let shown = playing || self.pointed_card.as_ref() == Some(key);
        let button = round_play("track-play", 44., playing).shadow_lg();
        fading(
            SharedString::from(format!("{key}-play")),
            shown,
            160,
            move |shown| {
                div()
                    .absolute()
                    .right(px(8.))
                    .bottom(px(8. * shown))
                    .opacity(shown)
                    .child(button)
            },
        )
    }

    /// Reproduce una canción reciente y sigue con las demás.
    pub fn play_recent(&mut self, id: &str, cx: &mut Context<Self>) {
        let tracks = self.library.recent.to_vec();
        if let Some(start) = tracks.iter().position(|track| track.id == id) {
            self.play_all(tracks, start, cx);
        }
    }

    pub fn is_current(&self, track: &Track) -> bool {
        self.queue
            .current()
            .is_some_and(|current| current.id == track.id)
    }

    pub fn focus_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&gpui::Focusable::focus_handle(self.search.read(cx), cx), cx);
        self.search.update(cx, |field, cx| field.select_all(cx));
        self.search_open = true;
        cx.notify();
    }

    pub fn show_side(&mut self, side: Side, cx: &mut Context<Self>) {
        // Pulsar el botón activo devuelve al panel normal.
        self.lyrics_open = false;
        self.side = if self.side == side {
            Side::Playing
        } else {
            side
        };
        cx.notify();
    }
}

pub fn tracks_of(items: &[Item]) -> Vec<Track> {
    items
        .iter()
        .filter_map(|item| match item {
            Item::Track(track) => Some(track.clone()),
            Item::Card(_) => None,
        })
        .collect()
}

pub fn shelf_title(title: &str) -> Div {
    div()
        .h(px(36.))
        .line_height(px(36.))
        .text_xl()
        .font_weight(FontWeight::BOLD)
        .child(title.to_owned())
}

pub fn chip(id: impl Into<gpui::ElementId>, label: String, active: bool) -> Stateful<Div> {
    text_button(id, label).px_4().when(active, |chip| {
        chip.bg(theme::color(theme::MIST))
            .border_color(theme::color(theme::GLOW))
            .text_color(theme::color(theme::DEEP))
    })
}
