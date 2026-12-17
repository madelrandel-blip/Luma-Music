//! La rueda del ratón desliza en vez de saltar.
//!
//! GPUI mueve el contenido de golpe con cada muesca. Aquí se recogen las
//! muescas antes de que lleguen a nadie y se reparten en pasos pequeños, uno
//! por fotograma, así que vale para cualquier cosa que se desplace. Un panel
//! táctil ya manda pasos finos y pasa sin tocarse.

use gpui::{
    App, DispatchPhase, IntoElement, MouseDownEvent, Pixels, PlatformInput, Point, ScrollDelta,
    ScrollEvent, ScrollSource, Styled, TouchPhase, Window, canvas, point, px,
};
use std::{cell::RefCell, rc::Rc, time::Instant};

/// Cuánto se avanza por muesca respecto a lo que haría GPUI, que se queda
/// corto: con esto son unos 105 píxeles, como en un navegador.
const REACH: f32 = 1.35;
/// Rapidez con la que alcanza su sitio, por segundo.
const SPEED: f32 = 20.;
/// Un fotograma muy tardío no debe convertirse en un salto.
const LONGEST: f32 = 0.05;

/// Muelle sin rebote para un eje: lo que falta por recorrer y a qué velocidad
/// se reduce, en píxeles.
#[derive(Clone, Copy, Debug, Default)]
struct Spring {
    left: f32,
    speed: f32,
    /// Parte de un píxel que aún no se ha podido mover.
    rest: f32,
}

impl Spring {
    fn push(&mut self, distance: f32) {
        if distance * self.left < 0. {
            // Al cambiar de sentido se obedece en el acto.
            *self = Self::default();
        }
        self.left += distance;
    }

    /// Avanza `time` segundos y dice cuántos píxeles enteros hay que mover.
    /// En fracciones, el texto temblaría al deslizarse.
    fn step(&mut self, time: f32, scale: f32) -> f32 {
        let fade = (-SPEED * time).exp();
        let drive = self.speed + SPEED * self.left;
        let left = (self.left + drive * time) * fade;
        self.speed = (self.speed - SPEED * drive * time) * fade;
        self.rest += self.left - left;
        self.left = left;
        if self.left.abs() < 0.5 && self.speed.abs() < 15. {
            self.rest += self.left;
            self.left = 0.;
            self.speed = 0.;
        }
        let whole = (self.rest * scale).round() / scale;
        self.rest -= whole;
        whole
    }

    fn is_still(&self) -> bool {
        self.left == 0.
    }
}

#[derive(Default)]
struct Glide {
    x: Spring,
    y: Spring,
    /// Último fotograma, mientras se está moviendo.
    last: Option<Instant>,
    /// Fotogramas y el más lento, para poder medirlo.
    frames: u32,
    began: Option<Instant>,
    slowest: f32,
}

#[derive(Clone, Default)]
pub struct Wheel(Rc<RefCell<Glide>>);

impl Wheel {
    /// Elemento invisible que recoge la rueda. Debe ser el primero de la
    /// ventana: los avisos llegan en el orden en que se dibuja.
    pub fn catcher(&self) -> impl IntoElement + use<> {
        let wheel = self.clone();
        canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                let glide = wheel.clone();
                window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                    // Los pasos que reparte esto mismo vuelven a pasar por aquí.
                    if phase == DispatchPhase::Capture && !event.delta.precise() {
                        cx.stop_propagation();
                        glide.push(event.delta.pixel_delta(window.line_height()), window);
                    }
                });
                // Al pulsar, lo señalado tiene que quedarse quieto.
                window.on_mouse_event(move |_: &MouseDownEvent, phase, _, _| {
                    if phase == DispatchPhase::Capture {
                        wheel.stop();
                    }
                });
            },
        )
        .absolute()
        .size_0()
    }

    pub fn stop(&self) {
        let mut glide = self.0.borrow_mut();
        glide.x = Spring::default();
        glide.y = Spring::default();
    }

    fn push(&self, delta: Point<Pixels>, window: &mut Window) {
        let mut glide = self.0.borrow_mut();
        glide.x.push(delta.x / px(1.) * REACH);
        glide.y.push(delta.y / px(1.) * REACH);
        if glide.last.is_none() {
            let now = Instant::now();
            glide.last = Some(now);
            glide.began = Some(now);
            glide.frames = 0;
            glide.slowest = 0.;
            drop(glide);
            self.next(window);
        }
    }

    fn next(&self, window: &mut Window) {
        let wheel = self.clone();
        window.on_next_frame(move |window, cx| wheel.advance(window, cx));
    }

    fn advance(&self, window: &mut Window, cx: &mut App) {
        let mut glide = self.0.borrow_mut();
        let now = Instant::now();
        let time = glide.last.map_or(0., |last| (now - last).as_secs_f32());
        glide.last = Some(now);
        glide.frames += 1;
        glide.slowest = glide.slowest.max(time);
        let scale = window.scale_factor();
        let time = time.min(LONGEST);
        let moved = point(px(glide.x.step(time, scale)), px(glide.y.step(time, scale)));
        let done = glide.x.is_still() && glide.y.is_still();
        if done {
            glide.last = None;
            if let Some(began) = glide.began.take() {
                log::debug!(
                    "Rueda: {} fotogramas en {:?}, el más lento de {:.0} ms",
                    glide.frames,
                    began.elapsed(),
                    glide.slowest * 1000.
                );
            }
        }
        // Lo que sigue puede volver a entrar aquí.
        drop(glide);
        if !done {
            self.next(window);
        }
        if moved != Point::default() {
            let step = ScrollEvent {
                // Donde esté ahora: GPUI toma de aquí la posición del ratón.
                position: window.mouse_position(),
                delta: ScrollDelta::Pixels(moved),
                modifiers: window.modifiers(),
                touch_phase: TouchPhase::Moved,
                source: ScrollSource::Pointer,
            };
            window.dispatch_event(PlatformInput::Scroll(step), cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(spring: &mut Spring, time: f32) -> Vec<f32> {
        let mut steps = Vec::new();
        while !spring.is_still() {
            steps.push(spring.step(time, 1.));
            assert!(steps.len() < 1000, "no se detiene");
        }
        steps
    }

    #[test]
    fn a_notch_travels_exactly_its_distance_without_bouncing() {
        for time in [1. / 144., 1. / 60., 1. / 25.] {
            let mut spring = Spring::default();
            spring.push(-105.);
            let steps = run(&mut spring, time);
            assert!(steps.iter().all(|step| *step <= 0. && step.fract() == 0.));
            assert_eq!(steps.iter().sum::<f32>(), -105.);
            // Ni de golpe ni eterno.
            assert!(steps.len() > 5 && steps.len() as f32 * time < 0.7);
        }
    }

    #[test]
    fn turning_back_is_immediate() {
        let mut spring = Spring::default();
        spring.push(300.);
        spring.step(0.016, 1.);
        spring.push(-100.);
        assert!(run(&mut spring, 0.016).iter().all(|step| *step <= 0.));
    }
}
