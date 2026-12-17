//! Lo que se despliega bajo el campo de búsqueda: sugerencias al escribir y,
//! con el campo vacío, las búsquedas recientes.

use crate::{
    assets::Icon,
    context::Target,
    luma::{Luma, Route},
    results::{is_round, summary_line},
    theme::{self, px},
    widgets::{artwork, icon, keycap, row_button},
};
use gpui::{Context, Div, FontWeight, MouseButton, Stateful, Window, div, point, prelude::*};
use luma_core::i18n::t;
use luma_core::model::{CardKind, Item};
use std::time::Duration;

/// Pausa al escribir que hace falta para pedir sugerencias.
const TYPING: Duration = Duration::from_millis(110);
/// Búsquedas sugeridas que se muestran antes de los resultados.
const QUERIES: usize = 4;

/// Una fila del desplegable.
#[derive(Clone)]
enum Choice {
    Query(String),
    Item(Item),
    Recent(Item),
}

impl Luma {
    /// Guarda lo elegido si se llegó a ello buscando.
    pub fn note_search(&mut self, item: &Item) {
        if matches!(self.route, Route::Search { .. }) && !self.private {
            self.library.remember_search(item);
            self.save_library();
        }
    }

    fn open_found(&mut self, item: Item, cx: &mut Context<Self>) {
        self.search_open = false;
        if !self.private {
            self.library.remember_search(&item);
            self.save_library();
        }
        match item {
            Item::Track(track) => self.play_all(vec![track], 0, cx),
            Item::Card(card) => self.open(Route::Card(card), cx),
        }
        cx.notify();
    }

    /// El campo avisa de cualquier cambio; aquí solo importa el del texto.
    pub fn search_typed(&mut self, cx: &mut Context<Self>) {
        let text = self.search.read(cx).text().trim().to_owned();
        if text == self.typed {
            return;
        }
        self.typed = text;
        self.found_pick = None;
        self.found_scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
        if !self.is_typing() {
            return;
        }
        self.search_open = true;
        let (catalog, typed) = (self.catalog.clone(), self.typed.clone());
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TYPING).await;
            // Si se siguió escribiendo ya hay otra espera en marcha.
            let still = this.update(cx, |this, _| this.typed == typed);
            if !still.unwrap_or(false) {
                return;
            }
            let wanted = typed.clone();
            let work = cx
                .background_executor()
                .spawn(async move { catalog.suggest(&wanted) });
            let found = match work.await {
                Ok(found) => found,
                Err(error) => {
                    log::warn!("Sin sugerencias: {error:#}");
                    return;
                }
            };
            let _ = this.update(cx, |this, cx| {
                if this.typed == typed {
                    this.suggestions = (typed, found);
                    this.found_pick = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Hay texto y no es el de la búsqueda que ya se está viendo.
    fn is_typing(&self) -> bool {
        let shown = matches!(&self.route, Route::Search { query, .. } if *query == self.typed);
        !self.typed.is_empty() && !shown
    }

    fn choices(&self) -> Vec<Choice> {
        let recent = self.library.searched.iter();
        if !self.is_typing() {
            return recent.cloned().map(Choice::Recent).collect();
        }
        let (asked, found) = &self.suggestions;
        // Mientras llegan las nuevas sirven las de hace una letra.
        let useful = !asked.is_empty()
            && (self.typed.starts_with(asked.as_str()) || asked.starts_with(&self.typed));
        if useful && !(found.queries.is_empty() && found.items.is_empty()) {
            let queries = found.queries.iter().take(QUERIES).cloned();
            let items = found.items.iter().cloned().map(Choice::Item);
            return queries.map(Choice::Query).chain(items).collect();
        }
        let typed = self.typed.to_lowercase();
        recent
            .filter(|item| item.title().to_lowercase().contains(&typed))
            .cloned()
            .map(Choice::Recent)
            .collect()
    }

    /// Flechas del teclado: recorren las filas y vuelven al campo.
    pub fn step_found(&mut self, forward: bool, cx: &mut Context<Self>) {
        let choices = self.choices();
        if choices.is_empty() {
            return;
        }
        if !self.search_open {
            self.search_open = true;
            self.found_pick = None;
        }
        self.found_pick = match (self.found_pick, forward) {
            (None, true) => Some(0),
            (None, false) => Some(choices.len() - 1),
            (Some(at), true) => (at + 1 < choices.len()).then_some(at + 1),
            (Some(at), false) => at.checked_sub(1),
        };
        if let Some(at) = self.found_pick {
            self.found_scroll.scroll_to_item(at);
            if let Choice::Item(item) | Choice::Recent(item) = &choices[at] {
                self.aim(item, true, cx);
            }
        }
        cx.notify();
    }

    /// Intro en el campo: la fila marcada o, si no hay, lo escrito.
    pub fn submit_search(&mut self, query: &str, cx: &mut Context<Self>) {
        let pick = self.found_pick.filter(|_| self.search_open);
        match pick.and_then(|at| self.choices().into_iter().nth(at)) {
            Some(choice) => self.choose_found(choice, cx),
            None if query.is_empty() => {}
            None => self.choose_found(Choice::Query(query.to_owned()), cx),
        }
    }

    fn choose_found(&mut self, choice: Choice, cx: &mut Context<Self>) {
        match choice {
            Choice::Query(query) => {
                let filter = None;
                self.open(Route::Search { query, filter }, cx);
            }
            Choice::Item(item) | Choice::Recent(item) => self.open_found(item, cx),
        }
    }

    pub fn search_menu(
        &self,
        left: f32,
        width: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if !self.search_open {
            return None;
        }
        let choices = self.choices();
        let heading = match choices.first()? {
            Choice::Recent(_) => self.recent_heading(cx),
            _ => div()
                .gap_2()
                .text_size(px(13.))
                .text_color(theme::color(theme::DIM))
                .children(["↑", "↓"].map(keycap))
                .child(div().flex_1().child(t("Navegar")))
                .child(keycap(t("Intro")))
                .child(t("Buscar")),
        };
        let rows: Vec<_> = choices
            .into_iter()
            .enumerate()
            .map(|(index, choice)| self.found_row(index, choice, cx))
            .collect();
        // Debajo de la cabecera, que baja un poco con la ventana maximizada.
        let top = if window.is_maximized() { 60. } else { 56. };
        Some(
            div()
                .id("found-menu")
                .occlude()
                .absolute()
                .top(px(top))
                .left(px(left))
                .w(px(width))
                .max_h(px(470.))
                .flex()
                .flex_col()
                .p_2()
                .rounded(px(18.))
                .bg(theme::color(theme::PANEL))
                .border_2()
                .border_color(theme::color(theme::GLOW))
                .shadow_lg()
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    this.search_open = false;
                    cx.notify();
                }))
                .child(
                    heading
                        .flex()
                        .flex_none()
                        .items_center()
                        .px_2()
                        .pt_1()
                        .pb_2(),
                )
                .child(
                    div()
                        .id("found-list")
                        .flex()
                        .flex_col()
                        .min_h_0()
                        .overflow_y_scroll()
                        .track_scroll(&self.found_scroll)
                        .children(rows),
                ),
        )
    }

    fn recent_heading(&self, cx: &mut Context<Self>) -> Div {
        let title = div()
            .flex_1()
            .text_size(px(16.))
            .font_weight(FontWeight::BOLD)
            .child(t("Búsquedas recientes"));
        let clear = div()
            .id("forget-all")
            .cursor_pointer()
            .text_size(px(13.))
            .text_color(theme::color(theme::DEEP))
            .hover(|style| style.underline())
            .child(t("Borrar todo"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.library.searched.clear();
                this.save_library();
                cx.notify();
            }));
        div().child(title).child(clear)
    }

    fn found_row(&self, index: usize, choice: Choice, cx: &mut Context<Self>) -> Stateful<Div> {
        let picked = self.found_pick == Some(index);
        let this = cx.weak_entity();
        let aimed = match &choice {
            Choice::Query(_) => None,
            Choice::Item(item) | Choice::Recent(item) => Some(item.clone()),
        };
        let chosen = choice.clone();
        let row = div()
            .id(("found", index))
            .group("found")
            .flex()
            .flex_none()
            .items_center()
            .gap_3()
            .p(px(6.))
            .rounded(px(12.))
            .cursor_pointer()
            .when(picked, |row| row.bg(theme::color(theme::MIST)))
            // El ratón y las flechas mueven la misma marca.
            .on_hover(move |over, _, cx| {
                let _ = this.update(cx, |this, cx| {
                    if let Some(item) = &aimed {
                        this.aim(item, *over, cx);
                    }
                    if *over {
                        this.found_pick = Some(index);
                    } else if this.found_pick == Some(index) {
                        this.found_pick = None;
                    }
                    cx.notify();
                });
            })
            .on_click(cx.listener(move |this, _, _, cx| this.choose_found(chosen.clone(), cx)));
        match choice {
            Choice::Query(query) => row.child(self.query_line(&query, picked)),
            Choice::Item(item) => {
                // Seguir o guardar sin salir del desplegable.
                let action = match &item {
                    Item::Card(card) if card.kind == CardKind::Artist => {
                        Some(self.follow_button(("found-follow", index), card, cx))
                    }
                    Item::Card(_) => None,
                    Item::Track(track) => Some(self.add_to_list(("found-add", index), track, cx)),
                };
                self.item_line(row, &item, cx).children(action)
            }
            Choice::Recent(item) => {
                let removed = item.id().to_owned();
                self.item_line(row, &item, cx).child(
                    row_button(("forget", index), Icon::Close, t("Quitar"), theme::DIM).on_click(
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.library.searched.retain(|old| old.id() != removed);
                            this.save_library();
                            cx.notify();
                        }),
                    ),
                )
            }
        }
    }

    /// Una búsqueda sugerida, con lo ya escrito resaltado.
    fn query_line(&self, query: &str, picked: bool) -> Div {
        let written = query
            .get(..self.typed.len())
            .filter(|start| start.to_lowercase() == self.typed.to_lowercase())
            .unwrap_or("");
        let rest = query[written.len()..].to_owned();
        div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(46.))
                    .rounded_full()
                    .when(picked, |round| round.bg(theme::color(theme::PANEL)))
                    .child(icon(Icon::Search, 20., theme::DEEP)),
            )
            .child(
                div()
                    .flex()
                    .min_w_0()
                    .whitespace_nowrap()
                    .text_size(px(15.))
                    .child(
                        div()
                            .flex_none()
                            .font_weight(FontWeight::BOLD)
                            .child(written.to_owned()),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_color(theme::color(theme::DIM))
                            .child(rest),
                    ),
            )
    }

    fn item_line(&self, row: Stateful<Div>, item: &Item, cx: &mut Context<Self>) -> Stateful<Div> {
        let veil = div()
            .absolute()
            .top_0()
            .left_0()
            .size(px(46.))
            .rounded(px(8.))
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::rgba(0x08749d99))
            .invisible()
            .group_hover("found", |style| style.visible())
            .child(icon(Icon::Play, 20., theme::WHITE));
        let radius = if is_round(item) { 23. } else { 8. };
        row.on_mouse_down(MouseButton::Right, self.on_context(Target::item(item), cx))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .child(artwork(item.artwork(), 46., radius))
                    // Una canción suena al pulsarla; lo demás se abre.
                    .when(matches!(item, Item::Track(_)), |cover| cover.child(veil)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(item.title().to_owned()))
                    .child(summary_line(item)),
            )
    }
}
