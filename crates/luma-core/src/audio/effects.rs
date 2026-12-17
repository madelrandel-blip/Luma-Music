//! Ecualizador de seis bandas, mono, volumen igualado y fundidos.

use crate::store::Sound;
use rodio::{ChannelCount, SampleRate, Source, source::SeekError};
use std::{
    f32::consts::{FRAC_1_SQRT_2, FRAC_PI_2, TAU},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
    },
    time::Duration,
};

/// Frecuencia central de cada banda, en hercios.
pub const BANDS: [f32; 6] = [60., 150., 400., 1000., 2400., 15000.];
/// Ganancia máxima de una banda, en decibelios.
pub const MAX_GAIN: f32 = 12.;

/// Ajustes compartidos entre la interfaz y el audio que está sonando.
#[derive(Default)]
pub struct Control {
    sound: Mutex<Sound>,
    /// Cambia con cada ajuste: evita bloquear en cada muestra.
    version: AtomicU32,
}

impl Control {
    pub fn set(&self, sound: Sound) {
        *self.sound.lock().unwrap() = sound;
        self.version.fetch_add(1, Ordering::Release);
    }
}

/// Nivel de una canción concreta, que se puede cambiar mientras suena.
pub struct Level {
    /// Factor que iguala su sonoridad a la de las demás.
    gain: AtomicU32,
    /// Duración del fundido, en segundos. Negativa si es de salida.
    fade: AtomicU32,
}

impl Level {
    pub fn new(fade_in: Duration) -> Self {
        Self {
            gain: AtomicU32::new(1f32.to_bits()),
            fade: AtomicU32::new(fade_in.as_secs_f32().to_bits()),
        }
    }

    pub fn set_gain(&self, gain: f32) {
        self.gain.store(gain.to_bits(), Ordering::Relaxed);
    }

    /// La canción se apaga poco a poco y termina.
    pub fn fade_out(&self, length: Duration) {
        let seconds = -length.as_secs_f32().max(0.01);
        self.fade.store(seconds.to_bits(), Ordering::Relaxed);
    }
}

fn read(value: &AtomicU32) -> f32 {
    f32::from_bits(value.load(Ordering::Relaxed))
}

/// Filtro de campana (fórmulas de Robert Bristow-Johnson).
#[derive(Clone, Copy, Default)]
struct Peak {
    b: [f32; 3],
    a: [f32; 2],
}

impl Peak {
    fn new(frequency: f32, gain: f32, rate: f32) -> Self {
        let amplitude = 10f32.powf(gain / 40.);
        let omega = TAU * frequency / rate;
        let alpha = omega.sin() * FRAC_1_SQRT_2;
        let a0 = 1. + alpha / amplitude;
        let middle = -2. * omega.cos() / a0;
        Self {
            b: [
                (1. + alpha * amplitude) / a0,
                middle,
                (1. - alpha * amplitude) / a0,
            ],
            a: [middle, (1. - alpha / amplitude) / a0],
        }
    }

    fn run(&self, memory: &mut [f32; 2], input: f32) -> f32 {
        let output = self.b[0] * input + memory[0];
        memory[0] = self.b[1] * input - self.a[0] * output + memory[1];
        memory[1] = self.b[2] * input - self.a[1] * output;
        output
    }
}

pub struct Tuned<S> {
    inner: S,
    control: Arc<Control>,
    level: Arc<Level>,
    /// Punto del fundido, de 0 (silencio) a 1.
    fade: f32,
    /// Ganancia aplicada; persigue a la pedida para que no se note el cambio.
    /// `None` hasta la primera muestra.
    gain: Option<f32>,
    /// Duración de una muestra, en segundos.
    moment: f32,
    normalize: bool,
    version: Option<u32>,
    mono: bool,
    /// Vacío si el ecualizador no cambia nada.
    peaks: Vec<Peak>,
    /// Compensa las subidas para que el sonido no se sature.
    headroom: f32,
    /// Memoria de cada filtro, por canal.
    memory: Vec<[[f32; 2]; BANDS.len()]>,
    /// Muestras ya procesadas del instante actual, una por canal.
    frame: Vec<f32>,
    at: usize,
}

impl<S: Source> Tuned<S> {
    pub fn new(inner: S, control: Arc<Control>, level: Arc<Level>) -> Self {
        let channels = usize::from(inner.channels().get());
        let moment = 1. / inner.sample_rate().get() as f32;
        let fade = if read(&level.fade) > 0. { 0. } else { 1. };
        Self {
            inner,
            control,
            level,
            fade,
            gain: None,
            moment,
            normalize: false,
            version: None,
            mono: false,
            peaks: Vec::new(),
            headroom: 1.,
            memory: vec![Default::default(); channels],
            frame: Vec::with_capacity(channels),
            at: 0,
        }
    }

    fn update(&mut self) {
        let version = self.control.version.load(Ordering::Acquire);
        if self.version == Some(version) {
            return;
        }
        self.version = Some(version);
        let sound = self.control.sound.lock().unwrap().clone();
        self.mono = sound.mono;
        self.normalize = sound.normalize;
        self.peaks.clear();
        self.headroom = 1.;
        if sound.equalizer && sound.bands.iter().any(|gain| *gain != 0.) {
            let rate = self.inner.sample_rate().get() as f32;
            self.peaks
                .extend(BANDS.iter().zip(sound.bands).map(|(frequency, gain)| {
                    // Por encima de la mitad del muestreo no hay nada que oír.
                    let frequency = frequency.min(rate * 0.45);
                    Peak::new(frequency, gain.clamp(-MAX_GAIN, MAX_GAIN), rate)
                }));
            let boost = sound.bands.iter().copied().fold(0., f32::max);
            self.headroom = 10f32.powf(-boost / 20.);
        }
    }

    fn fill(&mut self) -> Option<()> {
        self.frame.clear();
        self.at = 0;
        for _ in 0..self.memory.len() {
            self.frame.push(self.inner.next()?);
        }
        self.update();
        if self.mono {
            let average = self.frame.iter().sum::<f32>() / self.frame.len() as f32;
            self.frame.fill(average);
        }
        if !self.peaks.is_empty() {
            for (sample, memory) in self.frame.iter_mut().zip(&mut self.memory) {
                let input = *sample * self.headroom;
                let output = self
                    .peaks
                    .iter()
                    .zip(memory)
                    .fold(input, |value, (peak, memory)| peak.run(memory, value));
                *sample = output.clamp(-1., 1.);
            }
        }
        self.apply_level()
    }

    /// `None` cuando el fundido de salida llega al silencio.
    fn apply_level(&mut self) -> Option<()> {
        let wanted = if self.normalize {
            read(&self.level.gain)
        } else {
            1.
        };
        // Los cambios tardan alrededor de medio segundo.
        let gain = self.gain.map_or(wanted, |gain| {
            gain + (wanted - gain) * (self.moment * 4.).min(1.)
        });
        self.gain = Some(gain);
        let length = read(&self.level.fade);
        if length != 0. {
            self.fade = (self.fade + self.moment / length).clamp(0., 1.);
            if length < 0. && self.fade == 0. {
                return None;
            }
        }
        // Curva de potencia constante: en el cruce no baja el volumen total.
        let factor = if self.fade < 1. {
            gain * (self.fade * FRAC_PI_2).sin()
        } else {
            gain
        };
        if factor != 1. {
            for sample in &mut self.frame {
                *sample = (*sample * factor).clamp(-1., 1.);
            }
        }
        Some(())
    }
}

impl<S: Source> Iterator for Tuned<S> {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.at >= self.frame.len() {
            self.fill()?;
        }
        self.at += 1;
        self.frame.get(self.at - 1).copied()
    }
}

impl<S: Source> Source for Tuned<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.inner.current_span_len()
    }

    fn channels(&self) -> ChannelCount {
        self.inner.channels()
    }

    fn sample_rate(&self) -> SampleRate {
        self.inner.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }

    fn try_seek(&mut self, to: Duration) -> Result<(), SeekError> {
        self.frame.clear();
        self.at = 0;
        self.memory.fill(Default::default());
        self.inner.try_seek(to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::buffer::SamplesBuffer;

    const RATE: u32 = 44_100;

    /// Dos canales: un tono a la izquierda y silencio a la derecha.
    fn play(frequency: f32, sound: Sound) -> Vec<f32> {
        let samples: Vec<f32> = (0..RATE)
            .flat_map(|i| [(i as f32 * frequency * TAU / RATE as f32).sin() * 0.2, 0.])
            .collect();
        let control = Arc::new(Control::default());
        control.set(sound);
        let source = SamplesBuffer::new(
            ChannelCount::new(2).unwrap(),
            SampleRate::new(RATE).unwrap(),
            samples,
        );
        Tuned::new(source, control, Arc::new(Level::new(Duration::ZERO))).collect()
    }

    fn peak(samples: &[f32], channel: usize) -> f32 {
        let tail = &samples[samples.len() / 2..];
        tail.iter()
            .skip(channel)
            .step_by(2)
            .fold(0., |m, s| m.max(s.abs()))
    }

    #[test]
    fn flat_settings_do_not_touch_the_sound() {
        let heard = play(
            1000.,
            Sound {
                equalizer: true,
                ..Sound::default()
            },
        );
        assert_eq!(heard.len(), 2 * RATE as usize);
        assert!((peak(&heard, 0) - 0.2).abs() < 0.001 && peak(&heard, 1) == 0.);
    }

    /// Un segundo de señal constante.
    fn steady(level: &Arc<Level>) -> Tuned<SamplesBuffer> {
        let source = SamplesBuffer::new(
            ChannelCount::new(1).unwrap(),
            SampleRate::new(RATE).unwrap(),
            vec![0.5; RATE as usize],
        );
        let control = Arc::new(Control::default());
        control.set(Sound::default());
        Tuned::new(source, control, level.clone())
    }

    #[test]
    fn crossing_songs_keep_the_power_and_the_old_one_ends() {
        let half = Duration::from_millis(500);
        let leaving = Arc::new(Level::new(Duration::ZERO));
        leaving.fade_out(half);
        let old: Vec<f32> = steady(&leaving).collect();
        let new: Vec<f32> = steady(&Arc::new(Level::new(half))).collect();
        assert!(old.len().abs_diff(RATE as usize / 2) < 100, "{}", old.len());
        assert!(new[0] < 0.001 && old[0] > 0.49 && *new.last().unwrap() == 0.5);
        for (old, new) in old.iter().zip(&new) {
            assert!((old * old + new * new - 0.25).abs() < 0.001);
        }
    }

    #[test]
    fn gain_changes_are_gradual() {
        let level = Arc::new(Level::new(Duration::ZERO));
        level.set_gain(0.5);
        let mut song = steady(&level);
        // Si se conoce de antemano se aplica desde el principio.
        assert_eq!(song.next(), Some(0.25));
        level.set_gain(1.);
        let rest: Vec<f32> = song.collect();
        assert!(rest[0] < 0.251 && *rest.last().unwrap() > 0.49);
        assert!(rest.windows(2).all(|pair| pair[1] >= pair[0]));
    }

    #[test]
    fn a_band_only_changes_its_own_frequencies() {
        let sound = Sound {
            equalizer: true,
            bands: [0., 0., 0., -12., 0., 0.],
            ..Sound::default()
        };
        // -12 dB es la cuarta parte de la amplitud.
        assert!((peak(&play(1000., sound.clone()), 0) - 0.05).abs() < 0.005);
        assert!(peak(&play(60., sound), 0) > 0.19);
    }

    #[test]
    fn mono_plays_the_same_on_both_sides() {
        let heard = play(
            1000.,
            Sound {
                mono: true,
                ..Sound::default()
            },
        );
        assert!((peak(&heard, 0) - 0.1).abs() < 0.001);
        assert_eq!(peak(&heard, 0), peak(&heard, 1));
    }
}
