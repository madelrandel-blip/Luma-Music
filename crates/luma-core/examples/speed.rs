//! Cuánto tarda en sonar una canción: en frío, señalada antes y adelantada.
//!
//! Usa una caché temporal. `cargo run -p luma-core --example speed`

use luma_core::audio::{Phase, Player};
use std::{
    thread::sleep,
    time::{Duration, Instant},
};

fn main() {
    let folder = std::env::temp_dir().join(format!("luma-speed-{}", std::process::id()));
    let tools = luma_core::store::Paths::system().tools();
    let player = Player::new(folder.join("audio"), tools, 500 << 20, 0.02);
    sleep(Duration::from_secs(2));
    let time = |name: &str, id: &str| {
        let start = Instant::now();
        player.play(id);
        while player.status().phase == Phase::Loading {
            sleep(Duration::from_millis(5));
        }
        println!("{name}: {:?} {:?}", start.elapsed(), player.status().phase);
        sleep(Duration::from_secs(4));
    };
    time("en frío", "JseJETvMtHY");
    time("en frío", "fPczdTA1xU0");
    player.expect("tdS3ijuqxW4");
    sleep(Duration::from_millis(600));
    time("señalada 0,6 s antes", "tdS3ijuqxW4");
    player.foresee(vec!["KYZlT2iYRh8".into(), "P9L_ZWVPX4g".into()]);
    sleep(Duration::from_secs(5));
    time("adelantada", "P9L_ZWVPX4g");
    time("en disco", "JseJETvMtHY");
    let _ = std::fs::remove_dir_all(folder);
}
