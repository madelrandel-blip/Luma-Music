//! Letra a pantalla completa, que sigue a la canción.

use crate::{
    assets::Icon,
    luma::{Luma, Lyrics, Side},
    theme::{self, px},
    widgets::tinted_button,
};
use gpui::{
    Animation, AnimationExt, Context, FontWeight, ScrollHandle, Window, div, ease_out_quint, point,
    prelude::*, relative,
};
use luma_core::i18n::t;
use std::time::Duration;

/// Altura, de 0 a 1, donde se coloca la línea que se canta.
const FOCUS: f32 = 0.38;
/// Parte del camino que se recorre en cada fotograma.
const GLIDE: f32 = 0.14;
const SOFT: u32 = 0xa9dff2;

impl Luma {
    pub fn toggle_lyrics(&mut self, cx: &mut Context<Self>) {
        self.lyrics_open = !self.lyrics_open;
        self.lyrics_follow = true;
        cx.notify();
    }

    /// Acerca la línea actual a su sitio un poco en cada fotograma.
    pub fn glide_lyrics(&mut self, window: &mut Window) {
        if !matches!(self.lyrics, Lyrics::Found(_)) {
            return;
        }
        let Some(line) = self.lyrics_line else { return };
        // Solo se mueve la que está a la vista.
        if self.lyrics_open {
            if self.lyrics_follow {
                self.lyrics_follow = glide(&self.lyrics_scroll, line, FOCUS, window);
            }
        } else if self.side == Side::Playing && self.preview_follow {
            self.preview_follow = glide(&self.preview_scroll, line, 0., window);
        }
    }

    pub fn lyrics_view(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let body = match &self.lyrics {
            Lyrics::Loading => notice(t("Buscando la letra…")).into_any_element(),
            Lyrics::Missing => {
                notice(t("No encontramos la letra de esta canción.")).into_any_element()
            }
            Lyrics::Found(lines) => {
                let current = self.current_line();
                div()
                    .id("lyrics")
                    .size_full()
                    .flex()
                    .flex_col()
                    .gap_5()
                    .px(relative(0.14))
                    .py(px(80.))
                    .text_size(px(30.))
                    .line_height(relative(1.2))
                    .font_weight(FontWeight::BOLD)
                    .overflow_y_scroll()
                    .track_scroll(&self.lyrics_scroll)
                    // Si la mueves tú, espera a la siguiente línea.
                    .on_scroll(cx.listener(|this, _, _, _| this.lyrics_follow = false))
                    .children(lines.iter().enumerate().map(|(index, line)| {
                        let (color, opacity) = tint(index, current);
                        div()
                            .id(("lyric", index))
                            .flex_none()
                            .min_h(px(20.))
                            .text_color(theme::color(color))
                            .opacity(opacity)
                            .child(line.text.clone())
                            .when_some(line.at, |line, at| {
                                line.cursor_pointer()
                                    .hover(|style| style.underline().opacity(1.))
                                    .on_click(cx.listener(move |this, _, _, cx| this.seek(at, cx)))
                            })
                    }))
                    .into_any_element()
            }
        };
        div()
            .occlude()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .rounded(px(18.))
            .overflow_hidden()
            .bg(theme::color(theme::DEEP))
            .child(body)
            .child(
                div().absolute().top(px(14.)).right(px(18.)).child(
                    tinted_button("lyrics-close", Icon::Close, t("Cerrar letra"), theme::WHITE)
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_lyrics(cx))),
                ),
            )
            .with_animation(
                "lyrics-enter",
                Animation::new(Duration::from_millis(260)).with_easing(ease_out_quint()),
                |view, progress| view.left(relative(1. - progress)),
            )
    }
}

/// Color de una línea: la que se canta destaca y las pasadas se apagan.
pub fn tint(index: usize, current: Option<usize>) -> (u32, f32) {
    match current {
        Some(now) if index < now => (SOFT, 0.45),
        Some(now) if index > now => (SOFT, 0.9),
        _ => (theme::WHITE, 1.),
    }
}

/// Un paso hacia la línea, que acaba a la altura `focus` de su recuadro.
/// Dice si queda camino.
fn glide(handle: &ScrollHandle, line: usize, focus: f32, window: &mut Window) -> bool {
    window.request_animation_frame();
    let Some(item) = handle.bounds_for_item(line) else {
        return true;
    };
    let area = handle.bounds();
    let target = (area.top() + area.size.height * focus - item.top())
        .clamp(-handle.max_offset().y.abs(), px(0.));
    let offset = handle.offset();
    let rest = target - offset.y;
    let close = rest.abs() < px(0.5);
    let y = if close {
        target
    } else {
        offset.y + rest * GLIDE
    };
    handle.set_offset(point(offset.x, y));
    !close
}

fn notice(text: &'static str) -> gpui::Div {
    div()
        .flex()
        .size_full()
        .items_center()
        .justify_center()
        .text_xl()
        .text_color(theme::color(theme::WHITE))
        .child(text)
}
