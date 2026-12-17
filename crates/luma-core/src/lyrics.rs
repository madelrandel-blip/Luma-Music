//! Letras de canciones desde LRCLIB, un catálogo abierto y sin registro.

use crate::{catalog, model::Track};
use anyhow::Result;
use serde::Deserialize;
use std::{collections::HashSet, time::Duration};

const ENDPOINT: &str = "https://lrclib.net/api/search";
/// Diferencia de duración admitida para dar por buena una letra.
const TOLERANCE: f64 = 6.;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// Momento en que se canta; `None` si la letra no está sincronizada.
    pub at: Option<Duration>,
    pub text: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Found {
    duration: Option<f64>,
    plain_lyrics: Option<String>,
    synced_lyrics: Option<String>,
}

/// Busca la letra de una canción. Vacía si no hay ninguna que encaje.
pub fn fetch(track: &Track, seconds: Option<f32>) -> Result<Vec<Line>> {
    let artist = track
        .artists
        .first()
        .map(|a| a.name.as_str())
        .unwrap_or_default();
    let mut response = catalog::agent()
        .get(ENDPOINT)
        .query("track_name", clean_title(&track.title))
        .query("artist_name", artist)
        .call()?;
    let found: Vec<Found> = response.body_mut().read_json()?;
    Ok(choose(&found, seconds.map(f64::from)))
}

/// Prefiere una letra sincronizada que dure lo mismo que la canción; con otra
/// duración los tiempos no coincidirían, así que se usa solo el texto.
///
/// El catálogo lo rellenan sus usuarios y tiene letras puestas en la canción
/// equivocada: entre varias, gana aquella en la que más entradas coinciden.
fn choose(found: &[Found], seconds: Option<f64>) -> Vec<Line> {
    let written = |lines: &Vec<Line>| lines.iter().any(|line| !line.text.is_empty());
    let versions: Vec<(bool, Vec<Line>)> = found
        .iter()
        .flat_map(|entry| {
            let fits = matches!((entry.duration, seconds),
                (Some(a), Some(b)) if (a - b).abs() <= TOLERANCE);
            let synced = entry.synced_lyrics.as_deref().map(parse_synced);
            let plain = entry.plain_lyrics.as_deref().map(parse_plain);
            // Con los tiempos de otra versión solo sirve el texto.
            let synced = synced.filter(written).map(|lines| {
                let strip = |line: Line| Line {
                    at: line.at.filter(|_| fits),
                    ..line
                };
                (fits, lines.into_iter().map(strip).collect())
            });
            synced.or_else(|| plain.filter(written).map(|lines| (false, lines)))
        })
        .collect();
    let words: Vec<HashSet<String>> = versions
        .iter()
        .map(|(_, lines)| vocabulary(lines))
        .collect();
    let votes = |index: usize| {
        let agree = |other: &&HashSet<String>| alike(&words[index], other);
        words.iter().filter(agree).count()
    };
    let Some(popular) = (0..versions.len()).rev().max_by_key(|index| votes(*index)) else {
        return Vec::new();
    };
    let best = (0..versions.len())
        .find(|index| versions[*index].0 && alike(&words[*index], &words[popular]))
        .unwrap_or(popular);
    versions
        .into_iter()
        .nth(best)
        .map(|(_, lines)| lines)
        .unwrap_or_default()
}

fn vocabulary(lines: &[Line]) -> HashSet<String> {
    lines
        .iter()
        .flat_map(|line| line.text.split(|c: char| !c.is_alphanumeric()))
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Dos transcripciones de la misma letra comparten casi todas las palabras.
fn alike(a: &HashSet<String>, b: &HashSet<String>) -> bool {
    a.intersection(b).count() * 2 >= a.union(b).count()
}

fn parse_plain(text: &str) -> Vec<Line> {
    text.lines()
        .map(|line| Line {
            at: None,
            text: line.trim().into(),
        })
        .collect()
}

/// Formato LRC: `[mm:ss.cc] texto`, con una o varias marcas por línea.
fn parse_synced(text: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    for line in text.lines() {
        let mut rest = line.trim();
        let mut times = Vec::new();
        while let Some((mark, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            let Some(time) = parse_mark(mark) else { break };
            times.push(time);
            rest = after.trim_start();
        }
        lines.extend(times.into_iter().map(|at| Line {
            at: Some(at),
            text: rest.into(),
        }));
    }
    lines.sort_by_key(|line| line.at);
    lines
}

fn parse_mark(mark: &str) -> Option<Duration> {
    let (minutes, seconds) = mark.split_once(':')?;
    let total = minutes.parse::<u32>().ok()? as f64 * 60. + seconds.parse::<f64>().ok()?;
    Duration::try_from_secs_f64(total).ok()
}

/// Quita coletillas como «(Official Video)», que impiden encontrar la letra.
fn clean_title(title: &str) -> &str {
    const NOISE: [&str; 8] = [
        "official",
        "oficial",
        "video",
        "vídeo",
        "audio",
        "lyric",
        "letra",
        "visualizer",
    ];
    let cut = title.find(['(', '[']).filter(|at| {
        let tail = title[*at..].to_lowercase();
        *at > 0 && NOISE.iter().any(|word| tail.contains(word))
    });
    cut.map_or(title, |at| &title[..at]).trim()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synced_lines_are_parsed_and_sorted() {
        let lines = parse_synced("[ar:Alguien]\n[00:12.50] dos\n[00:01.00][00:20.00] uno");
        let seen: Vec<_> = lines
            .iter()
            .map(|l| (l.at.unwrap().as_millis(), l.text.as_str()))
            .collect();
        assert_eq!(seen, [(1000, "uno"), (12500, "dos"), (20000, "uno")]);
    }

    #[test]
    fn timing_is_ignored_when_the_length_differs() {
        let found = [Found {
            duration: Some(300.),
            plain_lyrics: Some("hola".into()),
            synced_lyrics: Some("[00:01.00] hola".into()),
        }];
        assert_eq!(choose(&found, Some(200.))[0].at, None);
        assert!(choose(&found, Some(301.))[0].at.is_some());
        assert!(choose(&[], Some(200.)).is_empty());
    }

    #[test]
    fn blank_entries_are_skipped() {
        let entry = |synced: &str| Found {
            duration: Some(200.),
            plain_lyrics: None,
            synced_lyrics: Some(synced.into()),
        };
        let found = [entry("[00:01.00]\n[00:02.00] "), entry("[00:03.00] hola")];
        assert_eq!(choose(&found, Some(200.))[0].text, "hola");
        assert!(choose(&found[..1], Some(200.)).is_empty());
    }

    #[test]
    fn a_mislabelled_entry_loses_to_the_majority() {
        let entry = |plain: &str, synced: Option<&str>| Found {
            duration: Some(200.),
            plain_lyrics: Some(plain.into()),
            synced_lyrics: synced.map(Into::into),
        };
        let wrong = || {
            entry(
                "every second counts",
                Some("[00:01.00] every second counts"),
            )
        };
        let right = || entry("pensaba que contigo iba", None);
        let timed = || entry("", Some("[00:02.00] Pensaba que contigo iba"));
        let pick = |found: &[Found]| choose(found, Some(200.)).remove(0);
        assert_eq!(
            pick(&[wrong(), right(), timed()]).at,
            Some(Duration::from_secs(2))
        );
        assert_eq!(
            pick(&[wrong(), right(), right()]).text,
            "pensaba que contigo iba"
        );
    }

    #[test]
    fn only_video_suffixes_are_removed() {
        assert_eq!(clean_title("Tusa (Official Video)"), "Tusa");
        assert_eq!(
            clean_title("Touch (feat. Paul Williams)"),
            "Touch (feat. Paul Williams)"
        );
        assert_eq!(clean_title("(Video) Tema"), "(Video) Tema");
    }
}
