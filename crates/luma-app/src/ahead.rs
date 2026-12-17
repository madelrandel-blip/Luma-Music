//! Adelantarse a lo que se va a escuchar, para que suene al pulsarlo.

use crate::{
    flow::Songs,
    luma::{Content, Luma},
};
use gpui::{App, Context, Window};
use luma_core::model::{Card, Item, Track};
use std::time::Duration;

/// Canciones de una página que se adelantan al abrirla.
const FIRST: usize = 4;
/// Lo que hay que quedarse sobre algo para que cuente como interés.
const DWELL: Duration = Duration::from_millis(120);
/// Tarjetas cuyas canciones se recuerdan.
const CARDS: usize = 12;
/// La siguiente espera a que la actual haya arrancado.
const SETTLE: Duration = Duration::from_millis(1800);

impl Luma {
    /// Para `on_hover` de una canción.
    pub fn on_aim(
        &self,
        track: &Track,
        cx: &mut Context<Self>,
    ) -> impl Fn(&bool, &mut Window, &mut App) + 'static + use<> {
        self.on_aim_item(&Item::Track(track.clone()), cx)
    }

    pub fn on_aim_item(
        &self,
        item: &Item,
        cx: &mut Context<Self>,
    ) -> impl Fn(&bool, &mut Window, &mut App) + 'static + use<> {
        let this = cx.weak_entity();
        let item = item.clone();
        move |over, _, cx| {
            let _ = this.update(cx, |this, cx| this.aim(&item, *over, cx));
        }
    }

    /// El ratón entró o salió de algo que se puede reproducir.
    pub fn aim(&mut self, item: &Item, over: bool, cx: &mut Context<Self>) {
        if !over {
            if self.aimed.as_deref() == Some(item.id()) {
                self.aimed = None;
            }
            return;
        }
        self.aimed = Some(item.id().to_owned());
        let item = item.clone();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DWELL).await;
            this.update(cx, |this, cx| {
                // Pasó de largo.
                if this.aimed.as_deref() != Some(item.id()) {
                    return;
                }
                match item {
                    Item::Track(track) => this.player.expect(&track.id),
                    Item::Card(card) => this.expect_card(card, cx),
                }
            })
        })
        .detach();
    }

    fn expect_card(&mut self, card: Card, cx: &mut Context<Self>) {
        if self.known_songs(&card.id).is_some() {
            return;
        }
        let (catalog, wanted) = (self.catalog.clone(), card.clone());
        let work = cx
            .background_executor()
            .spawn(async move { catalog.open(&wanted) });
        cx.spawn(async move |this, cx| {
            // Si falla ya se verá al pulsarla.
            let Ok(page) = work.await else {
                return;
            };
            let _ = this.update(cx, |this, _| {
                let songs = Songs::of(&page, card.kind);
                this.remember_songs(card.id, songs);
            });
        })
        .detach();
    }

    /// Guarda las canciones de una tarjeta y adelanta la primera.
    pub fn remember_songs(&mut self, card: String, songs: Songs) {
        if let Some(first) = songs.tracks.first() {
            self.player.expect(&first.id);
        }
        self.foreseen.retain(|(id, _)| *id != card);
        self.foreseen.push_back((card, songs));
        if self.foreseen.len() > CARDS {
            self.foreseen.pop_front();
        }
    }

    pub fn known_songs(&self, card: &str) -> Option<&Songs> {
        let mut known = self.foreseen.iter();
        known.find(|(id, _)| id == card).map(|(_, songs)| songs)
    }

    /// Adelanta las primeras canciones de la página recién abierta.
    pub fn foresee_page(&self) {
        let mut songs = match &self.content {
            Content::Search(found) => {
                let items = found.top.iter().chain(&found.items).cloned();
                crate::home::tracks_of(&items.collect::<Vec<_>>())
            }
            _ => self.page_songs(),
        };
        songs.truncate(FIRST);
        if !songs.is_empty() {
            let ids = songs.into_iter().map(|track| track.id).collect();
            self.player.foresee(ids);
        }
    }

    /// Adelanta la siguiente de la cola, por si se salta a ella.
    pub fn foresee_next(&self, cx: &mut Context<Self>) {
        let session = self.status.session;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SETTLE).await;
            this.update(cx, |this, _| {
                if this.status.session == session
                    && let Some(next) = this.queue.peek_next()
                {
                    this.player.expect(&next.id);
                }
            })
        })
        .detach();
    }
}
