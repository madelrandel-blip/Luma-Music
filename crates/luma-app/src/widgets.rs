//! Piezas reutilizables de la interfaz.

use crate::{
    assets::Icon,
    hover::Lit,
    images,
    theme::{self, px},
};
use gpui::{
    AnyElement, AnyView, App, Background, Bounds, BoxShadow, Context, Div, ElementId, ObjectFit,
    Pixels, SharedString, Stateful, Window, canvas, div, fill, img, linear_color_stop,
    linear_gradient, point, prelude::*, relative, size, svg,
};
use luma_core::i18n::t;
use std::{cell::Cell, rc::Rc, time::Instant};

pub fn icon(icon: Icon, size: f32, color: u32) -> impl IntoElement {
    svg()
        .path(icon.path())
        .flex_none()
        .size(px(size))
        .text_color(theme::color(color))
}

/// Botón cuadrado con solo un icono. `label` lo anuncia a lectores de pantalla.
pub fn icon_button(id: impl Into<ElementId>, kind: Icon, label: &'static str) -> Stateful<Div> {
    tinted_button(id, kind, label, theme::TEXT)
}

pub fn tinted_button(
    id: impl Into<ElementId>,
    kind: Icon,
    label: &'static str,
    color: u32,
) -> Stateful<Div> {
    row_button(id, kind, label, color).occlude()
}

/// El mismo botón para una fila que lo muestra al señalarla: si la tapara, la
/// fila dejaría de estar señalada y el botón desaparecería bajo el ratón.
/// Su acción debe detener la propagación.
pub fn row_button(
    id: impl Into<ElementId>,
    kind: Icon,
    label: &'static str,
    color: u32,
) -> Stateful<Div> {
    quiet_button(id, kind, label, color).tooltip(tooltip(label))
}

/// Sin rótulo al señalarlo, para donde taparía los demás controles.
pub fn quiet_button(
    id: impl Into<ElementId>,
    kind: Icon,
    label: &'static str,
    color: u32,
) -> Stateful<Div> {
    div()
        .id(id)
        .aria_label(label)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(36.))
        .rounded_full()
        .cursor_pointer()
        .lit(|button, amount| button.bg(theme::veil_at(amount)))
        .child(icon(kind, 18., color))
}

/// Nombre que aparece al dejar el ratón encima.
pub fn tooltip(
    text: impl Into<SharedString>,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |_, cx| cx.new(|_| Tooltip(text.clone())).into()
}

struct Tooltip(SharedString);

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_3()
            .py_1()
            .rounded_lg()
            .bg(theme::color(theme::TEXT))
            .text_color(theme::color(theme::WHITE))
            .font_family(theme::FONT)
            .text_size(px(13.))
            .children(self.0.lines().map(str::to_owned))
    }
}

pub fn text_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .px_5()
        .py_1()
        .rounded_full()
        .cursor_pointer()
        .border_2()
        .bg(theme::color(theme::PANEL))
        .border_color(theme::color(theme::LINE))
        .lit(|button, amount| {
            button
                .border_color(theme::mix(theme::LINE, theme::GLOW, amount))
                .bg(theme::mix(theme::PANEL, theme::MIST, amount))
        })
        .child(label.into())
}

/// Una tecla, para recordar un atajo.
pub fn keycap(key: &'static str) -> Div {
    div()
        .flex_none()
        .px(px(6.))
        .rounded(px(5.))
        .text_size(px(11.))
        .text_color(theme::color(theme::DIM))
        .bg(theme::color(theme::RAISED))
        .child(key)
}

/// La «E» de las canciones con contenido explícito.
pub fn explicit_mark() -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(15.))
        .rounded(px(4.))
        .bg(theme::color(theme::LINE))
        .text_size(px(10.))
        .text_color(theme::color(theme::WHITE))
        .child("E")
}

/// Halo celeste de lo que se señala.
pub fn glow() -> Vec<BoxShadow> {
    glow_at(1.)
}

/// El resplandor a medio encender, de 0 a 1.
pub fn glow_at(amount: f32) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: theme::hsla(theme::GLOW).opacity(0.5 * amount),
        offset: point(px(0.), px(0.)),
        blur_radius: px(10.),
        spread_radius: px(1.),
        inset: false,
    }]
}

pub fn gradient(top: u32, bottom: u32) -> Background {
    linear_gradient(
        180.,
        linear_color_stop(theme::color(top), 0.),
        linear_color_stop(theme::color(bottom), 1.),
    )
}

/// Fondo con las líneas horizontales de un televisor.
pub fn scanlines() -> impl IntoElement {
    canvas(
        |_, _, _| (),
        |area: Bounds<Pixels>, (), window, _| {
            let line = size(area.size.width, px(2.));
            let mut y = area.top();
            while y < area.bottom() {
                let stripe = Bounds::new(point(area.left(), y), line);
                window.paint_quad(fill(stripe, theme::color(theme::SCAN)));
                y += px(5.);
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// Carátula cuadrada, o su hueco si no hay imagen.
pub fn artwork(url: Option<&str>, side: f32, radius: f32) -> AnyElement {
    let frame = div()
        .flex_none()
        .size(px(side))
        .rounded(px(radius))
        .bg(theme::color(theme::RAISED))
        .overflow_hidden();
    match url {
        // Al doble, para que se vea nítida en pantallas de alta densidad.
        Some(url) => frame
            .child(
                img(images::sized(url, (side * 2.) as u32))
                    .size(px(side))
                    .rounded(px(radius))
                    .object_fit(ObjectFit::Cover),
            )
            .into_any_element(),
        None => crate::playlists::blank_cover(side, radius),
    }
}

/// Recuerda dónde se dibujó un deslizador para traducir el ratón a un valor.
#[derive(Clone, Default)]
pub struct SliderTrack(Rc<Cell<Bounds<Pixels>>>);

impl SliderTrack {
    pub fn place(&self, bounds: Bounds<Pixels>) {
        self.0.set(bounds);
    }

    /// Altura del ratón: 0 abajo, 1 arriba.
    pub fn height(&self, y: Pixels) -> f32 {
        let bounds = self.0.get();
        if bounds.size.height <= px(0.) {
            return 0.;
        }
        ((bounds.bottom() - y) / bounds.size.height).clamp(0., 1.)
    }

    pub fn fraction(&self, x: Pixels) -> f32 {
        let bounds = self.0.get();
        if bounds.size.width <= px(0.) {
            return 0.;
        }
        ((x - bounds.left()) / bounds.size.width).clamp(0., 1.)
    }
}

/// Deslizador con el tirador siempre a la vista.
pub fn slider(id: &'static str, track: &SliderTrack, value: f32, color: u32) -> Stateful<Div> {
    rail(id, track, value, color, None).child(knob(value, color))
}

/// Deslizador discreto: el tirador, el color vivo y el tramo hasta el ratón
/// solo aparecen al señalarlo (`pointed`) o mientras se arrastra (`held`).
pub fn lively_slider(
    id: &'static str,
    track: &SliderTrack,
    value: f32,
    pointed: Option<f32>,
    held: bool,
) -> Stateful<Div> {
    let active = held || pointed.is_some();
    let color = if active { VIVID } else { theme::GLOW };
    let ahead = pointed.filter(|_| !held);
    rail(id, track, value, color, ahead).child(fading("knob", active, 120, move |shown| {
        knob(value, color).opacity(shown)
    }))
}

const VIVID: u32 = 0x1597c9;

fn rail(
    id: &'static str,
    track: &SliderTrack,
    value: f32,
    color: u32,
    ahead: Option<f32>,
) -> Stateful<Div> {
    let bounds = track.0.clone();
    let value = value.clamp(0., 1.);
    let part = |width: f32| {
        div()
            .absolute()
            .left_0()
            .h_full()
            .rounded_full()
            .w(relative(width))
    };
    div()
        .id(id)
        .relative()
        .flex()
        .items_center()
        .w_full()
        .h(px(16.))
        .cursor_pointer()
        .child(
            canvas(move |area, _, _| bounds.set(area), |_, (), _, _| {})
                .absolute()
                .size_full(),
        )
        .child(
            div()
                .relative()
                .w_full()
                .h(px(6.))
                .rounded_full()
                .bg(theme::color(theme::RAISED))
                .children(
                    ahead
                        .filter(|ahead| *ahead > value)
                        .map(|ahead| part(ahead).bg(theme::color(0xa9e2f6))),
                )
                .child(part(value).bg(theme::color(color))),
        )
}

fn knob(value: f32, color: u32) -> Div {
    div()
        .absolute()
        .left(relative(value.clamp(0., 1.)))
        .ml(px(-8.))
        .size(px(16.))
        .rounded_full()
        .border_3()
        .border_color(theme::color(color))
        .bg(theme::color(theme::PANEL))
}

/// Botón redondo de reproducir, el mismo en tarjetas y páginas.
pub fn round_play(id: impl Into<ElementId>, side: f32, playing: bool) -> Stateful<Div> {
    div()
        .id(id)
        .aria_label(if playing {
            t("Pausar")
        } else {
            t("Reproducir")
        })
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(side))
        .rounded_full()
        .cursor_pointer()
        .bg(gradient(theme::GLOW, VIVID))
        .lit(|button, amount| {
            button
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(theme::mix(theme::GLOW, 0x5cd0f5, amount), 0.),
                    linear_color_stop(theme::mix(VIVID, theme::GLOW, amount), 1.),
                ))
                .shadow(glow_at(amount))
        })
        .child(icon(
            if playing { Icon::Pause } else { Icon::Play },
            side * 0.42,
            theme::WHITE,
        ))
}

type Draw = Box<dyn FnOnce(f32) -> AnyElement>;

/// Algo que aparece y desaparece poco a poco. `draw` recibe cuánto se ve,
/// de 0 a 1; mientras no se ve nada no llega a dibujarse.
#[derive(IntoElement)]
pub struct Fading {
    id: ElementId,
    shown: bool,
    time: f32,
    draw: Draw,
}

pub fn fading<E: IntoElement>(
    id: impl Into<ElementId>,
    shown: bool,
    millis: u16,
    draw: impl FnOnce(f32) -> E + 'static,
) -> Fading {
    Fading {
        id: id.into(),
        shown,
        time: f32::from(millis) / 1000.,
        draw: Box::new(move |value| draw(value).into_any_element()),
    }
}

/// Último cambio de sentido: cuánto se veía y cuándo fue.
struct Turn {
    shown: bool,
    from: f32,
    at: Instant,
}

impl Turn {
    fn value(&self, time: f32) -> f32 {
        let moved = self.at.elapsed().as_secs_f32() / time;
        if self.shown {
            (self.from + moved).min(1.)
        } else {
            (self.from - moved).max(0.)
        }
    }
}

impl RenderOnce for Fading {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let shown = self.shown;
        let goal = if shown { 1. } else { 0. };
        let turn = window.use_keyed_state(self.id, cx, |_, _| Turn {
            shown,
            from: goal,
            at: Instant::now(),
        });
        let value = turn.update(cx, |turn, _| {
            let value = turn.value(self.time);
            if turn.shown != shown {
                // Da la vuelta desde donde estaba, sin saltos.
                *turn = Turn {
                    shown,
                    from: value,
                    at: Instant::now(),
                };
            }
            value
        });
        if value != goal {
            window.request_animation_frame();
        }
        if value <= 0. {
            return gpui::Empty.into_any_element();
        }
        (self.draw)(value * value * (3. - 2. * value))
    }
}
