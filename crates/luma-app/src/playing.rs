//! Lo que suena: panel derecho (canción, cola o letra) y barra inferior.

use crate::{
    assets::Icon,
    context::{Target, card_to},
    hover::Lit,
    images,
    luma::{Luma, Lyrics, Side, Slider},
    lyrics::tint,
    playlists::MovedLabel,
    theme::{self, px},
    widgets::{
        artwork, fading, icon, lively_slider, row_button, text_button, tinted_button, tooltip,
    },
};
use gpui::{
    AnyElement, App, Context, Div, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent,
    ObjectFit, Stateful, div, img, prelude::*, retain_all, uniform_list,
};
use luma_core::i18n::t;
use luma_core::{
    audio::Phase,
    model::{CardKind, Track, clock},
    queue::Repeat,
};

/// Canción de la cola que se arrastra.
struct Queued {
    index: usize,
    id: String,
    title: String,
}

pub const SIDE_WIDTH: f32 = 320.;
const PREVIEW_HEIGHT: f32 = 168.;

impl Luma {
    pub fn side_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.side == Side::Friends {
            return self.friends_panel(cx);
        }
        let Some(track) = self.queue.current().cloned() else {
            return div()
                .p_5()
                .child(title(t("Nada en la cola")))
                .child(
                    div()
                        .text_color(theme::color(theme::DIM))
                        .child(t("Elige una canción y aparecerá aquí.")),
                )
                .into_any_element();
        };
        match self.side {
            Side::Playing | Side::Friends => self.playing_panel(&track, cx).into_any_element(),
            Side::Queue => self.queue_panel(cx),
        }
    }

    fn playing_panel(&self, track: &Track, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        // Descontado el marco y el margen del panel.
        let side = SIDE_WIDTH - 36.;
        let cover = match track.artwork.as_deref() {
            Some(url) => img(images::sized(url, side as u32 * 2))
                .size(px(side))
                .rounded(px(14.))
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
            None => crate::playlists::blank_cover(side, 14.),
        };
        let next = self
            .queue
            .tracks()
            .get(self.queue.position() + 1)
            .map(|_| self.queue_row(self.queue.position() + 1, cx));
        div()
            .image_cache(retain_all("side-images"))
            .id("side-playing")
            .size_full()
            .overflow_y_scroll()
            .child(
                div()
                    .px_4()
                    .py_3()
                    .truncate()
                    .text_size(px(16.))
                    .font_weight(FontWeight::BOLD)
                    .child(track.title.clone()),
            )
            .child(
                div()
                    .mx_4()
                    .size(px(side))
                    .rounded(px(14.))
                    .bg(theme::color(theme::RAISED))
                    .child(cover),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_5()
                    .p_4()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        self.title_link("side-title", track, cx)
                                            .line_clamp(2)
                                            .text_xl()
                                            .font_weight(FontWeight::BOLD),
                                    )
                                    .child(self.artist_link("side-artist", track, cx)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_none()
                                    .child(self.add_button("side-add", track, cx))
                                    .child(self.like_button("side-like", track, cx)),
                            ),
                    )
                    .children(self.lyrics_preview(cx))
                    .children(next.map(|row| {
                        div()
                            .child(
                                div()
                                    .pb_1()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(t("A continuación")),
                            )
                            .child(row.w_full().px_0())
                    })),
            )
    }

    /// Fragmento de la letra alrededor de lo que se está cantando.
    fn lyrics_preview(&self, cx: &mut Context<Self>) -> Option<Div> {
        let Lyrics::Found(lines) = &self.lyrics else {
            return None;
        };
        let current = self.current_line();
        let lines = lines.iter().enumerate().map(|(index, line)| {
            let (color, opacity) = tint(index, current);
            div()
                .flex_none()
                .min_h(px(14.))
                .text_color(theme::color(color))
                .opacity(opacity)
                .child(line.text.clone())
        });
        Some(
            div()
                .flex()
                .flex_col()
                .gap_3()
                .p_4()
                .rounded(px(16.))
                .bg(theme::color(theme::DEEP))
                .text_color(theme::color(theme::WHITE))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(t("Muestra de la letra")),
                )
                .child(
                    // Ventana a la letra entera: se desliza con la canción y la
                    // rueda sigue moviendo el panel.
                    div()
                        .id("lyrics-preview")
                        .flex()
                        .flex_col()
                        .gap_2()
                        .h(px(PREVIEW_HEIGHT))
                        .overflow_hidden()
                        .track_scroll(&self.preview_scroll)
                        .text_lg()
                        .font_weight(FontWeight::BOLD)
                        .children(lines),
                )
                .child(
                    div().flex().child(
                        text_button("lyrics-open", t("Mostrar letra"))
                            .text_color(theme::color(theme::DEEP))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_lyrics(cx);
                            })),
                    ),
                ),
        )
    }

    fn queue_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let recent = self.queue_recent;
        let tab = |id: &'static str, label: &'static str, active: bool| {
            div()
                .id(id)
                .pb_1()
                .cursor_pointer()
                .border_b_3()
                .border_color(if active {
                    theme::color(theme::GLOW)
                } else {
                    gpui::transparent_black().into()
                })
                .when(active, |tab| tab.font_weight(FontWeight::BOLD))
                .when(!active, |tab| tab.text_color(theme::color(theme::DIM)))
                .child(label)
        };
        let part = |text: &'static str| {
            div()
                .px_5()
                .pt_3()
                .pb_1()
                .font_weight(FontWeight::BOLD)
                .child(text)
        };
        let first = self.queue.position() + 1;
        let (waiting, added) = (self.queue.upcoming(), self.queue.added());
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(
                div()
                    .flex()
                    .gap_4()
                    .px_5()
                    .pt_4()
                    .child(tab("tab-queue", t("Cola"), !recent).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.queue_recent = false;
                            cx.notify();
                        },
                    )))
                    .child(
                        tab("tab-recent", t("Escuchado hace poco"), recent).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.queue_recent = true;
                                cx.notify();
                            },
                        )),
                    ),
            )
            .when(recent, |panel| {
                panel.child(
                    div()
                        .id("recent-tracks")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .px_2()
                        .py_2()
                        .children(self.library.recent.iter().take(40).enumerate().map(
                            |(index, track)| {
                                let id = track.id.clone();
                                track_line(
                                    ("recent-row", index),
                                    track,
                                    self.is_current(track),
                                    |_, _, _| {},
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.play_recent(&id, cx);
                                    },
                                ))
                            },
                        )),
                )
            })
            .when(!recent, |panel| {
                panel
                    .child(part("Estás escuchando"))
                    .child(div().px_2().child(self.queue_row(first - 1, cx)))
                    .when(waiting == 0, |panel| {
                        panel.child(div().px_5().text_color(theme::color(theme::DIM)).child(
                            if self.settings.autoplay {
                                t("Luma añadirá canciones parecidas.")
                            } else {
                                t("No hay más canciones en la cola.")
                            },
                        ))
                    })
                    .child(
                        uniform_list(
                            "queue",
                            waiting + usize::from(added > 0) + usize::from(waiting > added),
                            cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                                range
                                    .map(|line| this.queue_line(line, cx))
                                    .collect::<Vec<_>>()
                            }),
                        )
                        .track_scroll(&self.queue_scroll)
                        .flex_1()
                        .min_h_0()
                        .px_2()
                        .pb_2(),
                    )
            })
            .into_any_element()
    }

    /// Fila del panel de la cola: una canción por sonar o el título de las
    /// que añadió el usuario o de las demás. Todas miden lo mismo.
    fn queue_line(&self, line: usize, cx: &mut Context<Self>) -> AnyElement {
        let (first, added) = (self.queue.position() + 1, self.queue.added());
        let heading = |text: &'static str| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .w(px(SIDE_WIDTH - 22.))
                .h(px(52.))
                .px_3()
                .font_weight(FontWeight::BOLD)
                .child(text)
        };
        if added > 0 {
            if line == 0 {
                let clear = text_button("queue-clear", t("Vaciar"))
                    .text_size(px(13.))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.queue.clear_added();
                        this.queue_changed(cx);
                    }));
                return heading(t("Siguiente en la cola"))
                    .child(clear)
                    .into_any_element();
            }
            if line <= added {
                return self.queue_row(first + line - 1, cx).into_any_element();
            }
        }
        let line = if added > 0 { line - 1 } else { line };
        if line == added {
            return heading(t("A continuación")).into_any_element();
        }
        self.queue_row(first + line - 1, cx).into_any_element()
    }

    fn queue_row(&self, index: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let Some(track) = self.queue.tracks().get(index) else {
            return div().id(index);
        };
        let current = index == self.queue.position();
        let target = Target::Track {
            track: track.clone(),
            playlist: None,
            queued: Some(index),
        };
        track_line(("queue-row", index), track, current, self.on_aim(track, cx))
            .on_mouse_down(MouseButton::Right, self.on_context(target, cx))
            .group("queue-row")
            .when(!current, |row| {
                let (to, moved) = (
                    index,
                    Queued {
                        index,
                        id: track.id.clone(),
                        title: track.title.clone(),
                    },
                );
                row.on_drag(moved, |moved, _, _, cx: &mut App| {
                    cx.new(|_| MovedLabel(moved.title.clone().into()))
                })
                .drag_over::<Queued>(|style, _, _, _| style.bg(theme::color(theme::MIST)))
                .on_drop(cx.listener(move |this, moved: &Queued, _, cx| {
                    if let Some(from) = this.queue_place(moved.index, &moved.id)
                        && this.queue.move_to(from, to)
                    {
                        this.queue_changed(cx);
                    }
                }))
                .child(
                    row_button(
                        ("queue-remove", index),
                        Icon::Close,
                        t("Quitar de la cola"),
                        theme::DIM,
                    )
                    .invisible()
                    .group_hover("queue-row", |style| style.visible())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.queue.remove(index);
                        this.queue_changed(cx);
                    })),
                )
            })
            .on_click(cx.listener(move |this, _, _, cx| this.jump(index, cx)))
    }

    fn like_button(
        &self,
        id: &'static str,
        track: &Track,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let liked = self.library.is_favorite(&track.id);
        let track = track.clone();
        tinted_button(
            id,
            if liked { Icon::HeartFull } else { Icon::Heart },
            t("Favorita"),
            if liked { theme::DEEP } else { theme::TEXT },
        )
        .on_click(cx.listener(move |this, _, _, cx| this.toggle_favorite(&track, cx)))
    }

    /// Artistas, que llevan a su página. Cede el sitio a los avisos.
    fn artist_link(
        &self,
        id: &'static str,
        track: &Track,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let line = div().min_w_0().text_color(theme::color(theme::DIM));
        match &self.status.phase {
            Phase::Loading => line.truncate().child(t("Buscando el audio…")),
            Phase::Failed(error) => line
                .truncate()
                .text_color(theme::color(theme::ALERT))
                .child(error.clone()),
            _ => line.child(self.artist_links(id, track, cx)),
        }
    }

    /// Título que lleva al disco.
    fn title_link(&self, id: &'static str, track: &Track, cx: &mut Context<Self>) -> Stateful<Div> {
        let album = track.album.as_ref();
        let card = album.and_then(|album| card_to(CardKind::Album, album));
        self.link(id, track.title.clone(), card, cx)
    }

    /// Barra inferior, siempre a la vista.
    pub fn player_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let track = self.queue.current();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_4()
            .w_full()
            .h(px(88.))
            .px_4()
            .bg(theme::color(theme::PANEL))
            .border_t_3()
            .border_color(theme::color(theme::GLOW))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap_3()
                    .when_some(track, |area, track| {
                        let menu = self.on_context(Target::track(track), cx);
                        area.on_mouse_down(MouseButton::Right, menu)
                    })
                    .children(track.map(|track| artwork(track.artwork.as_deref(), 56., 10.)))
                    .children(track.map(|track| {
                        div()
                            .min_w_0()
                            .child(
                                div().flex().child(
                                    self.title_link("bar-title", track, cx)
                                        .min_w_0()
                                        .truncate()
                                        .font_weight(FontWeight::SEMIBOLD),
                                ),
                            )
                            .child(self.artist_link("bar-artist", track, cx))
                    }))
                    .children(track.map(|track| {
                        div()
                            .flex()
                            .flex_none()
                            .child(self.like_button("bar-like", track, cx))
                            .child(self.add_button("bar-add", track, cx))
                    })),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .w(px(440.))
                    .child(self.transport(cx))
                    .child(self.progress_bar(cx)),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .justify_end()
                    .gap_1()
                    .child({
                        let open = self.lyrics_open;
                        let color = if open { theme::DEEP } else { theme::TEXT };
                        tinted_button("show-lyrics", Icon::Lyrics, t("Letra"), color)
                            .when(open, |button| button.bg(theme::color(theme::MIST)))
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_lyrics(cx)))
                    })
                    .child(self.side_button("show-queue", Icon::Queue, t("Cola"), Side::Queue, cx))
                    .child(self.volume_button(cx))
                    .child(
                        div().w(px(110.)).px_2().child(
                            self.live("volume", Slider::Volume, self.settings.loudness(), cx)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, event: &MouseDownEvent, _, cx| {
                                        this.begin_drag(Slider::Volume, event.position, cx);
                                    }),
                                ),
                        ),
                    )
                    .child({
                        let open = self.mini.is_some();
                        let color = if open { theme::DEEP } else { theme::TEXT };
                        tinted_button("mini", Icon::Mini, t("Mini reproductor"), color)
                            .when(open, |button| button.bg(theme::color(theme::MIST)))
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_mini(cx)))
                    })
                    .child(
                        tinted_button(
                            "fullscreen",
                            Icon::Fullscreen,
                            t("Pantalla completa"),
                            theme::TEXT,
                        )
                        .on_click(|_, window, _| window.toggle_fullscreen()),
                    ),
            )
    }

    fn side_button(
        &self,
        id: &'static str,
        kind: Icon,
        label: &'static str,
        side: Side,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let active = self.side == side && !self.lyrics_open;
        tinted_button(
            id,
            kind,
            label,
            if active { theme::DEEP } else { theme::TEXT },
        )
        .when(active, |button| button.bg(theme::color(theme::MIST)))
        .on_click(cx.listener(move |this, _, _, cx| this.show_side(side, cx)))
    }

    /// Altavoz con dos ondas que van y vienen con el volumen. Al pulsarlo se
    /// calla, o vuelve a como estaba.
    fn volume_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let volume = self.settings.loudness();
        let part = |id: &'static str, kind: Icon, shown: bool| {
            fading(id, shown, 160, move |shown| {
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .opacity(shown)
                    .child(icon(kind, 20., theme::TEXT))
            })
        };
        let label = if volume > 0. {
            t("Silenciar")
        } else {
            t("Activar el sonido")
        };
        div()
            .id("mute")
            .aria_label(label)
            .occlude()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(36.))
            .rounded_full()
            .cursor_pointer()
            .lit(|el, amount| el.bg(theme::veil_at(amount)))
            .tooltip(tooltip(label))
            .child(
                div()
                    .relative()
                    .size(px(20.))
                    .child(icon(Icon::Speaker, 20., theme::TEXT))
                    .child(part("wave-near", Icon::WaveNear, volume > 0.))
                    .child(part("wave-far", Icon::WaveFar, volume >= 0.5))
                    .child(part("wave-none", Icon::Silent, volume <= 0.)),
            )
            .on_click(cx.listener(|this, _, _, cx| this.toggle_mute(cx)))
    }

    /// Deslizador que reacciona al ratón, del progreso o del volumen.
    fn live(
        &self,
        id: &'static str,
        which: Slider,
        value: f32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let track = match which {
            Slider::Volume => &self.volume,
            _ => &self.progress,
        };
        let place = track.clone();
        let pointed = self.pointed_slider.filter(|(slider, _)| *slider == which);
        let held = self.drag.is_some_and(|(slider, _)| slider == which);
        lively_slider(id, track, value, pointed.map(|(_, at)| at), held)
            .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                this.pointed_slider = Some((which, place.fraction(event.position.x)));
                cx.notify();
            }))
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if !*over {
                    this.pointed_slider = None;
                    cx.notify();
                }
            }))
    }

    fn progress_bar(&self, cx: &mut Context<Self>) -> Div {
        let duration = self.duration();
        let seconds = match (self.drag, duration) {
            (Some((Slider::Progress, value)), Some(duration)) => value * duration,
            _ => self.status.position.as_secs_f32(),
        };
        let value = duration.map_or(0., |duration| seconds / duration);
        // El momento al que llevaría soltar el ratón ahí.
        let aimed = match (self.drag, self.pointed_slider) {
            (Some((Slider::Progress, at)), _) => Some(at),
            (None, Some((Slider::Progress, at))) => Some(at),
            _ => None,
        };
        let bubble = aimed.zip(duration).map(|(at, duration)| {
            div()
                .absolute()
                .left(gpui::relative(at))
                .ml(px(-28.))
                .top(px(-30.))
                .w(px(56.))
                .py(px(3.))
                .rounded_lg()
                .text_center()
                .text_size(px(13.))
                .bg(theme::color(theme::TEXT))
                .text_color(theme::color(theme::WHITE))
                .child(clock((at * duration) as u32))
        });
        let time = |text: String| {
            div()
                .flex_none()
                .w(px(40.))
                .text_size(px(13.))
                .text_color(theme::color(theme::DIM))
                .child(text)
        };
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(time(clock(seconds as u32)).text_right())
            .child(
                self.live("progress", Slider::Progress, value, cx)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event: &MouseDownEvent, _, cx| {
                            this.begin_drag(Slider::Progress, event.position, cx);
                        }),
                    )
                    .children(bubble),
            )
            .child(time(
                duration.map_or_else(|| "–:––".into(), |d| clock(d as u32)),
            ))
    }

    pub fn play_button(&self, side: f32, cx: &mut Context<Self>) -> Stateful<Div> {
        let playing = self.status.phase == Phase::Playing;
        let loading = self.status.phase == Phase::Loading;
        div()
            .id("play")
            .aria_label(if playing {
                t("Pausar")
            } else {
                t("Reproducir")
            })
            .flex()
            .items_center()
            .justify_center()
            .size(px(side))
            .rounded_full()
            .cursor_pointer()
            .bg(theme::color(theme::PANEL))
            .border_3()
            .border_color(theme::color(theme::GLOW))
            .lit(|el, amount| el.bg(theme::tint(theme::MIST, amount)))
            .when(loading, |button| button.opacity(0.5))
            .child(icon(
                if playing { Icon::Pause } else { Icon::Play },
                20.,
                theme::DEEP,
            ))
            .on_click(cx.listener(|this, _, _, cx| this.toggle_play(cx)))
    }

    fn transport(&self, cx: &mut Context<Self>) -> Div {
        let state = |active| if active { theme::DEEP } else { theme::DIM };
        let repeat = self.queue.repeat();
        div()
            .flex()
            .items_center()
            .justify_center()
            .gap_3()
            .child(
                tinted_button(
                    "shuffle",
                    Icon::Shuffle,
                    t("Mezclar"),
                    state(self.queue.is_shuffled()),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.queue.toggle_shuffle();
                    this.queue_changed(cx);
                })),
            )
            .child(
                tinted_button("previous", Icon::Previous, t("Anterior"), theme::TEXT)
                    .on_click(cx.listener(|this, _, _, cx| this.previous(cx))),
            )
            .child(self.play_button(44., cx))
            .child(
                tinted_button("next", Icon::Next, t("Siguiente"), theme::TEXT)
                    .on_click(cx.listener(|this, _, _, cx| this.next(cx))),
            )
            .child(
                tinted_button(
                    "repeat",
                    if repeat == Repeat::One {
                        Icon::RepeatOne
                    } else {
                        Icon::Repeat
                    },
                    t("Repetir"),
                    state(repeat != Repeat::Off),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.queue.cycle_repeat();
                    this.queue_changed(cx);
                })),
            )
    }
}

fn title(text: &'static str) -> Div {
    div().text_xl().font_weight(FontWeight::BOLD).child(text)
}

/// Fila compacta de una canción para el panel derecho.
/// `aim` se entera del paso del ratón.
fn track_line(
    id: impl Into<gpui::ElementId>,
    track: &Track,
    current: bool,
    aim: impl Fn(&bool, &mut gpui::Window, &mut gpui::App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_3()
        .w(px(SIDE_WIDTH - 22.))
        .h(px(52.))
        .px_3()
        .rounded_lg()
        .cursor_pointer()
        .lit_and(|el, amount| el.bg(theme::veil_at(amount)), aim)
        .child(artwork(track.artwork.as_deref(), 38., 7.))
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
                .child(subtitle(track.artist_line())),
        )
}

fn subtitle(text: String) -> Div {
    div()
        .truncate()
        .text_size(px(13.))
        .text_color(theme::color(theme::DIM))
        .child(text)
}
