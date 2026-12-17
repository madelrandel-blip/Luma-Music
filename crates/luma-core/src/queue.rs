//! Cola de reproducción.
//!
//! Detrás de la canción actual van primero las que añadió el usuario y luego
//! el resto de la lista, el disco o la radio de donde salió.

use crate::model::Track;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Queue {
    tracks: Vec<Track>,
    position: usize,
    /// Cuántas de las que siguen a la actual añadió el usuario.
    added: usize,
    repeat: Repeat,
    /// Orden previo a mezclar; `Some` mientras la mezcla está activa.
    original: Option<Vec<Track>>,
}

impl Queue {
    pub fn tracks(&self) -> &[Track] {
        &self.tracks
    }

    pub fn position(&self) -> usize {
        self.position
    }

    pub fn current(&self) -> Option<&Track> {
        self.tracks.get(self.position)
    }

    pub fn repeat(&self) -> Repeat {
        self.repeat
    }

    pub fn is_shuffled(&self) -> bool {
        self.original.is_some()
    }

    /// Canciones por sonar que añadió el usuario.
    pub fn added(&self) -> usize {
        self.added.min(self.upcoming())
    }

    /// Canciones por sonar, sin contar la actual.
    pub fn upcoming(&self) -> usize {
        self.tracks.len().saturating_sub(self.position + 1)
    }

    /// Saca las que añadió el usuario.
    fn take_added(&mut self) -> Vec<Track> {
        let (first, count) = (self.position + 1, self.added());
        self.added = 0;
        if count == 0 {
            return Vec::new();
        }
        self.tracks.drain(first..first + count).collect()
    }

    /// Las pone justo detrás de la actual.
    fn put_added(&mut self, added: Vec<Track>) {
        let first = (self.position + 1).min(self.tracks.len());
        self.added = added.len();
        self.tracks.splice(first..first, added);
    }

    /// Sustituye la cola y empieza en `start`. Conserva repetición, mezcla y
    /// lo que había añadido el usuario.
    pub fn replace(&mut self, tracks: Vec<Track>, start: usize) {
        let added = self.take_added();
        let reshuffle = self.original.take().is_some();
        self.position = start.min(tracks.len().saturating_sub(1));
        self.tracks = tracks;
        if reshuffle {
            self.shuffle(seed());
        }
        self.put_added(added);
    }

    /// Pasa a otra canción. Lo añadido por el usuario sigue yendo detrás,
    /// salvo que se salte a una de ellas: las anteriores se dan por oídas.
    pub fn jump(&mut self, index: usize) -> Option<&Track> {
        if index >= self.tracks.len() {
            return None;
        }
        let (first, added) = (self.position + 1, self.added());
        if (first..first + added).contains(&index) {
            self.added = first + added - index - 1;
            self.position = index;
        } else if index != self.position {
            let moved = self.take_added();
            let before = if index > self.position { added } else { 0 };
            self.position = index - before;
            self.put_added(moved);
        }
        self.current()
    }

    /// La que sonaría después. `natural` indica que la actual terminó sola,
    /// único caso en el que cuenta repetir una canción.
    fn next_index(&self, natural: bool) -> Option<usize> {
        if self.tracks.is_empty() {
            return None;
        }
        if natural && self.repeat == Repeat::One {
            return Some(self.position);
        }
        match self.position + 1 {
            next if next < self.tracks.len() => Some(next),
            _ if self.repeat == Repeat::All => Some(0),
            _ => None,
        }
    }

    pub fn peek_next(&self) -> Option<&Track> {
        self.next_index(true).map(|i| &self.tracks[i])
    }

    pub fn advance(&mut self, natural: bool) -> Option<&Track> {
        let next = self.next_index(natural)?;
        self.jump(next)
    }

    pub fn back(&mut self) -> Option<&Track> {
        let previous = match self.position {
            0 if self.repeat == Repeat::All => self.tracks.len().checked_sub(1)?,
            0 => return None,
            i => i - 1,
        };
        self.jump(previous)
    }

    /// Pone una canción justo detrás de la actual.
    pub fn play_next(&mut self, track: Track) {
        let mut added = self.take_added();
        added.insert(0, track);
        self.put_added(added);
    }

    /// Añade detrás de lo que ya había añadido el usuario.
    pub fn append(&mut self, tracks: Vec<Track>) {
        let mut added = self.take_added();
        added.extend(tracks);
        if self.tracks.is_empty() && !added.is_empty() {
            let first = added.remove(0);
            if let Some(original) = &mut self.original {
                original.push(first.clone());
            }
            self.tracks.push(first);
        }
        self.put_added(added);
    }

    /// Olvida lo que añadió el usuario y no ha sonado.
    pub fn clear_added(&mut self) {
        self.take_added();
    }

    /// Completa la lista que suena con las canciones que faltaban por llegar.
    /// Con la mezcla activa se reparten entre las que quedan.
    pub fn grow(&mut self, tracks: Vec<Track>) {
        let Some(original) = &mut self.original else {
            self.tracks.extend(tracks);
            return;
        };
        original.extend(tracks.iter().cloned());
        let added = self.take_added();
        let first = (self.position + 1).min(self.tracks.len());
        self.tracks.extend(tracks);
        scramble(&mut self.tracks[first..], seed());
        self.put_added(added);
    }

    /// Añade al final las que aún no estén.
    pub fn extend(&mut self, tracks: Vec<Track>) {
        for track in tracks {
            if self.tracks.iter().all(|queued| queued.id != track.id) {
                if let Some(original) = &mut self.original {
                    original.push(track.clone());
                }
                self.tracks.push(track);
            }
        }
    }

    /// Quita una canción que no sea la actual.
    pub fn remove(&mut self, index: usize) -> bool {
        if index >= self.tracks.len() || index == self.position {
            return false;
        }
        let mine = self.is_added(index);
        let removed = self.tracks.remove(index);
        if index < self.position {
            self.position -= 1;
        }
        if mine {
            self.added -= 1;
        } else {
            self.forget_original(&removed.id);
        }
        true
    }

    /// ¿La añadió el usuario y está por sonar?
    pub fn is_added(&self, index: usize) -> bool {
        index > self.position && index <= self.position + self.added()
    }

    fn forget_original(&mut self, id: &str) {
        if let Some(original) = &mut self.original
            && let Some(at) = original.iter().position(|track| track.id == id)
        {
            original.remove(at);
        }
    }

    /// Cambia de sitio una canción por sonar. Si acaba entre las añadidas
    /// por el usuario pasa a ser una de ellas, y al revés.
    pub fn move_to(&mut self, from: usize, to: usize) -> bool {
        let waiting = self.position + 1..self.tracks.len();
        if from == to || !waiting.contains(&from) || !waiting.contains(&to) {
            return false;
        }
        let added = self.added();
        let (was, will) = (self.is_added(from), self.is_added(to));
        let track = self.tracks.remove(from);
        if was && !will {
            if let Some(original) = &mut self.original {
                original.push(track.clone());
            }
        } else if will && !was {
            self.forget_original(&track.id);
        }
        self.added = added + usize::from(will) - usize::from(was);
        self.tracks.insert(to, track);
        true
    }

    pub fn cycle_repeat(&mut self) {
        self.repeat = match self.repeat {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        };
    }

    pub fn toggle_shuffle(&mut self) {
        let added = self.take_added();
        if let Some(mut original) = self.original.take() {
            let place = |track: &Track| original.iter().position(|t| t.id == track.id);
            let current = self.current().cloned();
            self.position = match current.as_ref().and_then(place) {
                Some(at) => at,
                // La añadió el usuario: va detrás de la última que no.
                None => {
                    let heard = &self.tracks[..self.position.min(self.tracks.len())];
                    let at = heard.iter().rev().find_map(place).map_or(0, |at| at + 1);
                    if let Some(current) = current {
                        original.insert(at, current);
                    }
                    at
                }
            };
            self.tracks = original;
        } else {
            self.shuffle(seed());
        }
        self.put_added(added);
    }

    /// Mezcla todo dejando la actual al principio.
    fn shuffle(&mut self, state: u64) {
        self.original = Some(self.tracks.clone());
        if self.tracks.is_empty() {
            return;
        }
        self.tracks.swap(0, self.position);
        self.position = 0;
        scramble(&mut self.tracks[1..], state);
    }
}

/// Baraja con xorshift64: de sobra para canciones.
fn scramble(tracks: &mut [Track], mut state: u64) {
    for i in (1..tracks.len()).rev() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        tracks.swap(i, (state % (i as u64 + 1)) as usize);
    }
}

fn seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64 | 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn queue(n: usize, start: usize) -> Queue {
        let tracks = (0..n)
            .map(|i| Track {
                id: i.to_string(),
                ..Track::default()
            })
            .collect();
        let mut q = Queue::default();
        q.replace(tracks, start);
        q
    }

    #[test]
    fn extending_skips_what_is_already_queued() {
        let mut q = queue(3, 2);
        q.toggle_shuffle();
        q.extend(queue(5, 0).tracks().to_vec());
        assert_eq!(q.tracks().len(), 5);
        q.toggle_shuffle();
        assert_eq!(q.tracks().len(), 5);
        assert_eq!(id(q.current()), Some("2"));
        assert_eq!(id(q.advance(true)), Some("3"));
    }

    fn id(track: Option<&Track>) -> Option<&str> {
        track.map(|t| t.id.as_str())
    }

    #[test]
    fn stops_at_the_end_unless_repeating() {
        let mut q = queue(2, 1);
        assert!(q.advance(true).is_none());
        assert_eq!(id(q.current()), Some("1"));
        q.cycle_repeat();
        assert_eq!(id(q.advance(true)), Some("0"));
        assert_eq!(id(q.back()), Some("1"));
    }

    #[test]
    fn repeat_one_only_applies_when_the_track_ends() {
        let mut q = queue(3, 0);
        q.cycle_repeat();
        q.cycle_repeat();
        assert_eq!(id(q.advance(true)), Some("0"));
        assert_eq!(id(q.advance(false)), Some("1"));
    }

    #[test]
    fn shuffle_keeps_current_and_restores_order() {
        let mut q = queue(20, 7);
        q.toggle_shuffle();
        assert_eq!(id(q.current()), Some("7"));
        let mut ids: Vec<usize> = q.tracks().iter().map(|t| t.id.parse().unwrap()).collect();
        ids.sort();
        assert_eq!(ids, (0..20).collect::<Vec<_>>());
        q.advance(false);
        let playing = q.current().unwrap().id.clone();
        q.toggle_shuffle();
        assert_eq!(q.current().unwrap().id, playing);
        assert!(
            q.tracks()
                .iter()
                .enumerate()
                .all(|(i, t)| t.id == i.to_string())
        );
    }

    #[test]
    fn removing_keeps_the_current_track() {
        let mut q = queue(4, 2);
        assert!(q.remove(0));
        assert_eq!(id(q.current()), Some("2"));
        assert!(!q.remove(q.position()));
    }

    fn song(id: &str) -> Track {
        Track {
            id: id.into(),
            ..Track::default()
        }
    }

    fn ids(q: &Queue) -> Vec<&str> {
        q.tracks().iter().map(|t| t.id.as_str()).collect()
    }

    #[test]
    fn what_the_user_adds_goes_before_the_rest() {
        let mut q = queue(3, 0);
        q.append(vec![song("a"), song("b")]);
        q.append(vec![song("c")]);
        q.play_next(song("z"));
        assert_eq!(ids(&q), ["0", "z", "a", "b", "c", "1", "2"]);
        assert_eq!(id(q.advance(true)), Some("z"));
        assert_eq!(q.added(), 3);
        // Otra lista no se lleva por delante lo añadido.
        q.replace(vec![song("x"), song("y")], 0);
        assert_eq!(ids(&q), ["x", "a", "b", "c", "y"]);
        // Ni saltar a una canción de más adelante o volver atrás.
        assert_eq!(id(q.jump(4)), Some("y"));
        assert_eq!(ids(&q), ["x", "y", "a", "b", "c"]);
        assert_eq!(id(q.back()), Some("x"));
        assert_eq!(ids(&q), ["x", "a", "b", "c", "y"]);
        q.jump(2);
        assert_eq!((id(q.current()), q.added()), (Some("b"), 1));
        q.clear_added();
        assert_eq!(ids(&q), ["x", "a", "b", "y"]);
    }

    #[test]
    fn shuffling_respects_what_the_user_added() {
        let mut q = queue(10, 3);
        q.append(vec![song("a"), song("b")]);
        q.toggle_shuffle();
        assert_eq!(ids(&q)[..3], ["3", "a", "b"]);
        q.advance(true);
        q.grow(vec![song("10"), song("11")]);
        assert_eq!(ids(&q)[..3], ["3", "a", "b"]);
        assert_eq!(q.tracks().len(), 14);
        q.toggle_shuffle();
        assert_eq!(ids(&q)[3..7], ["3", "a", "b", "4"]);
        assert_eq!(id(q.current()), Some("a"));
    }

    #[test]
    fn songs_move_between_sections() {
        let mut q = queue(4, 0);
        q.append(vec![song("a"), song("b")]);
        assert!(q.move_to(4, 1));
        assert_eq!(
            (ids(&q), q.added()),
            (vec!["0", "2", "a", "b", "1", "3"], 3)
        );
        assert!(q.move_to(1, 5));
        assert_eq!(
            (ids(&q), q.added()),
            (vec!["0", "a", "b", "1", "3", "2"], 2)
        );
        assert!(!q.move_to(0, 2) && !q.move_to(2, 9));
        assert!(q.remove(1));
        assert_eq!(q.added(), 1);
    }

    #[test]
    fn adding_to_an_empty_queue_starts_it() {
        let mut q = Queue::default();
        q.append(vec![song("a"), song("b")]);
        assert_eq!((id(q.current()), q.added()), (Some("a"), 1));
        q.play_next(song("c"));
        assert_eq!(ids(&q), ["a", "c", "b"]);
    }

    #[test]
    fn empty_queue_is_harmless() {
        let mut q = queue(0, 5);
        q.cycle_repeat();
        q.toggle_shuffle();
        assert!(q.advance(true).is_none() && q.back().is_none() && q.current().is_none());
    }
}
