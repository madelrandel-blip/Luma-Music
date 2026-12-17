//! Lo escuchado durante el último mes, para saber qué suena más.

use crate::model::{Card, CardKind, Track};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const MONTH: u64 = 30 * 24 * 60 * 60;
/// Más que de sobra para un mes: solo evita que el archivo crezca sin fin.
const PLAYS_LIMIT: usize = 10_000;
/// Lo que tiene que sonar una canción para contar como escuchada.
const HEARD: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct History {
    /// Cuándo, en segundos desde 1970, y qué canción; de antigua a reciente.
    plays: Vec<(u64, String)>,
    tracks: HashMap<String, Track>,
    /// Fotos de los artistas ya consultadas.
    artists: HashMap<String, Card>,
}

/// ¿Ha sonado lo bastante? De una canción corta basta la mitad.
pub fn is_heard(position: Duration, length: Option<Duration>) -> bool {
    position >= length.map_or(HEARD, |length| HEARD.min(length / 2))
}

fn now() -> u64 {
    let time = SystemTime::now().duration_since(UNIX_EPOCH);
    time.unwrap_or_default().as_secs()
}

impl History {
    /// Primer registro, a partir de las recientes: una escucha de cada una.
    pub fn from_recent(recent: &[Track]) -> Self {
        let mut history = Self::default();
        for track in recent.iter().rev() {
            history.add_at(now(), track);
        }
        history
    }

    pub fn add(&mut self, track: &Track) {
        self.add_at(now(), track);
    }

    fn add_at(&mut self, time: u64, track: &Track) {
        self.plays.push((time, track.id.clone()));
        self.tracks.insert(track.id.clone(), track.clone());
        let start = time.saturating_sub(MONTH);
        let extra = self.plays.len().saturating_sub(PLAYS_LIMIT);
        let old = self.plays.iter().take_while(|play| play.0 < start).count();
        self.plays.drain(..old.max(extra));
        if old.max(extra) > 0 {
            let plays = &self.plays;
            self.tracks
                .retain(|id, _| plays.iter().any(|play| play.1 == *id));
        }
    }

    /// Olvida lo escuchado, no las fotos.
    pub fn clear(&mut self) {
        self.plays.clear();
        self.tracks.clear();
    }

    /// Escuchas de este mes, de la más reciente a la más antigua.
    fn month(&self) -> impl Iterator<Item = &Track> {
        let start = now().saturating_sub(MONTH);
        let plays = self.plays.iter().rev();
        plays
            .take_while(move |play| play.0 >= start)
            .filter_map(|play| self.tracks.get(&play.1))
    }

    /// Las más escuchadas; a igualdad, la que sonó hace menos.
    pub fn top_tracks(&self, limit: usize) -> Vec<Track> {
        let tracks = self.month().map(|track| (track.id.as_str(), 1, track));
        let top = ranked(tracks).into_iter().take(limit);
        top.cloned().collect()
    }

    /// Los artistas más escuchados. El principal de una canción cuenta el
    /// doble que los invitados. Sin foto mientras no se haya consultado.
    pub fn top_artists(&self, limit: usize) -> Vec<Card> {
        let credits = self.month().flat_map(|track| {
            track.artists.iter().enumerate().filter_map(|(at, artist)| {
                let weight = if at == 0 { 2 } else { 1 };
                Some((artist.id.as_deref()?, weight, artist))
            })
        });
        let top = ranked(credits).into_iter().take(limit);
        top.filter_map(|artist| {
            let id = artist.id.clone()?;
            Some(self.artists.get(&id).cloned().unwrap_or(Card {
                kind: CardKind::Artist,
                id,
                title: artist.name.clone(),
                subtitle: "Artista".into(),
                artwork: None,
            }))
        })
        .collect()
    }

    pub fn remember_artist(&mut self, card: Card) {
        self.artists.insert(card.id.clone(), card);
    }
}

/// Ordena por puntos. Entre iguales manda el orden de aparición.
fn ranked<'a, T>(entries: impl Iterator<Item = (&'a str, u32, &'a T)>) -> Vec<&'a T> {
    let mut places: HashMap<&str, usize> = HashMap::new();
    let mut scores: Vec<(u32, &T)> = Vec::new();
    for (id, points, value) in entries {
        let place = *places.entry(id).or_insert(scores.len());
        match scores.get_mut(place) {
            Some(score) => score.0 += points,
            None => scores.push((points, value)),
        }
    }
    scores.sort_by_key(|score| std::cmp::Reverse(score.0));
    scores.into_iter().map(|score| score.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Link;

    fn track(id: &str, artists: &[&str]) -> Track {
        Track {
            id: id.into(),
            artists: artists
                .iter()
                .map(|name| Link {
                    name: (*name).into(),
                    id: Some((*name).into()),
                })
                .collect(),
            ..Track::default()
        }
    }

    #[test]
    fn the_most_played_come_first() {
        let mut history = History::default();
        for track in [
            track("a", &["Uno"]),
            track("b", &["Dos", "Tres"]),
            track("a", &["Uno"]),
            track("c", &["Tres"]),
        ] {
            history.add(&track);
        }
        let tracks: Vec<_> = history.top_tracks(2).into_iter().map(|t| t.id).collect();
        assert_eq!(tracks, ["a", "c"]);
        let artists: Vec<_> = history.top_artists(9).into_iter().map(|a| a.id).collect();
        assert_eq!(artists, ["Uno", "Tres", "Dos"]);
    }

    #[test]
    fn last_month_is_forgotten() {
        let mut history = History::default();
        history.add_at(now() - MONTH - 60, &track("vieja", &["Uno"]));
        assert!(history.top_tracks(9).is_empty());
        history.add(&track("nueva", &["Uno"]));
        assert_eq!(history.tracks.len(), 1);
    }

    #[test]
    fn short_songs_count_at_half() {
        let seconds = Duration::from_secs;
        assert!(!is_heard(seconds(29), Some(seconds(200))));
        assert!(is_heard(seconds(30), None));
        assert!(is_heard(seconds(20), Some(seconds(40))));
    }
}
