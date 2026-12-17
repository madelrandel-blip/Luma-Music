//! Reproduce canciones sin copia en disco y comprueba que se descarguen
//! enteras. Con `RUST_LOG=warn` se ven los tramos rechazados.
//!
//! `cargo run -p luma-core --example whole -- 4NRXx6U8ABQ XXYlFuWEuKI`

use luma_core::{
    audio::{Phase, Player},
    store::Paths,
};
use std::{
    thread::sleep,
    time::{Duration, Instant},
};

fn main() {
    env_logger::init();
    let folder = std::env::temp_dir().join(format!("luma-whole-{}", std::process::id()));
    let player = Player::new(folder.clone(), Paths::system().tools(), 500 << 20, 0.);
    let ids: Vec<String> = std::env::args().skip(1).collect();
    player.foresee(ids.clone());
    for id in ids {
        let start = Instant::now();
        player.play(&id);
        while player.status().phase == Phase::Loading {
            sleep(Duration::from_millis(5));
        }
        let sounds = start.elapsed();
        let file = folder.join(format!("{id}.m4a"));
        while !file.exists() && start.elapsed() < Duration::from_secs(40) {
            sleep(Duration::from_millis(20));
        }
        let whole = file.exists();
        println!(
            "{id}: suena en {sounds:?}; entera: {whole}, en {:?}",
            start.elapsed()
        );
    }
    let _ = std::fs::remove_dir_all(folder);
}
