//! Sonoridad de una canción según la norma ITU-R BS.1770, para que todas se
//! oigan igual de fuertes.

use rodio::Source;
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, SQRT_2};

/// Sonoridad a la que se llevan todas, en LUFS.
const TARGET: f64 = -14.;
/// Margen que se deja al subir una canción floja, en decibelios.
const CEILING: f64 = -1.;
/// Por debajo de esto es silencio y no cuenta.
const SILENCE: f64 = -70.;
/// Un bloque son cuatro tramos de 100 ms y avanza de tramo en tramo.
const PARTS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Loudness {
    lufs: f64,
    /// Muestra más alta, en valor absoluto.
    peak: f64,
}

impl Loudness {
    /// Factor que iguala la canción a las demás. Nunca la hace saturar.
    pub fn gain(&self) -> f32 {
        let wanted = TARGET - self.lufs;
        let room = CEILING - 20. * self.peak.max(1e-6).log10();
        let decibels = wanted.min(room.max(0.)).clamp(-24., 12.);
        10f64.powf(decibels / 20.) as f32
    }

    /// Recorre la canción entera. `None` si es silencio o demasiado corta.
    pub fn measure(source: impl Source) -> Option<Self> {
        let channels = usize::from(source.channels().get());
        let rate = f64::from(source.sample_rate().get());
        let weighting = weighting(rate);
        let part_length = (rate / 10.) as usize * channels;
        let mut memory = vec![[[0f64; 2]; 2]; channels];
        let (mut parts, mut sum, mut peak) = (Vec::new(), 0., 0f64);
        for (index, sample) in source.enumerate() {
            let sample = f64::from(sample);
            peak = peak.max(sample.abs());
            let memory = &mut memory[index % channels];
            let mut value = sample;
            for (filter, memory) in weighting.iter().zip(memory) {
                value = filter.run(memory, value);
            }
            sum += value * value;
            if (index + 1) % part_length == 0 {
                parts.push(sum / (part_length / channels) as f64);
                sum = 0.;
            }
        }
        let blocks: Vec<f64> = parts
            .windows(PARTS)
            .map(|parts| parts.iter().sum::<f64>() / PARTS as f64)
            .collect();
        let heard = mean_above(&blocks, SILENCE)?;
        // Los pasajes flojos no deben arrastrar la media de la canción.
        let power = mean_above(&blocks, lufs(heard) - 10.)?;
        Some(Self {
            lufs: lufs(power),
            peak,
        })
    }
}

fn lufs(power: f64) -> f64 {
    -0.691 + 10. * power.log10()
}

fn mean_above(blocks: &[f64], limit: f64) -> Option<f64> {
    let loud = blocks.iter().filter(|power| lufs(**power) > limit);
    let (sum, count) = loud.fold((0., 0), |(sum, count), power| (sum + power, count + 1));
    (count > 0).then(|| sum / f64::from(count))
}

struct Filter {
    b: [f64; 3],
    a: [f64; 2],
}

impl Filter {
    fn run(&self, memory: &mut [f64; 2], input: f64) -> f64 {
        let output = self.b[0] * input + memory[0];
        memory[0] = self.b[1] * input - self.a[0] * output + memory[1];
        memory[1] = self.b[2] * input - self.a[1] * output;
        output
    }
}

/// Los dos filtros de la norma, que imitan la sensibilidad del oído: uno
/// realza los agudos y otro quita los graves extremos.
fn weighting(rate: f64) -> [Filter; 2] {
    let shelf = {
        let k = (PI * 1681.974450955533 / rate).tan();
        let damping = k * SQRT_2;
        let high = 10f64.powf(3.999843853973347 / 20.);
        let band = high.powf(0.4996667741545416);
        let a0 = 1. + damping + k * k;
        Filter {
            b: [
                (high + band * damping + k * k) / a0,
                2. * (k * k - high) / a0,
                (high - band * damping + k * k) / a0,
            ],
            a: [2. * (k * k - 1.) / a0, (1. - damping + k * k) / a0],
        }
    };
    let rumble = {
        let k = (PI * 38.13547087602444 / rate).tan();
        let damping = k / 0.5003270373238773;
        let a0 = 1. + damping + k * k;
        Filter {
            b: [1., -2., 1.],
            a: [2. * (k * k - 1.) / a0, (1. - damping + k * k) / a0],
        }
    };
    [shelf, rumble]
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::{ChannelCount, SampleRate, buffer::SamplesBuffer};
    use std::f32::consts::TAU;

    fn tone(rate: u32, level: impl Fn(usize) -> f32) -> SamplesBuffer {
        let samples: Vec<f32> = (0..rate as usize * 10)
            .flat_map(|i| {
                let wave = (i as f32 * 997. * TAU / rate as f32).sin();
                [wave * level(i / rate as usize), 0.]
            })
            .collect();
        SamplesBuffer::new(
            ChannelCount::new(2).unwrap(),
            SampleRate::new(rate).unwrap(),
            samples,
        )
    }

    #[test]
    fn matches_the_reference_tone_of_the_standard() {
        // La norma fija -3,01 LUFS para 997 Hz a plena escala en un canal.
        for rate in [44_100, 48_000] {
            let measured = Loudness::measure(tone(rate, |_| 1.)).unwrap();
            assert!((measured.lufs + 3.01).abs() < 0.05, "{measured:?}");
        }
    }

    #[test]
    fn quiet_passages_do_not_count() {
        let full = Loudness::measure(tone(48_000, |_| 0.5)).unwrap();
        let mixed = tone(48_000, |second| if second < 5 { 0.5 } else { 0.01 });
        assert!((Loudness::measure(mixed).unwrap().lufs - full.lufs).abs() < 0.5);
        assert_eq!(Loudness::measure(tone(48_000, |_| 0.)), None);
    }

    #[test]
    fn gain_lowers_loud_songs_and_never_clips() {
        let loud = Loudness {
            lufs: -8.,
            peak: 1.,
        };
        assert!((loud.gain() - 0.501).abs() < 0.001);
        let quiet = Loudness {
            lufs: -30.,
            peak: 0.5,
        };
        assert!(quiet.gain() > 1. && f64::from(quiet.gain()) * quiet.peak < 0.9);
        let dynamic = Loudness {
            lufs: -20.,
            peak: 1.,
        };
        assert_eq!(dynamic.gain(), 1.);
    }
}
