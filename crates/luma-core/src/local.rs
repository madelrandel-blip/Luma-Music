//! Canciones guardadas en el propio equipo.
//!
//! Se identifican por su ruta, con [`PREFIX`] delante para no confundirlas
//! con las del catálogo. Sus carátulas se copian a una carpeta de Luma y se
//! piden con una dirección propia ([`COVERS_URL`]) que el cargador de
//! imágenes sabe atender sin salir a internet.

use crate::model::{Link, Track, TrackKind};
use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
};
use symphonia::core::{
    formats::FormatOptions,
    io::MediaSourceStream,
    meta::{MetadataOptions, MetadataRevision, StandardTagKey},
    probe::Hint,
};

pub const PREFIX: &str = "local:";
/// Dirección de una carátula copiada a la carpeta de Luma.
pub const COVERS_URL: &str = "https://luma.local/cover/";

/// Lo que se sabe abrir.
const EXTENSIONS: [&str; 8] = ["mp3", "flac", "m4a", "mp4", "aac", "ogg", "wav", "aiff"];
/// Imágenes que suelen acompañar a un disco en su carpeta.
const FOLDER_COVERS: [&str; 6] = [
    "cover.jpg",
    "cover.png",
    "folder.jpg",
    "folder.png",
    "front.jpg",
    "front.png",
];
/// Para no quedarse leyendo para siempre una carpeta enorme.
const MOST: usize = 5000;

pub fn is_local(id: &str) -> bool {
    id.starts_with(PREFIX)
}

pub fn path_of(id: &str) -> Option<&Path> {
    id.strip_prefix(PREFIX).map(Path::new)
}

/// Extensión del archivo, en minúsculas.
pub fn extension(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|e| e.to_str())
        .map(str::to_lowercase)
}

/// Las canciones de una carpeta y sus subcarpetas, en orden de ruta.
/// Las carátulas que lleven dentro se copian a `covers`.
pub fn scan(folder: &Path, covers: &Path, deep: bool) -> Vec<Track> {
    let mut files = Vec::new();
    let mut pending = vec![folder.to_path_buf()];
    while let Some(folder) = pending.pop() {
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if deep {
                    pending.push(path);
                }
                continue;
            }
            if extension(&path).is_some_and(|e| EXTENSIONS.contains(&e.as_str())) {
                files.push(path);
            }
        }
        if files.len() >= MOST {
            break;
        }
    }
    files.sort();
    files.truncate(MOST);
    files.iter().map(|file| read(file, covers)).collect()
}

/// Etiquetas, duración y carátula de un archivo; si no las tiene, se
/// usa el nombre del archivo y la imagen de su carpeta.
fn read(file: &Path, covers: &Path) -> Track {
    let mut tags = Tags::default();
    if let Err(error) = tags.read(file) {
        log::info!("Sin etiquetas en {}: {error}", file.display());
    }
    let title = tags.title.unwrap_or_else(|| {
        let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        stem.to_owned()
    });
    let artists = tags
        .artist
        .map(|name| vec![Link { name, id: None }])
        .unwrap_or_default();
    let album = tags.album.map(|name| Link { name, id: None });
    let picture = tags.picture.or_else(|| {
        let folder = file.parent()?;
        FOLDER_COVERS
            .iter()
            .find_map(|name| fs::read(folder.join(name)).ok())
    });
    Track {
        id: format!("{PREFIX}{}", file.display()),
        title,
        artists,
        album,
        seconds: tags.seconds,
        artwork: picture.and_then(|bytes| keep_cover(&bytes, covers)),
        kind: TrackKind::Song,
        explicit: false,
    }
}

/// Guarda la carátula con un nombre que depende de su contenido: un disco
/// entero comparte una sola copia.
fn keep_cover(bytes: &[u8], covers: &Path) -> Option<String> {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    let name = format!("{:016x}", hasher.finish());
    let file = covers.join(&name);
    if !file.exists() {
        fs::create_dir_all(covers).ok()?;
        fs::write(&file, bytes).ok()?;
    }
    Some(format!("{COVERS_URL}{name}"))
}

/// Archivo de una carátula pedida con [`COVERS_URL`].
pub fn cover_file(url: &str, covers: &Path) -> Option<PathBuf> {
    let name = url.strip_prefix(COVERS_URL)?;
    // Solo nombres hechos por Luma: nada de rutas.
    name.bytes()
        .all(|b| b.is_ascii_hexdigit())
        .then(|| covers.join(name))
}

#[derive(Default)]
struct Tags {
    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    seconds: Option<u32>,
    picture: Option<Vec<u8>>,
}

impl Tags {
    fn read(&mut self, file: &Path) -> symphonia::core::errors::Result<()> {
        let source = MediaSourceStream::new(Box::new(fs::File::open(file)?), Default::default());
        let mut hint = Hint::new();
        if let Some(extension) = extension(file) {
            hint.with_extension(&extension);
        }
        let mut probed = symphonia::default::get_probe().format(
            &hint,
            source,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )?;
        // Las ID3 van antes del audio; las del contenedor, dentro.
        if let Some(revision) = probed.metadata.get().as_ref().and_then(|m| m.current()) {
            self.take(revision);
        }
        if let Some(revision) = probed.format.metadata().current() {
            self.take(revision);
        }
        let track = probed.format.default_track();
        let params = track.map(|track| &track.codec_params);
        if let Some((frames, base)) = params.and_then(|p| Some((p.n_frames?, p.time_base?))) {
            let time = base.calc_time(frames);
            self.seconds = Some(time.seconds as u32 + u32::from(time.frac >= 0.5));
        }
        Ok(())
    }

    fn take(&mut self, revision: &MetadataRevision) {
        for tag in revision.tags() {
            let value = tag.value.to_string().trim().to_owned();
            if value.is_empty() {
                continue;
            }
            let slot = match tag.std_key {
                Some(StandardTagKey::TrackTitle) => &mut self.title,
                Some(StandardTagKey::Artist) => &mut self.artist,
                Some(StandardTagKey::AlbumArtist) if self.artist.is_none() => &mut self.artist,
                Some(StandardTagKey::Album) => &mut self.album,
                _ => continue,
            };
            slot.get_or_insert(value);
        }
        if self.picture.is_none() {
            self.picture = revision.visuals().first().map(|v| v.data.to_vec());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{COVERS_URL, cover_file, is_local, path_of};
    use std::path::Path;

    #[test]
    fn local_songs_carry_their_path() {
        let id = r"local:C:\Música\canción.mp3";
        assert!(is_local(id));
        assert_eq!(path_of(id), Some(Path::new(r"C:\Música\canción.mp3")));
        assert!(!is_local("dQw4w9WgXcQ"));
    }

    #[test]
    fn covers_are_only_luma_names() {
        let covers = Path::new("portadas");
        let good = format!("{COVERS_URL}00ff00ff00ff00ff");
        assert_eq!(
            cover_file(&good, covers),
            Some(covers.join("00ff00ff00ff00ff"))
        );
        assert_eq!(cover_file(&format!("{COVERS_URL}../secreto"), covers), None);
    }
}
