//! Recomendaciones y listas largas contra el servicio real.
//!
//! `cargo run -p luma-core --example mixes`

use luma_core::{
    catalog::Catalog,
    model::{Card, CardKind, Item},
};
use std::time::Instant;

fn main() -> anyhow::Result<()> {
    let catalog = Catalog::new("es", "MX");
    let card = |id: &str| Card {
        kind: CardKind::Playlist,
        id: id.into(),
        title: "Prueba".into(),
        subtitle: "Prueba".into(),
        artwork: None,
    };
    let found = catalog.search("coldplay", None)?;
    let artist = found
        .top
        .iter()
        .chain(&found.items)
        .find_map(|item| match item {
            Item::Card(card) if card.kind == CardKind::Artist => Some(card.id.clone()),
            _ => None,
        });
    let mut ids = vec!["luma:mix:XXYlFuWEuKI,yKNxeF4KMsY".to_owned()];
    ids.extend(artist.map(|id| format!("luma:artist:{id}")));
    for id in ids {
        let start = Instant::now();
        let songs = catalog.open(&card(&id))?.songs();
        println!("{id}: {} en {:?}", songs.len(), start.elapsed());
        for track in songs.iter().take(8) {
            println!("   {} — {}", track.title, track.artist_line());
        }
    }
    let queued = catalog.similar("XXYlFuWEuKI")?;
    let more = catalog.keep_going(&queued)?;
    println!("Cola de {}: {} más", queued.len(), more.len());

    let found = catalog.search("top 500 canciones playlist", None)?;
    for item in found.top.iter().chain(&found.items) {
        if let Item::Card(card) = item
            && card.kind == CardKind::Playlist
        {
            let start = Instant::now();
            let page = catalog.open(card)?;
            let rest = page.more.as_deref().map(|token| catalog.rest(token));
            let rest = rest.map(|tracks| tracks.len());
            let (first, time) = (page.songs().len(), start.elapsed());
            println!(
                "{} ({}): {first} + {rest:?} en {time:?}",
                card.title, card.subtitle
            );
        }
    }
    Ok(())
}
