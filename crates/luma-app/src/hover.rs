//! Paso del ratón con transición. Los estilos `hover` de gpui cambian de golpe;
//! aquí cada elemento recuerda cuándo se le entró o salió y se dibuja a medio
//! camino. Solo se redibuja mientras dura algún cambio: en reposo no cuesta nada.

use gpui::{App, Div, ElementId, InteractiveElement, Stateful, StatefulInteractiveElement, Window};
use std::{cell::RefCell, time::Instant};

/// Lo que tarda en encenderse o apagarse, en segundos.
const TIME: f32 = 0.16;

struct Turn {
    id: ElementId,
    over: bool,
    from: f32,
    at: Instant,
}

impl Turn {
    fn value(&self) -> f32 {
        let moved = self.at.elapsed().as_secs_f32() / TIME;
        if self.over {
            (self.from + moved).min(1.)
        } else {
            (self.from - moved).max(0.)
        }
    }

    fn settled(&self) -> bool {
        let value = self.value();
        if self.over { value >= 1. } else { value <= 0. }
    }
}

thread_local! {
    /// Pocos a la vez: los que están encendidos y los que se apagan.
    static TURNS: RefCell<Vec<Turn>> = const { RefCell::new(Vec::new()) };
}

/// Cuánto está encendido, de 0 a 1, ya suavizado.
pub fn level(id: &ElementId) -> f32 {
    TURNS.with_borrow(|turns| {
        turns.iter().find(|turn| &turn.id == id).map_or(0., |turn| {
            let value = turn.value();
            value * value * (3. - 2. * value)
        })
    })
}

fn turn(id: &ElementId, over: bool) {
    TURNS.with_borrow_mut(|turns| {
        turns.retain(|turn| !(turn.settled() && !turn.over));
        match turns.iter_mut().find(|turn| &turn.id == id) {
            Some(turn) if turn.over != over => {
                // Da la vuelta desde donde estaba, sin saltos.
                *turn = Turn {
                    id: id.clone(),
                    over,
                    from: turn.value(),
                    at: Instant::now(),
                };
            }
            Some(_) => {}
            None if over => turns.push(Turn {
                id: id.clone(),
                over,
                from: 0.,
                at: Instant::now(),
            }),
            None => {}
        }
    });
}

/// Hay alguna transición a medias: hace falta otro cuadro.
pub fn busy() -> bool {
    TURNS.with_borrow(|turns| turns.iter().any(|turn| !turn.settled()))
}

/// Al cambiar de página desaparecen elementos sin avisar de que el ratón salió.
pub fn reset() {
    TURNS.with_borrow_mut(Vec::clear);
}

pub trait Lit: Sized {
    /// Pinta el elemento según cuánto está encendido (de 0 a 1).
    fn lit(self, paint: impl FnOnce(Self, f32) -> Self) -> Self;
    /// Igual, para un elemento que además quiere saber del paso del ratón.
    fn lit_and(
        self,
        paint: impl FnOnce(Self, f32) -> Self,
        also: impl Fn(&bool, &mut Window, &mut App) + 'static,
    ) -> Self;
}

impl Lit for Stateful<Div> {
    fn lit(self, paint: impl FnOnce(Self, f32) -> Self) -> Self {
        self.lit_and(paint, |_, _, _| {})
    }

    fn lit_and(
        mut self,
        paint: impl FnOnce(Self, f32) -> Self,
        also: impl Fn(&bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        let Some(id) = self.interactivity().element_id.clone() else {
            return self;
        };
        let value = level(&id);
        let element = if value > 0. { paint(self, value) } else { self };
        element.on_hover(move |over, window, cx| {
            turn(&id, *over);
            window.refresh();
            also(over, window, cx);
        })
    }
}
