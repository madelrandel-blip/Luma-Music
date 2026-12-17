//! Menú del perfil y las páginas que abre: configuración y ayuda.

use crate::{
    hover::Lit,
    luma::{Luma, Route},
    theme::{self, px},
};
use gpui::{Context, Div, FontWeight, div, prelude::*};
use luma_core::i18n::t;
use luma_core::model::{Item, Shelf};

const SHORTCUTS: [(&str, &str); 7] = [
    ("Espacio", "Reproducir o pausar"),
    ("Ctrl + →", "Canción siguiente"),
    ("Ctrl + ←", "Canción anterior"),
    ("Ctrl + F", "Buscar"),
    ("Alt + ←", "Volver a la página anterior"),
    ("Ctrl + / −", "Cambiar el zoom"),
    ("Esc", "Cerrar la letra o el menú"),
];

impl Luma {
    /// Menú desplegado bajo el perfil. Cubre la ventana para cerrarse al
    /// pulsar en cualquier parte, también tras elegir una opción.
    pub fn profile_menu(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let item = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .flex()
                .items_center()
                .justify_between()
                .h(px(38.))
                .px_3()
                .rounded_lg()
                .cursor_pointer()
                .lit(|el, amount| el.bg(theme::tint(theme::MIST, amount)))
                .child(label)
        };
        let recent = Shelf {
            title: t("Recientes").into(),
            items: self
                .library
                .recent
                .iter()
                .cloned()
                .map(Item::Track)
                .collect(),
            link: None,
        };
        div()
            .id("menu-backdrop")
            .occlude()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .on_click(cx.listener(|this, _, _, cx| {
                this.menu_open = false;
                cx.notify();
            }))
            .child(
                div()
                    .absolute()
                    .top(px(58.))
                    .right(px(150.))
                    .w(px(250.))
                    .p_2()
                    .rounded(px(16.))
                    .bg(theme::color(theme::PANEL))
                    .border_2()
                    .border_color(theme::color(theme::GLOW))
                    .shadow_lg()
                    .child(
                        item("menu-profile", t("Perfil"))
                            .on_click(cx.listener(|this, _, _, cx| this.open(Route::Profile, cx))),
                    )
                    .child(item("menu-recent", t("Recientes")).on_click(cx.listener(
                        move |this, _, _, cx| {
                            let route = if recent.items.is_empty() {
                                Route::Library
                            } else {
                                Route::Shelf(recent.clone())
                            };
                            this.open(route, cx);
                        },
                    )))
                    .child(
                        item("menu-help", t("Ayuda"))
                            .on_click(cx.listener(|this, _, _, cx| this.open(Route::Help, cx))),
                    )
                    .child(
                        item("menu-private", t("Sesión privada"))
                            .when(self.private, |item| {
                                item.child(
                                    div()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(theme::color(theme::DEEP))
                                        .child(t("Activada")),
                                )
                            })
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_private(cx))),
                    )
                    .child(
                        item("menu-settings", t("Configuración"))
                            .on_click(cx.listener(|this, _, _, cx| this.open(Route::Settings, cx))),
                    )
                    .child(div().my_1().h(px(2.)).bg(theme::color(theme::RAISED)))
                    .child(item("menu-quit", t("Salir de Luma")).on_click(|_, _, cx| cx.quit())),
            )
    }

    pub fn toggle_private(&mut self, cx: &mut Context<Self>) {
        self.private = !self.private;
        cx.notify();
    }

    pub fn help_page(&self) -> Div {
        let shortcuts = SHORTCUTS.iter().map(|(keys, action)| {
            div()
                .flex()
                .items_center()
                .gap_4()
                .child(
                    div()
                        .w(px(110.))
                        .py_1()
                        .text_center()
                        .rounded_lg()
                        .bg(theme::color(theme::MIST))
                        .text_color(theme::color(theme::DEEP))
                        .child(t(keys)),
                )
                .child(t(action))
        });
        let tip = |question: &'static str, answer: &'static str| {
            div()
                .child(div().font_weight(FontWeight::SEMIBOLD).child(question))
                .child(div().text_color(theme::color(theme::DIM)).child(answer))
        };
        div()
            .flex()
            .flex_col()
            .gap_8()
            .child(title(t("Ayuda")))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(div().text_xl().font_weight(FontWeight::BOLD).child(t("Atajos")))
                    .children(shortcuts),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(div().text_xl().font_weight(FontWeight::BOLD).child(t("Dudas frecuentes")))
                    .child(tip(
                        t("Una canción no suena"),
                        t("Comprueba la conexión y vuelve a pulsarla. Algunas no están disponibles en todos los países."),
                    ))
                    .child(tip(
                        t("La letra no avanza"),
                        t("Solo lo hace cuando la letra encontrada está sincronizada con esa versión de la canción."),
                    ))
                    .child(tip(
                        t("¿Cómo ordeno una lista mía?"),
                        t("Arrastra una canción sobre otra. Para cambiarle el nombre a la lista, pulsa su título."),
                    ))
                    .child(tip(
                        t("¿Dónde están mis datos?"),
                        t("Tu nombre, foto, listas, favoritas y recientes se guardan solo en este equipo."),
                    )),
            )
    }
}

fn title(text: &'static str) -> Div {
    div().text_3xl().font_weight(FontWeight::BOLD).child(text)
}
