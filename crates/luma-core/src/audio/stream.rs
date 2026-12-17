//! Búfer de audio que se puede leer mientras todavía se descarga.

use std::{
    io::{self, Read, Seek, SeekFrom},
    sync::{Arc, Condvar, Mutex},
    time::Duration,
};

/// Espera máxima por datos nuevos antes de dar la lectura por fallida.
const STALL: Duration = Duration::from_secs(20);

#[derive(Default)]
struct State {
    data: Vec<u8>,
    failed: bool,
}

pub struct AudioBuffer {
    total: usize,
    state: Mutex<State>,
    grew: Condvar,
}

impl AudioBuffer {
    pub fn new(total: usize) -> Arc<Self> {
        Arc::new(Self {
            total,
            state: Mutex::default(),
            grew: Condvar::new(),
        })
    }

    pub fn complete(data: Vec<u8>) -> Arc<Self> {
        Arc::new(Self {
            total: data.len(),
            state: Mutex::new(State {
                data,
                failed: false,
            }),
            grew: Condvar::new(),
        })
    }

    pub fn push(&self, bytes: &[u8]) {
        self.state.lock().unwrap().data.extend_from_slice(bytes);
        self.grew.notify_all();
    }

    pub fn fail(&self) {
        self.state.lock().unwrap().failed = true;
        self.grew.notify_all();
    }

    /// Presta lo descargado hasta ahora.
    pub fn with_downloaded<T>(&self, f: impl FnOnce(&[u8]) -> T) -> T {
        f(&self.state.lock().unwrap().data)
    }

    pub fn total(&self) -> usize {
        self.total
    }

    /// Presta los datos si ya están todos.
    pub fn with_complete<T>(&self, f: impl FnOnce(&[u8]) -> T) -> Option<T> {
        let state = self.state.lock().unwrap();
        (state.data.len() >= self.total).then(|| f(&state.data))
    }

    pub fn reader(self: &Arc<Self>) -> AudioReader {
        AudioReader {
            buffer: self.clone(),
            at: 0,
            veil: None,
        }
    }

    /// Para abrir un MP4 sin esperar a que se descargue entero. El
    /// decodificador empieza recorriendo todos los segmentos hasta el final;
    /// en ese recorrido, lo que hay desde el primero (`segments`) se le
    /// enseña como un único bloque vacío. Cuando vuelve al principio para
    /// reproducir ya ve el archivo real.
    pub fn opening_reader(self: &Arc<Self>, segments: usize) -> AudioReader {
        let mut header = [0; 16];
        // Tamaño de 64 bits: un 1, el tipo y después el tamaño.
        header[3] = 1;
        header[4..8].copy_from_slice(b"free");
        let length = self.total.saturating_sub(segments) as u64;
        header[8..].copy_from_slice(&length.to_be_bytes());
        AudioReader {
            buffer: self.clone(),
            at: 0,
            veil: (length > 16).then_some(Veil {
                from: segments,
                header,
                crossed: false,
            }),
        }
    }
}

pub struct AudioReader {
    buffer: Arc<AudioBuffer>,
    at: usize,
    veil: Option<Veil>,
}

struct Veil {
    from: usize,
    header: [u8; 16],
    /// Ya se llegó al final: la próxima vuelta atrás es para reproducir.
    crossed: bool,
}

impl Read for AudioReader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.at >= self.buffer.total || out.is_empty() {
            return Ok(0);
        }
        let mut out = out;
        if let Some(veil) = &mut self.veil {
            if self.at >= veil.from {
                let count = out.len().min(self.buffer.total - self.at);
                for (index, byte) in out[..count].iter_mut().enumerate() {
                    let place = self.at - veil.from + index;
                    *byte = veil.header.get(place).copied().unwrap_or(0);
                }
                self.at += count;
                veil.crossed = self.at == self.buffer.total;
                return Ok(count);
            }
            let real = out.len().min(veil.from - self.at);
            out = &mut out[..real];
        }
        let state = self.buffer.state.lock().unwrap();
        let (state, wait) = self
            .buffer
            .grew
            .wait_timeout_while(state, STALL, |s| !s.failed && s.data.len() <= self.at)
            .unwrap();
        let Some(available) = state.data.get(self.at..).filter(|rest| !rest.is_empty()) else {
            let kind = if wait.timed_out() {
                io::ErrorKind::TimedOut
            } else {
                io::ErrorKind::ConnectionAborted
            };
            return Err(io::Error::new(kind, "la descarga se interrumpió"));
        };
        let count = available.len().min(out.len());
        out[..count].copy_from_slice(&available[..count]);
        self.at += count;
        Ok(count)
    }
}

impl Seek for AudioReader {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let target = match to {
            SeekFrom::Start(at) => Some(at),
            SeekFrom::End(delta) => (self.buffer.total as u64).checked_add_signed(delta),
            SeekFrom::Current(delta) => (self.at as u64).checked_add_signed(delta),
        };
        let target = target.ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        self.at = target as usize;
        self.veil
            .take_if(|veil| veil.crossed && self.at <= veil.from);
        Ok(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    #[test]
    fn reads_wait_for_the_download() {
        let buffer = AudioBuffer::new(6);
        let mut reader = buffer.reader();
        let writer = thread::spawn(move || {
            for chunk in [b"lu", b"ma", b"!!"] {
                thread::sleep(Duration::from_millis(5));
                buffer.push(chunk);
            }
        });
        let mut text = String::new();
        reader.read_to_string(&mut text).unwrap();
        assert_eq!(text, "luma!!");
        writer.join().unwrap();
    }

    #[test]
    fn opening_does_not_wait_for_the_segments() {
        let buffer = AudioBuffer::new(100);
        buffer.push(b"inicio");
        let mut reader = buffer.opening_reader(6);
        let mut seen = Vec::new();
        reader.read_to_end(&mut seen).unwrap();
        assert_eq!(seen.len(), 100);
        assert_eq!(&seen[..14], b"inicio\0\0\0\x01free");
        assert_eq!(seen[21], 94);
        // Al volver al principio ya se lee el archivo de verdad.
        buffer.push(&[7; 94]);
        reader.seek(SeekFrom::Start(0)).unwrap();
        seen.clear();
        reader.read_to_end(&mut seen).unwrap();
        assert_eq!(seen[6..], [7; 94]);
    }

    #[test]
    fn a_failed_download_is_an_error_not_the_end() {
        let buffer = AudioBuffer::new(6);
        buffer.push(b"lu");
        buffer.fail();
        let mut data = Vec::new();
        assert!(buffer.reader().read_to_end(&mut data).is_err());
        assert_eq!(data, b"lu");
    }
}
