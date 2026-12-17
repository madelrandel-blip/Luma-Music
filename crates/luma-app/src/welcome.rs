//! Bienvenida: la primera vez solo se pregunta el nombre y la foto. Lo que
//! se escuche después es lo que guía las recomendaciones del inicio.

use crate::{
    hover::Lit,
    luma::{Luma, Route},
    theme::{self, px},
    widgets::gradient,
};
use gpui::{
    AnyElement, Context, Div, FocusHandle, Focusable, FontWeight, Stateful, div, prelude::*,
};
use luma_core::i18n::t;

/// La bienvenida está abierta.
pub struct Welcome;

impl Luma {
    /// Solo a quien abre Luma por primera vez.
    pub fn greet(&mut self, cx: &mut Context<Self>) {
        let library = &self.library;
        let used = !library.saved.is_empty()
            || !library.favorites.is_empty()
            || !library.recent.is_empty()
            || !library.playlists.is_empty();
        if !self.settings.welcomed && !used {
            self.welcome = Some(Welcome);
            self.refocus = true;
            cx.notify();
        }
    }

    /// Mientras se pregunta el nombre se puede escribir sin pulsar nada.
    pub fn resting_focus(&self, cx: &Context<Self>) -> FocusHandle {
        match &self.welcome {
            Some(_) => self.name_field.focus_handle(cx),
            None => self.focus.clone(),
        }
    }

    /// Guarda el nombre y lleva al inicio, a buscar la primera canción.
    pub fn next_question(&mut self, cx: &mut Context<Self>) {
        if self.welcome.take().is_none() {
            return;
        }
        let name = self.name_field.read(cx).text().to_owned();
        self.rename(&name, cx);
        self.settings.welcomed = true;
        self.save_settings();
        self.because.clear();
        self.refocus = true;
        self.open(Route::Home, cx);
    }

    // Vista

    pub fn welcome_view(&self, _: &Welcome, cx: &mut Context<Self>) -> Div {
        let heading = div()
            .flex()
            .flex_col()
            .flex_none()
            .items_center()
            .gap_2()
            .pt(px(30.))
            .pb(px(18.))
            .px_6()
            .child(
                div()
                    .text_3xl()
                    .text_center()
                    .font_weight(FontWeight::BOLD)
                    .child(t("Te damos la bienvenida a Luma")),
            )
            .child(
                div()
                    .text_center()
                    .text_color(theme::color(theme::DIM))
                    .child(t(
                        "Primero, ¿cómo te llamas? Tu nombre y tu foto se quedan en este equipo.",
                    )),
            );
        let next = div()
            .id("welcome-next")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .h(px(46.))
            .min_w(px(150.))
            .px_6()
            .rounded_full()
            .text_size(px(16.))
            .font_weight(FontWeight::BOLD)
            .cursor_pointer()
            .bg(gradient(0x5cc6ea, 0x1597c9))
            .text_color(theme::color(theme::WHITE))
            .lit(|el, amount| el.shadow(crate::widgets::glow_at(amount)))
            .child(t("Empezar"))
            .on_click(cx.listener(|this, _, _, cx| this.next_question(cx)));
        let footer = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_end()
            .px_6()
            .py_4()
            .border_t_2()
            .border_color(theme::color(theme::RAISED))
            .child(next);
        div()
            .flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .px_2()
            .pb_2()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .size_full()
                    .rounded(px(18.))
                    .bg(theme::color(theme::PANEL))
                    .border_2()
                    .border_color(theme::color(theme::LINE))
                    .child(heading)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h_0()
                            .child(self.name_question(cx)),
                    )
                    .child(footer),
            )
    }

    fn name_question(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .items_center()
            .justify_center()
            .gap_6()
            .child(
                self.photo_button("welcome-photo", 170.)
                    .on_click(cx.listener(|this, _, _, cx| this.pick_photo(cx))),
            )
            .child(
                field_frame(360.)
                    .border_color(theme::color(theme::GLOW))
                    .child(self.name_field.clone()),
            )
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(theme::color(theme::DIM))
                    .child(t("Puedes dejarlo en blanco y cambiarlo cuando quieras.")),
            )
            .into_any_element()
    }
}

fn field_frame(width: f32) -> Stateful<Div> {
    div()
        .id("welcome-field")
        .flex()
        .items_center()
        .gap_2()
        .w(px(width))
        .h(px(46.))
        .px_4()
        .rounded_full()
        .bg(theme::color(theme::PANEL))
        .border_2()
}
