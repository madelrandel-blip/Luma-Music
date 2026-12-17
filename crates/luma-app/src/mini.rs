//! Mini reproductor: una ventana pequeña siempre por encima de las demás.

use crate::{
    assets::Icon,
    luma::{Luma, NextTrack, PreviousTrack, TogglePlay},
    system,
    theme::{self, px},
    widgets::{SliderTrack, artwork, quiet_button, slider},
};
use gpui::{
    App, Bounds, Context, Div, Entity, FocusHandle, FontWeight, MouseButton, MouseDownEvent,
    Pixels, Window, WindowBackgroundAppearance, WindowBounds, WindowControlArea, WindowHandle,
    WindowKind, WindowOptions, div, point, prelude::*, retain_all, size,
};
use luma_core::i18n::t;
use std::time::Duration;

const WIDTH: f32 = 350.;
const HEIGHT: f32 = 124.;
/// Separación del borde de la pantalla la primera vez.
const MARGIN: f32 = 24.;

pub struct Mini {
    luma: Entity<Luma>,
    focus: FocusHandle,
    progress: SliderTrack,
}

impl Luma {
    /// Abre el mini reproductor, o lo cierra si ya estaba.
    pub fn toggle_mini(&mut self, cx: &mut Context<Self>) {
        if self.mini.is_some() {
            self.close_mini(cx);
            return;
        }
        let luma = cx.entity();
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(place(self.settings.mini_at, cx))),
            titlebar: None,
            kind: WindowKind::PopUp,
            // Fuera de las esquinas redondas se ve lo que haya detrás.
            window_background: WindowBackgroundAppearance::Transparent,
            is_resizable: false,
            is_minimizable: false,
            ..Default::default()
        };
        let opened = cx.open_window(options, move |window, cx| {
            system::remove_shadow(window);
            cx.new(|cx| {
                cx.observe(&luma, |_, _, cx| cx.notify()).detach();
                let focus = cx.focus_handle();
                window.focus(&focus, cx);
                Mini {
                    luma,
                    focus,
                    progress: SliderTrack::default(),
                }
            })
        });
        cx.spawn(async move |this, cx| {
            let opened = opened.await;
            this.update(cx, |this, cx| {
                match opened {
                    Ok(window) => this.mini = Some(window),
                    Err(error) => log::error!("No se pudo abrir el mini reproductor: {error:#}"),
                }
                cx.notify();
            })
        })
        .detach();
    }

    /// Lo cierra y recuerda dónde estaba.
    pub fn close_mini(&mut self, cx: &mut Context<Self>) {
        let Some(mini) = self.mini.take() else {
            return;
        };
        let this = cx.weak_entity();
        // Puede pedirlo la propia ventana, que ahora mismo está en uso.
        cx.defer(move |cx| {
            let origin = mini.update(cx, |_, window, _| {
                window.remove_window();
                window.bounds().origin
            });
            if let Ok(origin) = origin {
                let _ = this.update(cx, |this, cx| {
                    this.settings.mini_at = Some((origin.x.into(), origin.y.into()));
                    this.save_settings();
                    cx.notify();
                });
            }
        });
    }

    fn mini_player(&self, progress: &SliderTrack, cx: &mut Context<Self>) -> Div {
        let track = self.queue.current();
        let (title, artist) = match track {
            Some(track) => (track.title.clone(), track.artist_line()),
            None => (t("Nada en la cola").into(), t("Elige algo en Luma").into()),
        };
        let duration = self.duration();
        let value = duration.map_or(0., |duration| self.status.position.as_secs_f32() / duration);
        let bar = slider("mini-progress", progress, value, theme::GLOW).on_mouse_down(
            MouseButton::Left,
            cx.listener({
                let progress = progress.clone();
                move |this, event: &MouseDownEvent, _, cx| {
                    if let Some(duration) = this.duration() {
                        let to = progress.fraction(event.position.x) * duration;
                        this.seek(Duration::from_secs_f32(to), cx);
                    }
                }
            }),
        );
        div()
            .flex()
            .size_full()
            .gap_3()
            .p(px(10.))
            // Solo se arrastra por la carátula y el título: Windows se queda con
            // los clics de toda la zona de arrastre, botones incluidos.
            .child(
                div()
                    .window_control_area(WindowControlArea::Drag)
                    .child(artwork(
                        track.and_then(|track| track.artwork.as_deref()),
                        100.,
                        18.,
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .gap_1()
                            .child(
                                div()
                                    .window_control_area(WindowControlArea::Drag)
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div().truncate().font_weight(FontWeight::BOLD).child(title),
                                    )
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(13.))
                                            .text_color(theme::color(theme::DIM))
                                            .child(artist),
                                    ),
                            )
                            .child(
                                quiet_button(
                                    "mini-back",
                                    Icon::Fullscreen,
                                    t("Abrir Luma"),
                                    theme::TEXT,
                                )
                                .size(px(28.))
                                .on_click(cx.listener(|this, _, _, cx| this.show_main(cx))),
                            )
                            .child(
                                quiet_button("mini-close", Icon::Close, t("Cerrar"), theme::TEXT)
                                    .size(px(28.))
                                    .on_click(cx.listener(|this, _, _, cx| this.close_mini(cx))),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_center()
                            .items_center()
                            .gap_3()
                            .child(
                                quiet_button(
                                    "mini-previous",
                                    Icon::Previous,
                                    t("Anterior"),
                                    theme::TEXT,
                                )
                                .on_click(cx.listener(|this, _, _, cx| this.previous(cx))),
                            )
                            .child(self.play_button(36., cx))
                            .child(
                                quiet_button("mini-next", Icon::Next, t("Siguiente"), theme::TEXT)
                                    .on_click(cx.listener(|this, _, _, cx| this.next(cx))),
                            ),
                    )
                    .child(div().pr_2().child(bar)),
            )
    }
}

/// Donde se dejó, si sigue dentro de alguna pantalla; si no, abajo a la derecha.
fn place(saved: Option<(f32, f32)>, cx: &App) -> Bounds<Pixels> {
    // Esta ventana no sigue el zoom de la interfaz.
    let size = size(gpui::px(WIDTH), gpui::px(HEIGHT));
    let saved = saved
        .map(|(x, y)| Bounds::new(point(gpui::px(x), gpui::px(y)), size))
        .filter(|bounds| {
            let mut screens = cx.displays().into_iter();
            screens.any(|screen| screen.visible_bounds().contains(&bounds.center()))
        });
    saved.unwrap_or_else(|| {
        let corner = cx
            .primary_display()
            .map(|screen| screen.visible_bounds().bottom_right())
            .unwrap_or_default();
        let margin = gpui::px(MARGIN);
        let origin = point(
            corner.x - size.width - margin,
            corner.y - size.height - margin,
        );
        Bounds::new(origin, size)
    })
}

pub type MiniWindow = WindowHandle<Mini>;

impl Render for Mini {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        theme::set_zoom(1.);
        window.set_rem_size(px(16.));
        if crate::hover::busy() {
            window.request_animation_frame();
        }
        let player = self
            .luma
            .update(cx, |luma, cx| luma.mini_player(&self.progress, cx));
        div()
            .image_cache(retain_all("mini-image"))
            .key_context("Luma")
            .track_focus(&self.focus)
            .on_action(
                cx.listener(|this, _: &TogglePlay, _, cx| this.luma.update(cx, Luma::toggle_play)),
            )
            .on_action(cx.listener(|this, _: &NextTrack, _, cx| this.luma.update(cx, Luma::next)))
            .on_action(
                cx.listener(|this, _: &PreviousTrack, _, cx| this.luma.update(cx, Luma::previous)),
            )
            .size_full()
            .rounded(px(28.))
            .overflow_hidden()
            .font_family(theme::FONT)
            .text_sm()
            .text_color(theme::color(theme::TEXT))
            .bg(theme::color(theme::PANEL))
            .border_2()
            .border_color(theme::color(theme::GLOW))
            .child(player)
    }
}
