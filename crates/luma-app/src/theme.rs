//! Identidad visual: una sala blanca y silenciosa donde solo brilla lo que
//! señalas. El celeste es la única luz: marca el foco y lo que está sonando.

use gpui::{Hsla, Pixels, Rgba, rgb, rgba};
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};

static DARK: AtomicBool = AtomicBool::new(false);
/// Negro puro sobre el tema oscuro: en pantallas OLED los píxeles negros se apagan.
static AMOLED: AtomicBool = AtomicBool::new(false);

thread_local! {
    static ZOOM: Cell<f32> = const { Cell::new(1.) };
}

pub const GROUND: u32 = 0xf5f7f8;
/// Línea tenue del fondo, como la de un televisor.
pub const SCAN: u32 = 0xebeff1;
pub const PANEL: u32 = 0xffffff;
pub const RAISED: u32 = 0xe6eaed;
pub const LINE: u32 = 0xb8c0c6;
pub const TEXT: u32 = 0x3d444a;
pub const DIM: u32 = 0x626b73;
/// Brillo: bordes, barras y halos.
pub const GLOW: u32 = 0x34beed;
/// El mismo celeste, oscurecido para que se lea como texto o icono.
pub const DEEP: u32 = 0x08749d;
pub const MIST: u32 = 0xdaf4fd;
pub const ALERT: u32 = 0xb3261e;
/// Blanco sobre color, en los dos temas: no se oscurece como `PANEL`.
pub const WHITE: u32 = 0xfffffe;

pub fn set_dark(dark: bool) {
    DARK.store(dark, Ordering::Relaxed);
}

/// Full Amoled: oscuro, con negro puro de fondo.
pub fn set_amoled(amoled: bool) {
    AMOLED.store(amoled, Ordering::Relaxed);
}

pub fn is_dark() -> bool {
    DARK.load(Ordering::Relaxed)
}

/// El mismo papel en el tema oscuro: una sala en penumbra con la misma luz celeste.
fn night(hex: u32) -> u32 {
    match hex {
        GROUND => 0x14181b,
        SCAN => 0x181d21,
        PANEL => 0x1f2529,
        RAISED => 0x2b3338,
        LINE => 0x46525a,
        TEXT => 0xe4e9ec,
        DIM => 0x9ba7af,
        DEEP => 0x62cff3,
        MIST => 0x173a48,
        ALERT => 0xf0675d,
        // Celestes pálidos de fondos y degradados.
        0xd7f2fb | 0xd3f0fb => 0x1d3d4a,
        0xc4ecfa => 0x1c4150,
        0xeaf8fd => 0x1a2a31,
        0xf6fcfe => 0x1c2429,
        other => other,
    }
}

/// Full Amoled: el fondo y los paneles en negro puro; solo bordes, texto y la
/// luz celeste se encienden.
fn amoled(hex: u32) -> u32 {
    match hex {
        GROUND | SCAN | PANEL => 0x000000,
        RAISED => 0x111416,
        LINE => 0x2c3439,
        MIST => 0x0a2731,
        0xd7f2fb | 0xd3f0fb => 0x0b2a35,
        0xc4ecfa => 0x0d2f3b,
        0xeaf8fd => 0x061419,
        0xf6fcfe => 0x07090a,
        other => night(other),
    }
}

pub const FONT: &str = "Varela Round";

pub fn set_zoom(zoom: f32) {
    ZOOM.set(zoom);
}

/// Medida de la interfaz, ampliada según el zoom elegido.
pub fn px(value: f32) -> Pixels {
    gpui::px(value * ZOOM.get())
}

pub fn color(hex: u32) -> Rgba {
    rgb(if !is_dark() {
        hex
    } else if AMOLED.load(Ordering::Relaxed) {
        amoled(hex)
    } else {
        night(hex)
    })
}

pub fn hsla(hex: u32) -> Hsla {
    color(hex).into()
}

/// Velo celeste para estados de paso del ratón.
pub fn veil() -> Rgba {
    rgba(0x34beed26)
}

/// El velo a medio aparecer, de 0 a 1.
pub fn veil_at(amount: f32) -> Rgba {
    let mut veil = veil();
    veil.a *= amount;
    veil
}

/// Un color que aparece sobre lo que tenga detrás, de 0 a 1.
pub fn tint(hex: u32, amount: f32) -> Rgba {
    let mut tint = color(hex);
    tint.a *= amount;
    tint
}

/// Un color a medio camino de otro, de 0 a 1.
pub fn mix(from: u32, to: u32, amount: f32) -> Rgba {
    let (a, b) = (color(from), color(to));
    let step = |x: f32, y: f32| x + (y - x) * amount;
    Rgba {
        r: step(a.r, b.r),
        g: step(a.g, b.g),
        b: step(a.b, b.b),
        a: step(a.a, b.a),
    }
}
