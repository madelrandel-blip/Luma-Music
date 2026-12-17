//! Columna izquierda con la biblioteca, plegada o desplegada, y favoritas.

use crate::{
    assets::Icon,
    context::Target,
    home::chip,
    hover::Lit,
    luma::{Luma, Route},
    playlists::{cover, songs},
    theme::{self, px},
    widgets::{artwork, gradient, icon, icon_button, round_play},
};
use gpui::{
    Animation, AnimationExt, AnyElement, ClickEvent, Context, Div, FontWeight, MouseButton,
    Stateful, div, ease_out_quint, prelude::*,
};
use luma_core::i18n::{fill, t};
use luma_core::model::{CardKind, Track, clock};
use std::time::Duration;

const FOLDED: f32 = 72.;
const UNFOLDED: f32 = 270.;
const ROSE: (u32, u32) = (0xff9db7, 0xe0557d);

/// Qué guardados se ven en la biblioteca desplegada.
#[derive(Clone, Copy, PartialEq)]
pub enum Shown {
    All,
    Artists,
    Lists,
}

impl Luma {
    pub fn library_width(&self) -> f32 {
        if self.settings.library_open {
            UNFOLDED
        } else {
            FOLDED
        }
    }

    fn toggle_library(&mut self, cx: &mut Context<Self>) {
        self.settings.library_open = !self.settings.library_open;
        self.library_moved = true;
        self.apply_settings(cx);
    }

    pub fn rail(&self, cx: &mut Context<Self>) -> AnyElement {
        let open = self.settings.library_open;
        let toggle = icon_button(
            "rail-library",
            Icon::Library,
            if open {
                t("Plegar tu biblioteca")
            } else {
                t("Desplegar tu biblioteca")
            },
        )
        // El mismo margen que tienen dentro las filas: así quedan en línea.
        .size(px(46.))
        .ml(px(3.))
        .on_click(cx.listener(|this, _, _, cx| this.toggle_library(cx)));

        let favorites = self
            .rail_item(
                "rail-favorites",
                t("Canciones favoritas"),
                self.favorites_detail(),
            )
            .when(self.route == Route::Favorites, |row| {
                row.bg(theme::color(theme::MIST))
            })
            .on_click(cx.listener(|this, _, _, cx| this.open(Route::Favorites, cx)));
        let favorites = self.with_names(
            favorites.child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(46.))
                    .rounded(px(10.))
                    .bg(gradient(ROSE.0, ROSE.1))
                    .child(icon(Icon::HeartFull, 22., theme::WHITE)),
            ),
            t("Canciones favoritas").into(),
            self.favorites_detail(),
        );

        let mut create = Some(
            icon_button(
                "rail-create",
                Icon::Plus,
                t("Crear una lista o importar una carpeta"),
            )
            .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                this.open_context(Target::Create, event.position(), window, cx);
            })),
        );
        let own: Vec<AnyElement> = self
            .library
            .playlists
            .iter()
            .filter(|_| !open || self.library_shown != Shown::Artists)
            .map(|list| {
                let route = Route::Playlist(list.id);
                let detail = fill("Lista • {}", &[&songs(list.tracks.len())]);
                let row = self
                    .rail_item(
                        ("playlist", list.id as usize),
                        list.name.clone(),
                        detail.clone(),
                    )
                    .when(self.route == route, |row| row.bg(theme::color(theme::MIST)))
                    .child(cover(list, 46., 10.))
                    .on_mouse_down(
                        MouseButton::Right,
                        self.on_context(Target::Playlist(list.id), cx),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.open(route.clone(), cx)));
                self.with_names(row, list.name.clone(), detail)
                    .into_any_element()
            })
            .collect();

        let saved = self.library.saved.iter().enumerate().filter(|(_, card)| {
            // Los discos guardados están en la página de la biblioteca.
            match card.kind {
                CardKind::Artist => !open || self.library_shown != Shown::Lists,
                CardKind::Playlist => !open || self.library_shown != Shown::Artists,
                CardKind::Album => false,
            }
        });
        let saved: Vec<AnyElement> = saved
            .map(|(index, card)| {
                let kind = match card.kind {
                    CardKind::Artist => t("Artista"),
                    CardKind::Album => t("Disco"),
                    CardKind::Playlist => t("Lista"),
                };
                let round = card.kind == CardKind::Artist;
                let route = Route::Card(card.clone());
                let row = self
                    .rail_item(("saved", index), card.title.clone(), kind.into())
                    .when(self.route == route, |row| row.bg(theme::color(theme::MIST)))
                    .child(artwork(
                        card.artwork.as_deref(),
                        46.,
                        if round { 23. } else { 10. },
                    ))
                    .on_mouse_down(
                        MouseButton::Right,
                        self.on_context(Target::Card(card.clone()), cx),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.open(route.clone(), cx)));
                self.with_names(row, card.title.clone(), kind.into())
                    .into_any_element()
            })
            .collect();
        let filter = |id: &'static str, label: &str, shown: Shown, cx: &mut Context<Self>| {
            let active = self.library_shown == shown;
            chip(id, label.into(), active).on_click(cx.listener(move |this, _, _, cx| {
                // Pulsar el filtro activo lo quita.
                this.library_shown = if active { Shown::All } else { shown };
                cx.notify();
            }))
        };
        let rail = div()
            .flex()
            .flex_col()
            .flex_none()
            .h_full()
            .py_3()
            .px(px((FOLDED - 52.) / 2.))
            .gap_1()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_2()
                    .child(toggle)
                    .when(open, |header| {
                        header
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(16.))
                                    .font_weight(FontWeight::BOLD)
                                    .child(t("Tu biblioteca")),
                            )
                            .children(create.take())
                            .child(
                                icon_button(
                                    "rail-all",
                                    Icon::Fullscreen,
                                    t("Ver toda la biblioteca"),
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.open(Route::Library, cx);
                                    },
                                )),
                            )
                    }),
            )
            .children(
                create
                    .take()
                    .map(|button| button.size(px(46.)).ml(px(3.)).flex_none()),
            )
            .when(open, |rail| {
                rail.child(
                    div()
                        .flex()
                        .flex_none()
                        .gap_2()
                        .px_1()
                        .py_1()
                        .child(filter("show-artists", t("Artistas"), Shown::Artists, cx))
                        .child(filter("show-lists", t("Listas"), Shown::Lists, cx)),
                )
            })
            .child(
                div()
                    .id("rail-items")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .gap_1()
                    .overflow_y_scroll()
                    .child(favorites)
                    .children(own)
                    .children(saved),
            );
        let width = self.library_width();
        if !self.library_moved {
            return rail.w(px(width)).into_any_element();
        }
        let from = FOLDED + UNFOLDED - width;
        rail.with_animation(
            if open { "rail-unfold" } else { "rail-fold" },
            Animation::new(Duration::from_millis(220)).with_easing(ease_out_quint()),
            move |rail, progress| rail.w(px(from + (width - from) * progress)),
        )
        .into_any_element()
    }

    /// Fila de la biblioteca. Plegada, el nombre aparece al señalarla.
    fn rail_item(
        &self,
        id: impl Into<gpui::ElementId>,
        name: impl Into<gpui::SharedString>,
        detail: String,
    ) -> Stateful<Div> {
        let name = name.into();
        let row = div()
            .id(id)
            .aria_label(name.clone())
            .flex()
            .flex_none()
            .items_center()
            .gap_3()
            .p(px(3.))
            .rounded(px(12.))
            .cursor_pointer()
            .lit(|el, amount| el.bg(theme::veil_at(amount)));
        if self.settings.library_open {
            return row;
        }
        let text = format!("{name}\n{detail}");
        row.tooltip(crate::widgets::tooltip(text))
    }

    fn with_names(&self, row: Stateful<Div>, name: String, detail: String) -> Stateful<Div> {
        row.when(self.settings.library_open, |row| {
            row.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(name))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(13.))
                            .text_color(theme::color(theme::DIM))
                            .child(detail),
                    ),
            )
        })
    }

    fn favorites_detail(&self) -> String {
        fill("Lista • {}", &[&songs(self.library.favorites.len())])
    }

    pub fn favorites_page(&self, cx: &mut Context<Self>) -> Div {
        let tracks = &self.library.favorites;
        let seconds: u32 = tracks.iter().filter_map(|track| track.seconds).sum();
        let owner = if self.settings.name.is_empty() {
            t("Tú")
        } else {
            &self.settings.name
        };
        let mut summary = format!(
            "{owner} • {}",
            self.favorites_detail().replace(t("Lista • "), "")
        );
        // Solo si se conocen todas las duraciones el total es cierto.
        if !tracks.is_empty() && tracks.iter().all(|track| track.seconds.is_some()) {
            summary += &format!(", {}", clock(seconds));
        }
        let cover = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(160.))
            .rounded(px(16.))
            .bg(gradient(0xffc3d3, 0xf0769a))
            .shadow_lg()
            .child(icon(Icon::HeartFull, 76., theme::WHITE));
        let title = self.hero_title().child(t("Canciones favoritas"));
        let hero = hero(ROSE, cover, title, summary);
        let page = div().flex().flex_col().gap_5().child(hero);
        if tracks.is_empty() {
            return page.child(
                div()
                    .text_color(theme::color(theme::DIM))
                    .child(t("Pulsa el corazón de una canción y la encontrarás aquí.")),
            );
        }
        page.child(self.play_buttons(tracks, cx)).child(
            div()
                .child(self.track_heading(2.))
                .child(self.track_list("favorites", tracks, cx)),
        )
    }

    pub fn hero_title(&self) -> Div {
        div()
            .text_size(px(if self.narrow { 34. } else { 52. }))
            .line_height(gpui::relative(1.15))
            .font_weight(FontWeight::BOLD)
    }

    /// Botón grande de reproducir y, a su lado, el de mezclar.
    pub fn play_buttons(&self, tracks: &[Track], cx: &mut Context<Self>) -> Div {
        let to_mix = tracks.to_vec();
        let row = div().flex().items_center().gap_3();
        if tracks.is_empty() {
            return row;
        }
        row.child(
            round_play("play-all", 52., self.is_playing_page())
                .on_click(cx.listener(|this, _, _, cx| this.play_page(cx))),
        )
        .child(
            icon_button("mix-all", Icon::Shuffle, t("Reproducir mezclado")).on_click(cx.listener(
                move |this, _, _, cx| {
                    if !this.queue.is_shuffled() {
                        this.queue.toggle_shuffle();
                    }
                    // Empieza por una al azar, no siempre por la primera.
                    let start = std::time::UNIX_EPOCH
                        .elapsed()
                        .map_or(0, |now| now.subsec_micros() as usize % to_mix.len().max(1));
                    this.play_here(to_mix.clone(), start, cx);
                },
            )),
        )
    }
}

/// Cabecera de color de una lista, hasta los bordes del panel.
pub fn hero(
    colors: (u32, u32),
    cover: impl IntoElement,
    title: impl IntoElement,
    summary: String,
) -> Div {
    div()
        .flex()
        .items_end()
        .gap_6()
        .mx(px(-24.))
        .mt(px(-20.))
        .p(px(24.))
        .rounded_t(px(16.))
        .bg(gradient(colors.0, colors.1))
        .text_color(theme::color(theme::WHITE))
        .child(cover)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(t("Lista"))
                .child(title)
                .child(div().pt_2().child(summary)),
        )
}
