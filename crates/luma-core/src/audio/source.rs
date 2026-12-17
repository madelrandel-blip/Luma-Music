//! De un identificador de canción a audio reproducible: caché, descarga y
//! decodificación.

use super::{
    direct::{Direct, Unavailable},
    loudness::Loudness,
    stream::{AudioBuffer, AudioReader},
    tool::Extractor,
};
use crate::{catalog, local};
use anyhow::{Context, Result, bail, ensure};
use rodio::{Decoder, Source as _, decoder::DecoderBuilder};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime},
};

/// El servidor limita la velocidad de las peticiones sin rango o muy grandes.
const CHUNK: usize = 1 << 20;
/// Primer tramo pequeño para empezar a sonar cuanto antes.
const FIRST_CHUNK: usize = 1 << 18;
const ATTEMPTS: u32 = 3;
/// Comienzos que se guardan en memoria, de un cuarto de mega cada uno.
const HEADS: usize = 40;
/// Las direcciones caducan a las seis horas.
const HEAD_LIFE: Duration = Duration::from_secs(4 * 60 * 60);
/// Búsquedas adelantadas a la vez.
const MAX_COMING: usize = 3;
/// Direcciones nuevas que se piden si se corta una descarga. La última, al
/// programa de repuesto.
const RENEWALS: u32 = 4;
const LOUDNESS: &str = "loudness.json";

/// Audio listo para sonar.
pub struct Opened {
    pub decoder: Decoder<AudioReader>,
    pub duration: Option<Duration>,
}

impl Head {
    fn new(url: String, bytes: Vec<u8>, total: usize) -> Self {
        Self {
            url,
            bytes: Arc::new(bytes),
            total,
            at: Instant::now(),
        }
    }
}

pub struct Source {
    http: ureq::Agent,
    direct: Direct,
    /// Solo se usa si lo directo falla.
    extractor: Extractor,
    cache: PathBuf,
    cache_limit: AtomicU64,
    data_saver: AtomicBool,
    /// Sonoridad de las canciones ya medidas.
    loudness: Mutex<HashMap<String, Loudness>>,
    /// Comienzos de canciones que quizá se pidan pronto.
    heads: Mutex<Heads>,
    /// Avisa de que un comienzo que se estaba buscando ya está.
    arrived: Condvar,
}

/// Dónde está una canción y su primer tramo, suficiente para que suene.
#[derive(Clone)]
struct Head {
    url: String,
    bytes: Arc<Vec<u8>>,
    total: usize,
    at: Instant,
}

/// La calidad forma parte de la clave.
type Key = (String, bool);

#[derive(Default)]
struct Heads {
    ready: HashMap<Key, Head>,
    /// Las que se están buscando de una en una.
    coming: HashSet<Key>,
}

impl Heads {
    fn get(&self, key: &Key) -> Option<Head> {
        let head = self.ready.get(key);
        head.filter(|head| head.at.elapsed() < HEAD_LIFE).cloned()
    }

    fn keep(&mut self, key: Key, head: Head) {
        self.ready.insert(key, head);
        if self.ready.len() > HEADS {
            let oldest = self.ready.iter().min_by_key(|(_, head)| head.at);
            if let Some(key) = oldest.map(|(key, _)| key.clone()) {
                self.ready.remove(&key);
            }
        }
    }
}

impl Source {
    pub fn new(cache: PathBuf, tools: PathBuf, cache_limit: u64) -> Self {
        let http = catalog::agent();
        let loudness = fs::read(cache.join(LOUDNESS))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self {
            direct: Direct::new(http.clone()),
            extractor: Extractor::new(tools, http.clone()),
            http,
            cache,
            cache_limit: AtomicU64::new(cache_limit),
            data_saver: AtomicBool::new(false),
            loudness: Mutex::new(loudness),
            heads: Mutex::default(),
            arrived: Condvar::new(),
        }
    }

    /// Prepara lo que hace falta para buscar canciones.
    pub fn warm_up(&self) {
        if let Err(error) = self.direct.warm_up() {
            log::warn!("No se pudo preparar la búsqueda: {error:#}");
        }
    }

    /// Adelanta el comienzo de una canción que parece que se va a pedir.
    pub fn expect(&self, id: &str) {
        let light = self.data_saver.load(Ordering::Relaxed);
        if check_id(id).is_err() || self.cached(id, light).is_some() {
            return;
        }
        let key = (id.to_owned(), light);
        {
            let mut heads = self.heads.lock().unwrap();
            if heads.get(&key).is_some()
                || heads.coming.len() >= MAX_COMING
                || !heads.coming.insert(key.clone())
            {
                return;
            }
        }
        let head = self.find_head(id, light);
        let mut heads = self.heads.lock().unwrap();
        heads.coming.remove(&key);
        match head {
            Ok(head) => heads.keep(key, head),
            Err(error) => log::info!("No se pudo adelantar {id}: {error:#}"),
        }
        drop(heads);
        self.arrived.notify_all();
    }

    /// Adelanta varias, de la primera a la última.
    pub fn foresee(&self, ids: &[String]) {
        // Ahorrar datos es también no bajar lo que quizá no se escuche.
        if !self.data_saver.load(Ordering::Relaxed) {
            ids.iter().for_each(|id| self.expect(id));
        }
    }

    pub fn set_cache_limit(&self, bytes: u64) {
        self.cache_limit.store(bytes, Ordering::Relaxed);
        self.prune();
    }

    pub fn set_data_saver(&self, on: bool) {
        self.data_saver.store(on, Ordering::Relaxed);
    }

    pub fn open(self: &Arc<Self>, id: &str) -> Result<Opened> {
        if let Some(path) = local::path_of(id) {
            return self.open_local(id, path);
        }
        check_id(id)?;
        let light = self.data_saver.load(Ordering::Relaxed);
        let buffer = match self.cached(id, light).map(fs::read) {
            Some(Ok(data)) => {
                let buffer = AudioBuffer::complete(data);
                if self.gain(id).is_none() {
                    let (source, copy, id) = (self.clone(), buffer.clone(), id.to_owned());
                    thread::spawn(move || source.measure(&id, &copy));
                }
                buffer
            }
            _ => {
                let (buffer, url) = self.begin(id, light)?;
                let (source, target, id) = (self.clone(), buffer.clone(), id.to_owned());
                thread::spawn(move || {
                    if let Err(error) = source.finish(&id, light, &url, &target) {
                        log::error!("Se cortó la descarga de {id}: {error:#}");
                    }
                });
                buffer
            }
        };
        let duration = buffer.with_downloaded(segments_duration);
        let decoder = decode(&buffer, "m4a")?;
        // El decodificador no conoce la duración de un MP4 por segmentos.
        let duration = duration.or_else(|| decoder.total_duration());
        Ok(Opened { decoder, duration })
    }

    pub fn prefetch(&self, id: &str) -> Result<()> {
        // Ya está en el equipo.
        if local::is_local(id) {
            return Ok(());
        }
        check_id(id)?;
        let light = self.data_saver.load(Ordering::Relaxed);
        if self.cached(id, light).is_some() {
            return Ok(());
        }
        let (buffer, url) = self.begin(id, light)?;
        // Copia extra: mantiene viva la descarga aunque nadie la escuche aún.
        let _keep = buffer.clone();
        self.finish(id, light, &url, &buffer)
    }

    /// Una canción del equipo: se lee entera del disco.
    fn open_local(self: &Arc<Self>, id: &str, path: &Path) -> Result<Opened> {
        let data = fs::read(path)
            .with_context(|| format!("No se encuentra el archivo {}", path.display()))?;
        let buffer = AudioBuffer::complete(data);
        if self.gain(id).is_none() {
            let (source, copy, id) = (self.clone(), buffer.clone(), id.to_owned());
            thread::spawn(move || source.measure(&id, &copy));
        }
        let decoder = decode(&buffer, &hint(id))?;
        let duration = decoder.total_duration();
        Ok(Opened { decoder, duration })
    }

    /// Factor que iguala su volumen, si la canción ya se midió.
    pub fn gain(&self, id: &str) -> Option<f32> {
        let known = self.loudness.lock().unwrap();
        known.get(id).map(Loudness::gain)
    }

    /// Mide una canción descargada por completo y lo recuerda.
    fn measure(&self, id: &str, buffer: &Arc<AudioBuffer>) {
        if self.gain(id).is_some() {
            return;
        }
        let measured = match decode(buffer, &hint(id)) {
            Ok(decoder) => Loudness::measure(decoder),
            Err(error) => {
                log::warn!("No se pudo medir el volumen de {id}: {error:#}");
                return;
            }
        };
        let Some(measured) = measured else { return };
        log::info!("Volumen de {id}: {measured:?}");
        let mut known = self.loudness.lock().unwrap();
        known.insert(id.to_owned(), measured);
        let saved = serde_json::to_vec(&*known)
            .map_err(Into::into)
            .and_then(|bytes| fs::write(self.cache.join(LOUDNESS), bytes));
        if let Err(error) = saved {
            log::warn!("No se pudo guardar el volumen de las canciones: {error}");
        }
    }

    fn file(&self, id: &str, light: bool) -> PathBuf {
        let version = if light { ".light" } else { "" };
        self.cache.join(format!("{id}{version}.m4a"))
    }

    /// Copia descargada que sirve: al ahorrar datos, la buena también vale.
    fn cached(&self, id: &str, light: bool) -> Option<PathBuf> {
        let mut versions = vec![self.file(id, false)];
        versions.extend(light.then(|| self.file(id, true)));
        versions.into_iter().find(|path| path.exists())
    }

    /// Localiza el audio y descarga el primer tramo.
    fn begin(&self, id: &str, light: bool) -> Result<(Arc<AudioBuffer>, String)> {
        let key = (id.to_owned(), light);
        let mut heads = self.heads.lock().unwrap();
        // Si ya se está buscando, acabará antes que una búsqueda nueva.
        while heads.coming.contains(&key) {
            heads = self.arrived.wait(heads).unwrap();
        }
        let known = heads.get(&key);
        drop(heads);
        let head = match known {
            Some(head) => head,
            None => self.find_head(id, light)?,
        };
        let buffer = AudioBuffer::new(head.total);
        buffer.push(&head.bytes);
        Ok((buffer, head.url))
    }

    fn find_head(&self, id: &str, light: bool) -> Result<Head> {
        let reach = |url: String| {
            let (bytes, total) = self.range(&url, 0, FIRST_CHUNK)?;
            Ok(Head::new(url, bytes, total))
        };
        self.direct
            .audio_url(id, light)
            .and_then(reach)
            .or_else(|error| {
                if error.is::<Unavailable>() {
                    return Err(error);
                }
                log::warn!("Buscando {id} con yt-dlp: {error:#}");
                self.extractor.audio_url(id, light).and_then(reach)
            })
    }

    /// Otra dirección para una canción cuya descarga se cortó.
    fn renew(&self, id: &str, light: bool, attempt: u32) -> Result<String> {
        if attempt == RENEWALS {
            return self.extractor.audio_url(id, light);
        }
        // Lo adelantado con el mismo identificador se cortaría igual.
        self.direct.start_over();
        self.heads.lock().unwrap().ready.clear();
        self.direct.audio_url(id, light)
    }

    /// Descarga el resto y lo guarda en caché.
    fn finish(&self, id: &str, light: bool, url: &str, buffer: &Arc<AudioBuffer>) -> Result<()> {
        let mut at = FIRST_CHUNK.min(buffer.total());
        let mut url = url.to_owned();
        let mut renewals = 0;
        while at < buffer.total() {
            // Solo queda esta referencia: el usuario pasó a otra canción.
            if Arc::strong_count(buffer) == 1 {
                return Ok(());
            }
            match self.range(&url, at, CHUNK) {
                Ok((bytes, total)) if total == buffer.total() => {
                    buffer.push(&bytes);
                    at += bytes.len();
                }
                // Mezclar dos archivos distintos estropearía la canción.
                Ok(_) => {
                    buffer.fail();
                    bail!("la dirección nueva lleva a otro archivo");
                }
                // La dirección dejó de valer: con otra se sigue por donde iba.
                Err(error) if renewals < RENEWALS => {
                    log::warn!("Renovando la dirección de {id}: {error:#}");
                    renewals += 1;
                    let fresh = self.renew(id, light, renewals);
                    match fresh {
                        Ok(fresh) => url = fresh,
                        // Queda otra forma de pedirla.
                        Err(error) if renewals < RENEWALS => log::warn!("{error:#}"),
                        Err(error) => {
                            buffer.fail();
                            return Err(error);
                        }
                    }
                }
                Err(error) => {
                    buffer.fail();
                    return Err(error);
                }
            }
        }
        fs::create_dir_all(&self.cache)?;
        static UNIQUE: AtomicU64 = AtomicU64::new(0);
        let name = format!("{id}.{}.part", UNIQUE.fetch_add(1, Ordering::Relaxed));
        let temporary = self.cache.join(name);
        if let Some(written) = buffer.with_complete(|data| fs::write(&temporary, data)) {
            written?;
            fs::rename(temporary, self.file(id, light))?;
        }
        // Ya está entera en disco.
        self.forget(id, light);
        self.prune();
        self.measure(id, buffer);
        Ok(())
    }

    fn forget(&self, id: &str, light: bool) {
        let mut heads = self.heads.lock().unwrap();
        heads.ready.remove(&(id.to_owned(), light));
    }

    /// Un tramo del archivo y el tamaño total de este.
    fn range(&self, url: &str, from: usize, length: usize) -> Result<(Vec<u8>, usize)> {
        let mut attempt = 1;
        loop {
            match self.try_range(url, from, length) {
                Err(error) if attempt < ATTEMPTS && !is_refused(&error) => {
                    log::warn!("Reintentando tramo {from}: {error:#}");
                    thread::sleep(Duration::from_millis(400 * u64::from(attempt)));
                    attempt += 1;
                }
                result => return result.context("No se pudo descargar el audio"),
            }
        }
    }

    fn try_range(&self, url: &str, from: usize, length: usize) -> Result<(Vec<u8>, usize)> {
        let range = format!("bytes={from}-{}", from + length - 1);
        let response = self.http.get(url).header("range", range).call()?;
        ensure!(
            response.status() == 206,
            "respuesta {} sin rango",
            response.status()
        );
        let total: usize = response
            .headers()
            .get("content-range")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.rsplit('/').next()?.parse().ok())
            .context("falta el tamaño del archivo")?;
        let expected = length.min(total.saturating_sub(from));
        let mut bytes = Vec::with_capacity(expected);
        response
            .into_body()
            .into_reader()
            .take(length as u64)
            .read_to_end(&mut bytes)?;
        ensure!(bytes.len() == expected, "tramo incompleto");
        Ok((bytes, total))
    }

    /// Borra lo menos reciente hasta respetar el límite.
    fn prune(&self) {
        let Ok(entries) = fs::read_dir(&self.cache) else {
            return;
        };
        let mut files: Vec<(SystemTime, u64, PathBuf)> = entries
            .flatten()
            .filter(|entry| entry.path().extension().is_some_and(|e| e == "m4a"))
            .filter_map(|entry| {
                let info = entry.metadata().ok()?;
                Some((info.modified().ok()?, info.len(), entry.path()))
            })
            .collect();
        files.sort();
        let mut size: u64 = files.iter().map(|file| file.1).sum();
        // La última acaba de guardarse: nunca se borra.
        for (_, length, path) in files.iter().take(files.len().saturating_sub(1)) {
            if size <= self.cache_limit.load(Ordering::Relaxed) {
                break;
            }
            if fs::remove_file(path).is_ok() {
                size -= length;
            }
        }
    }
}

/// La dirección no vale: insistir con ella no sirve de nada.
fn is_refused(error: &anyhow::Error) -> bool {
    matches!(
        error.downcast_ref(),
        Some(ureq::Error::StatusCode(403 | 404 | 410))
    )
}

fn decode(buffer: &Arc<AudioBuffer>, hint: &str) -> Result<Decoder<AudioReader>> {
    let segments = buffer.with_downloaded(|file| find_atom(file, b"moof"));
    let reader = match segments {
        Some(at) => buffer.opening_reader(at),
        None => buffer.reader(),
    };
    DecoderBuilder::new()
        .with_byte_len(buffer.total() as u64)
        .with_seekable(true)
        .with_hint(hint)
        .with_data(reader)
        .build()
        .context("No se pudo leer el audio de esta canción")
}

fn number(file: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(file.get(at..at + 4)?.try_into().ok()?))
}

/// Dónde empieza el primer bloque de un tipo en un MP4.
fn find_atom(file: &[u8], kind: &[u8; 4]) -> Option<usize> {
    let mut at = 0;
    while file.get(at + 4..at + 8)? != kind {
        // Menos que la propia cabecera: el archivo no es lo que parece.
        at += usize::try_from(number(file, at)?)
            .ok()
            .filter(|size| *size >= 8)?;
    }
    Some(at)
}

/// Suma las duraciones del índice de segmentos (`sidx`) de un MP4.
fn segments_duration(file: &[u8]) -> Option<Duration> {
    let number = |at: usize| number(file, at);
    let at = find_atom(file, b"sidx")?;
    let timescale = number(at + 16).filter(|scale| *scale > 0)?;
    // La versión 0 usa tiempos de 32 bits; las demás, de 64.
    let count_at = at + if *file.get(at + 8)? == 0 { 30 } else { 38 };
    let count = u16::from_be_bytes(file.get(count_at..count_at + 2)?.try_into().ok()?);
    let mut total = 0;
    for entry in 0..usize::from(count) {
        total += u64::from(number(count_at + 2 + entry * 12 + 4)?);
    }
    (total > 0).then(|| Duration::from_secs_f64(total as f64 / f64::from(timescale)))
}

/// El identificador acaba en rutas y en la línea de órdenes del extractor.
/// Formato que se espera: las del catálogo llegan siempre en MP4.
fn hint(id: &str) -> String {
    local::path_of(id)
        .and_then(local::extension)
        .unwrap_or_else(|| "m4a".into())
}

fn check_id(id: &str) -> Result<()> {
    let valid = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
    if id.len() != 11 || !id.bytes().all(valid) {
        bail!("Identificador de canción no válido");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{check_id, segments_duration};
    use std::time::Duration;

    #[test]
    fn duration_comes_from_the_segment_index() {
        let mut file = [&[0, 0, 0, 12][..], b"ftypM4A "].concat();
        file.extend([0, 0, 0, 56]);
        file.extend(b"sidx");
        // Versión, pista, escala de 1000, dos tiempos, reserva y dos tramos.
        for word in [0, 1, 1000, 0, 0, 2, 7, 1500, 0, 7, 2000, 0] {
            file.extend(u32::to_be_bytes(word));
        }
        assert_eq!(segments_duration(&file), Some(Duration::from_millis(3500)));
        for cut in 0..64 {
            assert_eq!(segments_duration(&file[..cut]), None);
        }
        assert_eq!(segments_duration(&[0; 64]), None);
    }

    #[test]
    fn ids_cannot_escape_the_cache() {
        assert!(check_id("f9cKyVJuV2Y").is_ok());
        for id in ["", "../../../ab", "a b c d e f", "f9cKyVJuV2Y0"] {
            assert!(check_id(id).is_err(), "{id}");
        }
    }
}
