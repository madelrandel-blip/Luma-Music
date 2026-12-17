//! Comprobación de extremo a extremo contra el servicio real.
//!
//! `cargo run -p luma-core --example probe -- "daft punk"`

use luma_core::{
    audio::{Phase, Player},
    catalog::Catalog,
    model::{CardKind, Item, Page},
    store::Paths,
};
use std::{
    thread::sleep,
    time::{Duration, Instant},
};

fn main() -> anyhow::Result<()> {
    let query = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "daft punk".into());
    let catalog = Catalog::new("es", "MX");

    describe("Novedades", &catalog.page("FEmusic_explore")?);

    let similar = catalog.similar("TiebZllW8As")?;
    println!("Parecidas: {} {:?}", similar.len(), similar.get(1));

    let found = catalog.search(&query, None)?;
    println!(
        "Búsqueda: {} resultados, {} filtros",
        found.items.len(),
        found.filters.len()
    );
    for wanted in [CardKind::Album, CardKind::Playlist, CardKind::Artist] {
        let mut items = found.top.iter().chain(&found.items);
        let card = items.find_map(|item| match item {
            Item::Card(card) if card.kind == wanted => Some(card),
            _ => None,
        });
        if let Some(card) = card {
            let page = catalog.page(&card.id)?;
            describe(&format!("{wanted:?} {}", card.title), &page);
            if let Some(token) = &page.more {
                describe("  continuación", &catalog.more(token)?);
            }
        }
    }

    let Some(Item::Track(track)) = found.items.iter().find(|i| matches!(i, Item::Track(_))) else {
        anyhow::bail!("La búsqueda no devolvió canciones");
    };
    println!("{track:#?}");

    let paths = Paths::system();
    let player = Player::new(paths.audio(), paths.tools(), 500 << 20, 0.15);
    let start = Instant::now();
    player.play(&track.id);
    while player.status().phase == Phase::Loading {
        sleep(Duration::from_millis(50));
    }
    println!("{:?} tras {:?}", player.status(), start.elapsed());
    sleep(Duration::from_secs(2));
    println!("Suena: {:?}", player.status());
    let near_end = track.seconds.unwrap_or(60).saturating_sub(4);
    player.seek(Duration::from_secs(near_end.into()));
    sleep(Duration::from_millis(800));
    println!("Salto a {near_end} s: {:?}", player.status());
    player.set_paused(true);
    sleep(Duration::from_millis(400));
    println!("Pausa: {:?}", player.status());
    player.set_paused(false);
    let start = Instant::now();
    while player.status().phase != Phase::Finished && start.elapsed().as_secs() < 10 {
        sleep(Duration::from_millis(100));
    }
    println!("Final: {:?}", player.status());
    Ok(())
}

fn describe(name: &str, page: &Page) {
    println!(
        "{name}: {:?}",
        page.header.as_ref().map(|h| (&h.title, &h.subtitle))
    );
    for shelf in &page.shelves {
        println!("  [{}] {} elementos", shelf.title, shelf.items.len());
    }
    println!("  continúa: {}", page.more.is_some());
}
