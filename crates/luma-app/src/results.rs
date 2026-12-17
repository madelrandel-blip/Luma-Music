//! Resultados de una búsqueda: lo más parecido arriba, las listas donde sale
//! el artista y el resto en el orden del catálogo.

use crate::{
    assets::Icon,
    context::Target,
    home::{CARD, chip, tracks_of},
    hover::Lit,
    luma::{Content, Luma, Route},
    pages::{cards_of, column, notice, section},
    theme::{self, px},
    widgets::{artwork, explicit_mark, gradient, icon, round_play, row_button, text_button},
};
use gpui::{
    ClickEvent, Context, Div, ElementId, FontWeight, MouseButton, Stateful, div, prelude::*,
};
use luma_core::i18n::{fill, t};
use luma_core::{
    audio::Phase,
    model::{Card, CardKind, Filter, Item, SearchResults, Shelf, Track, TrackKind},
};

/// Orden de los filtros; lo que no está aquí va detrás.
const FILTERS: [&str; 7] = [
    "Canciones",
    "Artistas",
    "Playlists",
    "Listas",
    "Álbumes",
    "Videos",
    "Vídeos",
];
/// Luma solo reproduce música: estos no llevan a nada que pueda abrir.
const UNUSABLE: [&str; 2] = ["Podcasts", "Pódcasts"];

/// Las listas donde sale el artista encontrado.
pub enum Featured {
    Nothing,
    Waiting,
    Ready(Shelf),
}

pub fn is_round(item: &Item) -> bool {
    matches!(item, Item::Card(card) if card.kind == CardKind::Artist)
}

fn is_explicit(item: &Item) -> bool {
    matches!(item, Item::Track(track) if track.explicit)
}

/// De qué tipo es y lo que se sabe de ello.
fn describe(item: &Item) -> (String, String) {
    match item {
        Item::Track(track) => {
            let kind = match track.kind {
                TrackKind::Song => t("Canción"),
                TrackKind::Video => t("Vídeo"),
                TrackKind::Episode => t("Episodio"),
            };
            (kind.into(), track.artist_line())
        }
        Item::Card(card) => {
            let kind = match card.kind {
                CardKind::Artist => t("Artista"),
                CardKind::Album => t("Disco"),
                CardKind::Playlist => t("Lista"),
            };
            // El catálogo suele decirlo con más detalle: sencillo, EP, perfil…
            match card.subtitle.split_once(" • ") {
                Some((_, rest)) if card.kind == CardKind::Playlist => {
                    (t("Lista").into(), rest.to_owned())
                }
                Some(("Single", rest)) => (t("Sencillo").into(), rest.to_owned()),
                Some((kind, rest)) => (kind.to_owned(), rest.to_owned()),
                None => (kind.into(), card.subtitle.clone()),
            }
        }
    }
}

/// «Canción • Artista», «Sencillo • …» o, en un artista, solo «Artista».
fn summary(item: &Item) -> String {
    let (kind, detail) = describe(item);
    if detail.is_empty() || is_round(item) {
        kind
    } else {
        format!("{kind} • {detail}")
    }
}

fn small_line(item: &Item) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .text_size(px(13.))
        .text_color(theme::color(theme::DIM))
        .when(is_explicit(item), |line| line.child(explicit_mark()))
}

/// Segunda línea de un resultado, diciendo de qué tipo es.
pub fn summary_line(item: &Item) -> Div {
    small_line(item).child(div().min_w_0().truncate().child(summary(item)))
}

impl Luma {
    /// Los filtros de esta búsqueda, también mientras carga uno de ellos.
    pub fn search_filters(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let Route::Search { query, filter } = &self.route else {
            return None;
        };
        let (asked, filters) = &self.filters;
        if asked != query || filters.is_empty() {
            return None;
        }
        let all = std::iter::once((t("Todo").to_owned(), None));
        let others = filters
            .iter()
            .map(|f| (f.label.clone(), Some(f.token.clone())));
        let chips = all
            .chain(others)
            .enumerate()
            .map(|(index, (label, token))| {
                let active = token == *filter;
                let route = Route::Search {
                    query: query.clone(),
                    filter: token,
                };
                chip(("filter", index), label, active)
                    .on_click(cx.listener(move |this, _, _, cx| this.open(route.clone(), cx)))
            })
            .collect::<Vec<_>>();
        let row = div().id("search-filters").flex().gap_2().px_6();
        Some(
            row.overflow_x_scroll()
                .restrict_scroll_to_axis()
                .track_scroll(&self.filters_place)
                .children(chips),
        )
    }

    /// Al llegar unos resultados: recuerda sus filtros y, si lo encontrado es
    /// un artista, busca las listas donde sale.
    pub fn settle_search(&mut self, cx: &mut Context<Self>) {
        let (Route::Search { query, filter }, Content::Search(found)) =
            (&self.route, &self.content)
        else {
            return;
        };
        // Los de una búsqueda ya filtrada pueden no traer el que está puesto.
        if filter.is_none() || self.filters.0 != *query {
            self.filters = (query.clone(), order_filters(&found.filters));
        }
        let card = match &found.top {
            Some(Item::Card(card)) if card.kind == CardKind::Artist && filter.is_none() => {
                card.clone()
            }
            _ => return,
        };
        self.featured = Featured::Waiting;
        let (visit, catalog, wanted) = (self.visit, self.catalog.clone(), card.clone());
        let work = cx
            .background_executor()
            .spawn(async move { catalog.open(&wanted) });
        cx.spawn(async move |this, cx| {
            let page = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.visit != visit {
                    return;
                }
                this.featured = Featured::Nothing;
                match page {
                    Ok(page) => {
                        // Así su botón de reproducir responde al momento.
                        this.remember_songs(card.id, page.songs().into());
                        if let Some(shelf) = page.shelves.into_iter().find(only_playlists) {
                            this.featured = Featured::Ready(Shelf {
                                title: fill("Con {}", &[&card.title]),
                                ..shelf
                            });
                        }
                    }
                    Err(error) => log::warn!("Sin listas del artista: {error:#}"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn search_results(&self, results: &SearchResults, cx: &mut Context<Self>) -> Div {
        let mut items: Vec<Item> = Vec::new();
        for item in results.top.iter().chain(&results.items) {
            if !items.iter().any(|known| known.id() == item.id()) {
                items.push(item.clone());
            }
        }
        if items.is_empty() {
            return column().child(notice(t("No hay resultados. Prueba con otras palabras.")));
        }
        let tracks = tracks_of(&items);
        // Con un filtro todo es del mismo tipo: basta la tabla o las carátulas.
        if matches!(&self.route, Route::Search { filter, .. } if filter.is_some()) {
            let cards = cards_of(&items);
            return column()
                .when(!tracks.is_empty(), |page| {
                    page.child(self.track_list("found", &tracks, cx))
                })
                .when(!cards.is_empty(), |page| {
                    page.child(self.card_grid("found", cards, cx))
                });
        }
        let best = results.top.as_ref().map(|top| self.best(top, cx));
        let rows: Vec<_> = items
            .iter()
            .enumerate()
            .skip(usize::from(best.is_some()))
            .map(|(index, item)| self.result_row(index, item, cx))
            .collect();
        let featured = match &self.featured {
            Featured::Nothing => None,
            Featured::Waiting => {
                let name = results.top.as_ref().map_or("", Item::title);
                Some(waiting_shelf(&fill("Con {name}", &[&name])))
            }
            Featured::Ready(shelf) => Some(self.carousel(0, shelf, cx)),
        };
        column()
            .children(best)
            .children(featured)
            .child(div().flex().flex_col().children(rows))
    }

    /// Lo más parecido a lo buscado, a todo lo ancho.
    fn best(&self, item: &Item, cx: &mut Context<Self>) -> Stateful<Div> {
        let side = 92.;
        let (action, playing) = match item {
            Item::Card(card) => (
                self.follow_button("best-follow", card, cx),
                self.is_playing_from(&card.id),
            ),
            Item::Track(track) => (
                self.add_to_list("best-add", track, cx),
                self.is_current(track) && self.status.phase == Phase::Playing,
            ),
        };
        let waiting = self.fetching.as_deref() == Some(item.id());
        let played = item.clone();
        let play = round_play("best-play", 56., playing)
            .when(waiting, |button| button.opacity(0.6))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.play_result(&played, cx);
            }));
        let line = small_line(item)
            .text_size(px(14.))
            .child(div().min_w_0().truncate().child(summary(item)));
        div()
            .id("best")
            .flex()
            .items_center()
            .gap_5()
            .p(px(18.))
            .rounded(px(16.))
            .cursor_pointer()
            .bg(gradient(0xf6fcfe, theme::MIST))
            .border_2()
            .border_color(theme::color(theme::LINE))
            .lit_and(
                |el, amount| {
                    el.border_color(theme::mix(theme::LINE, theme::GLOW, amount))
                        .shadow(crate::widgets::glow_at(amount))
                },
                self.on_aim_item(item, cx),
            )
            .on_mouse_down(MouseButton::Right, self.on_context(Target::item(item), cx))
            .on_click(self.on_result(item, cx))
            .child(artwork(
                item.artwork(),
                side,
                if is_round(item) { side / 2. } else { 12. },
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(28.))
                            .line_height(px(36.))
                            .font_weight(FontWeight::BOLD)
                            .child(item.title().to_owned()),
                    )
                    .child(line),
            )
            .child(action)
            .child(play)
    }

    /// Al pulsar un resultado: una canción suena, lo demás se abre.
    fn on_result(
        &self,
        item: &Item,
        cx: &mut Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static + use<> {
        let this = cx.weak_entity();
        let item = item.clone();
        move |_, _, cx| {
            let _ = this.update(cx, |this, cx| match &item {
                Item::Card(card) => this.open(Route::Card(card.clone()), cx),
                Item::Track(_) => this.play_result(&item, cx),
            });
        }
    }

    /// Reproduce un resultado, o lo pausa si ya es lo que suena.
    fn play_result(&mut self, item: &Item, cx: &mut Context<Self>) {
        match item {
            Item::Card(card) => self.play_card(card.clone(), cx),
            Item::Track(track) if self.is_current(track) => self.toggle_play(cx),
            // Detrás irán parecidas: lo demás que se encontró suele ser la
            // misma canción en otras versiones.
            Item::Track(track) => self.play_all(vec![track.clone()], 0, cx),
        }
    }

    fn result_row(&self, index: usize, item: &Item, cx: &mut Context<Self>) -> Stateful<Div> {
        let side = 56.;
        let radius = if is_round(item) { side / 2. } else { 10. };
        let (kind, detail) = describe(item);
        let current = matches!(item, Item::Track(track) if self.is_current(track));
        let playing = current && self.status.phase == Phase::Playing;
        let veil = div()
            .absolute()
            .top_0()
            .left_0()
            .size(px(side))
            .rounded(px(radius))
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::rgba(0x08749d99))
            .when(!playing, |veil| {
                veil.invisible()
                    .group_hover("result", |style| style.visible())
            })
            .child(icon(
                if playing { Icon::Pause } else { Icon::Play },
                22.,
                theme::WHITE,
            ));
        let line = match item {
            // Cada artista lleva a su página.
            Item::Track(track) => {
                small_line(item).child(self.artist_links(format!("result-{index}"), track, cx))
            }
            Item::Card(_) => small_line(item).child(div().min_w_0().truncate().child(detail)),
        };
        let action = match item {
            Item::Track(track) => self.add_to_list(("result-add", index), track, cx),
            Item::Card(card) => self.follow_button(("result-follow", index), card, cx),
        };
        div()
            .id(("result", index))
            .group("result")
            .flex()
            .items_center()
            .gap_4()
            .h(px(72.))
            .px_2()
            .rounded(px(12.))
            .cursor_pointer()
            .lit_and(
                |el, amount| el.bg(theme::veil_at(amount)),
                self.on_aim_item(item, cx),
            )
            .on_mouse_down(MouseButton::Right, self.on_context(Target::item(item), cx))
            .on_click(self.on_result(item, cx))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .child(artwork(item.artwork(), side, radius))
                    .when(matches!(item, Item::Track(_)), |cover| cover.child(veil)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(15.))
                            .when(current, |title| title.text_color(theme::color(theme::DEEP)))
                            .child(item.title().to_owned()),
                    )
                    .child(line),
            )
            .child(
                // Columna propia, para que las etiquetas queden alineadas.
                div().flex().flex_none().w(px(100.)).child(
                    div()
                        .px(px(8.))
                        .py(px(2.))
                        .rounded(px(6.))
                        .bg(theme::color(theme::RAISED))
                        .text_size(px(12.))
                        .text_color(theme::color(theme::DIM))
                        .child(kind),
                ),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .justify_end()
                    .w(px(120.))
                    .child(action),
            )
    }

    /// «Seguir» o «Guardar», según lo que sea.
    pub fn follow_button(
        &self,
        id: impl Into<ElementId>,
        card: &Card,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let saved = self.library.is_saved(&card.id);
        let label = match (card.kind == CardKind::Artist, saved) {
            (true, true) => t("Siguiendo"),
            (true, false) => t("Seguir"),
            (false, true) => t("Guardado"),
            (false, false) => t("Guardar"),
        };
        let card = card.clone();
        text_button(id, label)
            .when(saved, |button| {
                button
                    .border_color(theme::color(theme::GLOW))
                    .text_color(theme::color(theme::DEEP))
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.toggle_saved(&card, cx);
            }))
    }

    /// Como `add_button`, para una fila que se puede pulsar entera.
    pub fn add_to_list(
        &self,
        id: impl Into<ElementId>,
        track: &Track,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let track = track.clone();
        row_button(id, Icon::Plus, t("Añadir a una lista"), theme::TEXT).on_click(cx.listener(
            move |this, event: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.choose_playlist(vec![track.clone()], event.position(), cx);
            },
        ))
    }
}

fn order_filters(filters: &[Filter]) -> Vec<Filter> {
    let usable = |filter: &&Filter| !UNUSABLE.contains(&filter.label.as_str());
    let mut filters: Vec<Filter> = filters.iter().filter(usable).cloned().collect();
    let place = |label: &str| FILTERS.iter().position(|name| label.starts_with(name));
    filters.sort_by_key(|filter| place(&filter.label).unwrap_or(FILTERS.len()));
    filters
}

fn only_playlists(shelf: &Shelf) -> bool {
    let cards = cards_of(&shelf.items);
    cards.len() == shelf.items.len() && cards.iter().all(|card| card.kind == CardKind::Playlist)
}

/// Guarda el sitio de una estantería para que nada salte cuando llegue.
fn waiting_shelf(title: &str) -> Div {
    let line = |width: f32| {
        div()
            .w(px(width))
            .h(px(12.))
            .rounded_full()
            .bg(theme::color(theme::RAISED))
    };
    let cards = (0..8).map(|_| {
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap_2()
            .w(px(CARD + 12.))
            .p(px(6.))
            .child(artwork(None, CARD, 12.))
            .child(line(120.))
            .child(line(80.))
    });
    section(title).child(div().flex().gap_2().overflow_hidden().children(cards))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_put_music_first_and_drop_podcasts() {
        let given = ["Artistas", "Podcasts", "Canciones", "Perfiles"].map(|label| Filter {
            label: label.into(),
            token: String::new(),
        });
        let labels: Vec<_> = order_filters(&given).into_iter().map(|f| f.label).collect();
        assert_eq!(labels, ["Canciones", "Artistas", "Perfiles"]);
    }
}
