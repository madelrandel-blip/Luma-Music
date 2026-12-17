//! Reproducción de audio.
//!
//! [`Player`] es el mando que usa la interfaz. Nunca bloquea: envía órdenes a
//! un hilo propio y publica el estado en [`Player::status`].

mod direct;
mod effects;
mod loudness;
mod output;
mod source;
mod stream;
mod tool;

use crate::store::Sound;
pub use effects::{BANDS, MAX_GAIN};
use effects::{Control, Level, Tuned};
pub use output::{Output, outputs};
use rodio::MixerDeviceSink;
use source::{Opened, Source};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    thread,
    time::Duration,
};

const TICK: Duration = Duration::from_millis(100);

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Phase {
    #[default]
    Idle,
    Loading,
    Playing,
    Paused,
    /// La canción terminó por sí sola.
    Finished,
    Failed(String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub phase: Phase,
    pub position: Duration,
    /// Duración según el propio archivo; se conoce al empezar a sonar.
    pub duration: Option<Duration>,
    /// Cambia con cada [`Player::play`]; permite descartar estados antiguos.
    pub session: u64,
}

enum Command {
    Load {
        session: u64,
        id: String,
        /// Lo que se solapa con la que está sonando.
        blend: Duration,
    },
    Ready {
        session: u64,
        id: String,
        start: Start,
        audio: Result<Opened, String>,
    },
    Pause(bool),
    Seek(Duration),
    Volume(f32),
    /// Identificador de la salida; vacío, la predeterminada.
    Output(String),
    /// Se desconectó la salida que usaba esta canción.
    Lost {
        session: u64,
    },
}

/// Cómo empieza a sonar una canción recién abierta.
#[derive(Clone, Copy)]
enum Start {
    Blend(Duration),
    /// Por donde iba, en otra salida.
    Resume,
}

pub struct Player {
    commands: Sender<Command>,
    status: Arc<Mutex<Status>>,
    source: Arc<Source>,
    control: Arc<Control>,
}

impl Player {
    pub fn new(cache: PathBuf, tools: PathBuf, cache_limit: u64, volume: f32) -> Self {
        let (commands, inbox) = channel();
        let status = Arc::new(Mutex::new(Status::default()));
        let source = Arc::new(Source::new(cache, tools, cache_limit));
        let control = Arc::new(Control::default());
        let warming = source.clone();
        thread::spawn(move || warming.warm_up());
        let worker = Worker {
            control: control.clone(),
            playing: None,
            leaving: None,
            output: String::new(),
            volume,
            wants_pause: false,
            session: 0,
            outbox: commands.clone(),
            status: status.clone(),
            source: source.clone(),
        };
        thread::Builder::new()
            .name("luma-audio".into())
            .spawn(move || worker.run(inbox))
            .expect("no se pudo crear el hilo de audio");
        Self {
            commands,
            status,
            source,
            control,
        }
    }

    /// Ecualizador y mono; se aplican al momento.
    pub fn set_sound(&self, sound: Sound) {
        self.control.set(sound);
    }

    /// Empieza a reproducir una canción, sustituyendo a la actual.
    pub fn play(&self, id: &str) {
        self.blend(id, Duration::ZERO);
    }

    /// Empieza una canción mientras la actual se apaga durante `blend`.
    pub fn blend(&self, id: &str, blend: Duration) {
        let session = {
            let mut status = self.status.lock().unwrap();
            let session = status.session + 1;
            *status = Status {
                phase: Phase::Loading,
                session,
                ..Status::default()
            };
            session
        };
        self.send(Command::Load {
            session,
            id: id.into(),
            blend,
        });
    }

    pub fn set_paused(&self, paused: bool) {
        self.send(Command::Pause(paused));
    }

    pub fn seek(&self, to: Duration) {
        self.send(Command::Seek(to));
    }

    pub fn set_volume(&self, volume: f32) {
        self.send(Command::Volume(volume.clamp(0., 1.)));
    }

    /// Espacio máximo en disco para canciones, en bytes.
    pub fn set_cache_limit(&self, bytes: u64) {
        self.source.set_cache_limit(bytes);
    }

    /// Salida de audio por su identificador; vacío para la predeterminada.
    pub fn set_output(&self, id: &str) {
        self.send(Command::Output(id.into()));
    }

    /// Descarga versiones más ligeras, a partir de la siguiente canción.
    pub fn set_data_saver(&self, on: bool) {
        self.source.set_data_saver(on);
    }

    pub fn status(&self) -> Status {
        self.status.lock().unwrap().clone()
    }

    /// Adelanta el comienzo de una canción que quizá se pida enseguida.
    pub fn expect(&self, id: &str) {
        let (source, id) = (self.source.clone(), id.to_owned());
        thread::spawn(move || source.expect(&id));
    }

    /// Lo mismo para varias, por orden de preferencia.
    pub fn foresee(&self, ids: Vec<String>) {
        let source = self.source.clone();
        thread::spawn(move || source.foresee(&ids));
    }

    /// Deja una canción lista en caché para que empiece al instante.
    pub fn prepare(&self, id: &str) {
        let (source, id) = (self.source.clone(), id.to_owned());
        thread::spawn(move || {
            if let Err(error) = source.prefetch(&id) {
                log::warn!("No se pudo preparar {id}: {error:#}");
            }
        });
    }

    fn send(&self, command: Command) {
        let _ = self.commands.send(command);
    }
}

/// Una canción con su propia salida de audio.
struct Voice {
    player: rodio::Player,
    level: Arc<Level>,
    id: String,
    /// Ya se aplicó su volumen igualado.
    leveled: bool,
    /// Se cierra después que el reproductor: el orden de los campos importa.
    _output: MixerDeviceSink,
}

impl Voice {
    fn pause(&self, paused: bool) {
        if paused {
            self.player.pause();
        } else {
            self.player.play();
        }
    }

    /// La medida puede llegar cuando la canción ya está sonando.
    fn adjust(&mut self, source: &Source) {
        if !self.leveled
            && let Some(gain) = source.gain(&self.id)
        {
            self.level.set_gain(gain);
            self.leveled = true;
        }
    }
}

struct Worker {
    playing: Option<Voice>,
    /// La anterior, mientras termina de apagarse.
    leaving: Option<Voice>,
    output: String,
    volume: f32,
    wants_pause: bool,
    /// Canción que atiende el hilo; va por detrás de `Status::session` hasta
    /// que llega la orden de cargar la nueva.
    session: u64,
    outbox: Sender<Command>,
    status: Arc<Mutex<Status>>,
    source: Arc<Source>,
    control: Arc<Control>,
}

impl Worker {
    fn run(mut self, inbox: Receiver<Command>) {
        loop {
            match inbox.recv_timeout(TICK) {
                Ok(command) => self.handle(command),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            self.publish();
        }
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::Load { session, id, blend } => {
                self.session = session;
                // En un fundido la anterior sigue hasta que esta pueda sonar.
                self.leaving = self.playing.take().filter(|_| !blend.is_zero());
                self.wants_pause = false;
                self.fetch(id, Start::Blend(blend));
            }
            Command::Ready { session, .. } if session != self.session => {}
            Command::Ready {
                id, start, audio, ..
            } => {
                if let Err(error) = audio.and_then(|audio| self.start(id, audio, start)) {
                    self.report(|status| status.phase = Phase::Failed(error));
                }
            }
            Command::Pause(paused) => {
                self.wants_pause = paused;
                for voice in self.voices() {
                    voice.pause(paused);
                }
            }
            Command::Seek(to) => {
                if let Some(voice) = &self.playing
                    && let Err(error) = voice.player.try_seek(to)
                {
                    log::warn!("No se pudo saltar a {to:?}: {error}");
                }
            }
            Command::Volume(volume) => {
                self.volume = volume;
                for voice in self.voices() {
                    voice.player.set_volume(loudness(volume));
                }
            }
            Command::Output(id) => {
                if self.output != id {
                    self.output = id;
                    self.change_output();
                }
            }
            Command::Lost { session } => {
                if session == self.session {
                    self.change_output();
                }
            }
        }
    }

    /// Abre una canción en otro hilo; vuelve como [`Command::Ready`].
    fn fetch(&self, id: String, start: Start) {
        let (source, outbox) = (self.source.clone(), self.outbox.clone());
        let session = self.session;
        thread::spawn(move || {
            let audio = source.open(&id).map_err(|error| {
                log::error!("No se pudo abrir {id}: {error:#}");
                error.to_string()
            });
            let _ = outbox.send(Command::Ready {
                session,
                id,
                start,
                audio,
            });
        });
    }

    /// Vuelve a abrir lo que suena en la salida que corresponda ahora.
    fn change_output(&mut self) {
        if let Some(voice) = &self.playing {
            self.fetch(voice.id.clone(), Start::Resume);
        }
    }

    fn voices(&self) -> impl Iterator<Item = &Voice> {
        self.playing.iter().chain(&self.leaving)
    }

    fn start(&mut self, id: String, audio: Opened, start: Start) -> Result<(), String> {
        let resume = match (&start, &self.playing) {
            (Start::Resume, Some(voice)) => Some(voice.player.get_pos()),
            // Terminó mientras se volvía a abrir.
            (Start::Resume, None) => return Ok(()),
            (Start::Blend(_), _) => None,
        };
        let (outbox, session) = (self.outbox.clone(), self.session);
        let output = output::open(&self.output, move || {
            let _ = outbox.send(Command::Lost { session });
        })?;
        let player = rodio::Player::connect_new(output.mixer());
        player.set_volume(loudness(self.volume));
        if self.wants_pause {
            player.pause();
        }
        self.report(|status| status.duration = audio.duration);
        let level = match (&self.leaving, start) {
            (Some(old), Start::Blend(blend)) => {
                old.level.fade_out(blend);
                Level::new(blend)
            }
            _ => Level::new(Duration::ZERO),
        };
        let mut voice = Voice {
            player,
            level: Arc::new(level),
            id,
            leveled: false,
            _output: output,
        };
        voice.adjust(&self.source);
        voice.player.append(Tuned::new(
            audio.decoder,
            self.control.clone(),
            voice.level.clone(),
        ));
        if let Some(position) = resume
            && let Err(error) = voice.player.try_seek(position)
        {
            log::warn!("No se pudo retomar en {position:?}: {error}");
        }
        self.playing = Some(voice);
        Ok(())
    }

    /// Cambia el estado público salvo que ya pertenezca a otra canción.
    fn report(&self, change: impl FnOnce(&mut Status)) {
        let mut status = self.status.lock().unwrap();
        if status.session == self.session {
            change(&mut status);
        }
    }

    fn publish(&mut self) {
        if self.leaving.as_ref().is_some_and(|old| old.player.empty()) {
            self.leaving = None;
        }
        let Some(voice) = &mut self.playing else {
            return;
        };
        voice.adjust(&self.source);
        let player = &voice.player;
        if player.empty() {
            self.report(|status| status.phase = Phase::Finished);
            self.playing = None;
            return;
        }
        let phase = if player.is_paused() {
            Phase::Paused
        } else {
            Phase::Playing
        };
        let position = player.get_pos();
        self.report(|status| {
            status.phase = phase;
            status.position = position;
        });
    }
}

/// El oído percibe el volumen de forma no lineal.
fn loudness(volume: f32) -> f32 {
    volume * volume
}
