//! Página de un artista: portada a lo ancho, populares y discografía.

use crate::{
    context::Target,
    home::{chip, tracks_of},
    images,
    luma::{Luma, Route},
    pages::{cards_of, section},
    theme::{self, px},
    widgets::gradient,
};
use gpui::{
    Context, Div, FontWeight, ObjectFit, div, img, linear_color_stop, linear_gradient, prelude::*,
    relative, rgba,
};
use luma_core::i18n::t;
use luma_core::model::{Card, CardKind, Header, Page, Shelf, Track};

/// Alto de la portada.
pub const BANNER: f32 = 320.;
const POPULAR: usize = 5;
const POPULAR_OPEN: usize = 10;

impl Luma {
    pub fn artist_page(&self, card: &Card, page: &Page, cx: &mut Context<Self>) -> Div {
        let header = page.header.clone().unwrap_or_default();
        let card = Card {
            title: header.title.clone(),
            subtitle: header.subtitle.clone(),
            // La portada es apaisada: en la biblioteca queda mejor la foto.
            artwork: card.artwork.clone().or(header.artwork.clone()),
            ..card.clone()
        };
        let mut shelves: Vec<(usize, &Shelf)> = page.shelves.iter().enumerate().collect();
        let songs_first = shelves
            .first()
            .is_some_and(|(_, shelf)| !tracks_of(&shelf.items).is_empty());
        let popular = songs_first.then(|| shelves.remove(0).1);
        let (records, rest): (Vec<_>, Vec<_>) = shelves
            .into_iter()
            .partition(|(_, shelf)| is_records(shelf));
        div()
            .flex()
            .flex_col()
            .gap_6()
            .child(banner(&header))
            .child(self.page_actions(page.songs(), Some(Target::Card(card)), cx))
            .children(popular.map(|shelf| self.popular(shelf, cx)))
            .when(!records.is_empty(), |page| {
                page.child(self.discography(&records, cx))
            })
            .children(
                rest.into_iter()
                    .map(|(index, shelf)| self.carousel(index, shelf, cx)),
            )
    }

    fn popular(&self, shelf: &Shelf, cx: &mut Context<Self>) -> Div {
        let known = tracks_of(&shelf.items);
        let more = shelf.link.is_some() || known.len() > POPULAR;
        let (mut tracks, limit, label) = if self.popular_open {
            let all = self.popular.clone().unwrap_or_else(|| known.clone());
            (all, POPULAR_OPEN, t("Mostrar menos"))
        } else {
            (known.clone(), POPULAR, t("Ver más"))
        };
        tracks.truncate(limit);
        let link = shelf.link.clone();
        section(t("Populares"))
            .child(self.track_list("popular", &tracks, cx))
            .when(more, |section| {
                section.child(
                    div().flex().child(
                        div()
                            .id("popular-more")
                            .px_2()
                            .cursor_pointer()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::color(theme::DIM))
                            .hover(|style| style.text_color(theme::color(theme::DEEP)))
                            .child(label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.toggle_popular(link.clone(), &known, cx);
                            })),
                    ),
                )
            })
    }

    /// La página trae cinco; las demás están en la lista completa.
    fn toggle_popular(&mut self, link: Option<String>, known: &[Track], cx: &mut Context<Self>) {
        self.popular_open = !self.popular_open;
        cx.notify();
        if self.popular.is_some() || !self.popular_open {
            return;
        }
        // Mientras llegan se ven las que ya había.
        self.popular = Some(known.to_vec());
        let Some(link) = link else { return };
        let (visit, catalog) = (self.visit, self.catalog.clone());
        let work = cx
            .background_executor()
            .spawn(async move { catalog.page(&link) });
        cx.spawn(async move |this, cx| {
            let found = work.await;
            this.update(cx, |this, cx| {
                if this.visit != visit {
                    return;
                }
                match found {
                    Ok(page) => this.popular = Some(page.songs()),
                    Err(error) => {
                        log::warn!("No se pudieron cargar más populares: {error:#}");
                        // Para poder volver a intentarlo.
                        this.popular = None;
                        this.popular_open = false;
                        this.notice(t("No se pudieron cargar más canciones").into(), cx);
                    }
                }
                cx.notify();
            })
        })
        .detach();
    }

    fn discography(&self, records: &[(usize, &Shelf)], cx: &mut Context<Self>) -> Div {
        let chosen = self.record_kind.min(records.len() - 1);
        let (index, shelf) = records[chosen];
        // El nombre ya lo dice el filtro.
        let untitled = Shelf {
            title: String::new(),
            ..shelf.clone()
        };
        let chips = records.iter().enumerate().map(|(at, (_, shelf))| {
            chip(("records", at), shelf.title.clone(), at == chosen).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.record_kind = at;
                    cx.notify();
                },
            ))
        });
        section(t("Discografía"))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .children(chips.collect::<Vec<_>>())
                    .child(div().flex_1())
                    .child(self.show_all(("records-all", index), shelf, cx)),
            )
            .child(self.carousel(index, &untitled, cx))
    }

    pub fn show_all(
        &self,
        id: (&'static str, usize),
        shelf: &Shelf,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let route = Route::Shelf(shelf.clone());
        div()
            .id(id)
            .flex_none()
            .pl_2()
            .cursor_pointer()
            .text_color(theme::color(theme::DEEP))
            .hover(|style| style.underline())
            .child(t("Mostrar todo"))
            .on_click(cx.listener(move |this, _, _, cx| this.open(route.clone(), cx)))
    }
}

/// Solo discos: la discografía, no las listas donde aparece.
fn is_records(shelf: &Shelf) -> bool {
    let cards = cards_of(&shelf.items);
    !shelf.title.is_empty()
        && cards.len() == shelf.items.len()
        && cards.iter().all(|card| card.kind == CardKind::Album)
}

fn banner(header: &Header) -> Div {
    let long = header.title.chars().count() > 18;
    let corner = px(16.);
    // Oscurece el pie para que el nombre se lea sobre cualquier foto.
    let shade = linear_gradient(
        180.,
        linear_color_stop(rgba(0x06344700), 0.),
        linear_color_stop(rgba(0x063447d9), 1.),
    );
    div()
        .relative()
        .mx(px(-24.))
        .mt(px(-20.))
        .h(px(BANNER))
        .rounded_t(corner)
        .bg(gradient(0x5cc6ea, 0x0f7fae))
        .children(header.artwork.as_deref().map(|url| {
            img(images::wide(url, 1440, 600))
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .rounded_t(corner)
                .object_fit(ObjectFit::Cover)
        }))
        .child(
            div()
                .absolute()
                .bottom_0()
                .left_0()
                .w_full()
                .h(px(200.))
                .bg(shade),
        )
        .child(
            div()
                .absolute()
                .bottom_0()
                .left_0()
                .w_full()
                .px(px(24.))
                .pb(px(20.))
                .border_b_3()
                .border_color(theme::color(theme::GLOW))
                .text_color(theme::color(theme::WHITE))
                .child(
                    div()
                        .line_clamp(2)
                        .text_size(px(if long { 46. } else { 72. }))
                        .line_height(relative(1.1))
                        .font_weight(FontWeight::BOLD)
                        .child(header.title.clone()),
                )
                .child(div().pt_2().truncate().child(header.subtitle.clone())),
        )
}
