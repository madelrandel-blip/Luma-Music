//! Persistencia local en JSON, dentro de la carpeta de datos del usuario.

use crate::model::{Card, Item, Track};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{fs, io, path::PathBuf};

const APP_DIR: &str = "Luma Music";
const RECENT_LIMIT: usize = 100;
const SEARCHED_LIMIT: usize = 20;

/// Carpetas de la aplicación.
#[derive(Clone, Debug)]
pub struct Paths {
    pub data: PathBuf,
    pub cache: PathBuf,
}

impl Paths {
    pub fn system() -> Self {
        // Para probar sin tocar la biblioteca de verdad.
        if let Some(home) = std::env::var_os("LUMA_HOME").map(PathBuf::from) {
            return Self {
                data: home.join("data"),
                cache: home.join("cache"),
            };
        }
        let fallback = std::env::temp_dir();
        Self {
            data: dirs::data_dir()
                .unwrap_or_else(|| fallback.clone())
                .join(APP_DIR),
            cache: dirs::cache_dir()
                .unwrap_or(fallback)
                .join(APP_DIR)
                .join("cache"),
        }
    }

    pub fn audio(&self) -> PathBuf {
        self.cache.join("audio")
    }

    pub fn artwork(&self) -> PathBuf {
        self.cache.join("artwork")
    }

    /// Carátulas de las canciones del equipo: duran lo que duren sus listas.
    pub fn local_covers(&self) -> PathBuf {
        self.data.join("caratulas-locales")
    }

    pub fn tools(&self) -> PathBuf {
        self.cache.join("tools")
    }

    /// Lee un documento. Si está dañado lo aparta en vez de sobrescribirlo.
    pub fn load<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        let path = self.data.join(name);
        let bytes = fs::read(&path).ok()?;
        match serde_json::from_slice(&bytes) {
            Ok(value) => Some(value),
            Err(error) => {
                log::error!("{name} está dañado: {error}");
                let _ = fs::rename(&path, path.with_extension("damaged"));
                None
            }
        }
    }

    /// Escribe de forma atómica: un corte a mitad no estropea el original.
    pub fn save<T: Serialize>(&self, name: &str, value: &T) -> io::Result<()> {
        fs::create_dir_all(&self.data)?;
        let path = self.data.join(name);
        let temporary = path.with_extension("tmp");
        fs::write(&temporary, serde_json::to_vec_pretty(value)?)?;
        fs::rename(temporary, path)
    }
}

/// Retoques del sonido.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sound {
    pub equalizer: bool,
    /// Ganancia de cada banda, en decibelios.
    pub bands: [f32; 6],
    pub mono: bool,
    /// Todas las canciones con la misma sonoridad.
    pub normalize: bool,
}

impl Default for Sound {
    fn default() -> Self {
        Self {
            equalizer: false,
            bands: [0.; 6],
            mono: false,
            normalize: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub volume: f32,
    /// En silencio, sin olvidar el volumen que había.
    pub muted: bool,
    pub language: String,
    pub country: String,
    pub cache_limit_mb: u64,
    /// Nombre y foto del perfil, solo en este equipo.
    pub name: String,
    pub photo: Option<PathBuf>,
    /// Imagen de fondo de la cabecera del perfil.
    pub banner: Option<PathBuf>,
    /// Novedades ya vistas, para avisar solo de las nuevas.
    pub seen_releases: Vec<String>,
    pub sound: Sound,
    /// Al acabar la cola, seguir con canciones parecidas.
    pub autoplay: bool,
    /// Segundos que se solapan dos canciones; 0 no las mezcla.
    pub crossfade: u8,
    /// Identificador de la salida de audio; vacío, la predeterminada.
    pub output: String,
    /// Descargar versiones más ligeras de las canciones.
    pub data_saver: bool,
    /// Tamaño de la interfaz: 1 es el normal.
    pub zoom: f32,
    /// «light», «dark» o «system».
    pub theme: String,
    pub library_open: bool,
    /// Volver al panel de la canción al empezar a reproducir.
    pub show_playing: bool,
    pub news_alerts: bool,
    pub close_minimizes: bool,
    /// Dibujar con la tarjeta gráfica; cambia al volver a abrir Luma.
    pub hardware: bool,
    /// Ya contestó qué música le gusta.
    pub welcomed: bool,
    /// Dónde se dejó el mini reproductor, en la pantalla.
    pub mini_at: Option<(f32, f32)>,
}

impl Settings {
    /// El volumen al que se oye de verdad.
    pub fn loudness(&self) -> f32 {
        if self.muted { 0. } else { self.volume }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            volume: 0.8,
            muted: false,
            language: "es".into(),
            country: "MX".into(),
            cache_limit_mb: 500,
            name: String::new(),
            photo: None,
            banner: None,
            seen_releases: Vec::new(),
            sound: Sound::default(),
            autoplay: true,
            crossfade: 0,
            output: String::new(),
            data_saver: false,
            zoom: 1.,
            theme: "system".into(),
            library_open: false,
            show_playing: true,
            news_alerts: true,
            close_minimizes: false,
            hardware: true,
            welcomed: false,
            mini_at: None,
        }
    }
}

/// Lista hecha por el usuario. Cada canción aparece una sola vez.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Playlist {
    pub id: u64,
    pub name: String,
    pub tracks: Vec<Track>,
    /// Imagen elegida para la portada; sin ella se usan las carátulas.
    pub cover: Option<PathBuf>,
    /// Carpeta del equipo de la que salió, si se importó.
    pub folder: Option<PathBuf>,
    /// Importada sin las carpetas que hay dentro.
    pub shallow: bool,
    /// Color elegido para el icono; manda sobre las carátulas.
    pub color: Option<u8>,
}

impl Playlist {
    pub fn contains(&self, id: &str) -> bool {
        self.tracks.iter().any(|t| t.id == id)
    }

    /// Añade al final las que aún no están y dice cuántas eran.
    pub fn add(&mut self, tracks: &[Track]) -> usize {
        let before = self.tracks.len();
        for track in tracks {
            if !self.contains(&track.id) {
                self.tracks.push(track.clone());
            }
        }
        self.tracks.len() - before
    }

    pub fn remove(&mut self, id: &str) {
        self.tracks.retain(|t| t.id != id);
    }

    /// Lleva una canción al sitio que ocupa otra.
    pub fn move_to(&mut self, id: &str, target: &str) {
        let place = |id| self.tracks.iter().position(|t| t.id == id);
        if let (Some(from), Some(to)) = (place(id), place(target)) {
            let track = self.tracks.remove(from);
            self.tracks.insert(to, track);
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    pub playlists: Vec<Playlist>,
    pub favorites: Vec<Track>,
    pub saved: Vec<Card>,
    pub recent: Vec<Track>,
    /// Lo que se abrió desde los resultados de una búsqueda.
    pub searched: Vec<Item>,
    /// Una mezcla por cada género favorito.
    pub genres: Vec<Card>,
}

impl Library {
    pub fn is_favorite(&self, id: &str) -> bool {
        self.favorites.iter().any(|t| t.id == id)
    }

    pub fn toggle_favorite(&mut self, track: &Track) {
        if self.is_favorite(&track.id) {
            self.favorites.retain(|t| t.id != track.id);
        } else {
            self.favorites.insert(0, track.clone());
        }
    }

    pub fn is_saved(&self, id: &str) -> bool {
        self.saved.iter().any(|c| c.id == id)
    }

    pub fn toggle_saved(&mut self, card: &Card) {
        if self.is_saved(&card.id) {
            self.saved.retain(|c| c.id != card.id);
        } else {
            self.saved.insert(0, card.clone());
        }
    }

    pub fn playlist(&self, id: u64) -> Option<&Playlist> {
        self.playlists.iter().find(|list| list.id == id)
    }

    pub fn playlist_mut(&mut self, id: u64) -> Option<&mut Playlist> {
        self.playlists.iter_mut().find(|list| list.id == id)
    }

    /// Crea una lista vacía con el primer nombre libre.
    pub fn create_playlist(&mut self) -> u64 {
        let id = self.playlists.iter().map(|l| l.id).max().unwrap_or(0) + 1;
        let name = (1..)
            .map(|number| crate::i18n::fill("Mi lista n.º {number}", &[&number]))
            .find(|name| self.playlists.iter().all(|list| list.name != *name))
            .unwrap_or_default();
        self.playlists.insert(
            0,
            Playlist {
                id,
                name,
                tracks: Vec::new(),
                cover: None,
                folder: None,
                shallow: false,
                color: None,
            },
        );
        id
    }

    pub fn delete_playlist(&mut self, id: u64) {
        self.playlists.retain(|list| list.id != id);
    }

    pub fn remember_search(&mut self, item: &Item) {
        self.searched.retain(|old| old.id() != item.id());
        self.searched.insert(0, item.clone());
        self.searched.truncate(SEARCHED_LIMIT);
    }

    pub fn remember(&mut self, track: &Track) {
        self.recent.retain(|t| t.id != track.id);
        self.recent.insert(0, track.clone());
        self.recent.truncate(RECENT_LIMIT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::CardKind;

    fn track(id: &str) -> Track {
        Track {
            id: id.into(),
            ..serde_json::from_str(r#"{"id":"","title":"","artists":[]}"#).unwrap()
        }
    }

    fn ids(list: &Playlist) -> Vec<&str> {
        list.tracks.iter().map(|t| t.id.as_str()).collect()
    }

    #[test]
    fn playlists_keep_each_track_once_and_in_order() {
        let mut list = Playlist::default();
        assert_eq!(list.add(&[track("a"), track("b"), track("a")]), 2);
        assert_eq!(list.add(&[track("b"), track("c")]), 1);
        list.move_to("a", "c");
        assert_eq!(ids(&list), ["b", "c", "a"]);
        list.move_to("a", "b");
        assert_eq!(ids(&list), ["a", "b", "c"]);
        list.move_to("a", "missing");
        list.remove("b");
        assert_eq!(ids(&list), ["a", "c"]);
    }

    #[test]
    fn new_playlists_take_a_free_name_and_id() {
        let mut library = Library::default();
        let first = library.create_playlist();
        let second = library.create_playlist();
        assert_ne!(first, second);
        assert_eq!(library.playlist(second).unwrap().name, "Mi lista n.º 2");
        library.delete_playlist(first);
        let third = library.create_playlist();
        assert_ne!(third, second);
        assert_eq!(library.playlist(third).unwrap().name, "Mi lista n.º 1");
    }

    #[test]
    fn searches_move_to_the_front_and_are_limited() {
        let card = |id: usize| {
            Item::Card(Card {
                kind: CardKind::Artist,
                id: id.to_string(),
                title: String::new(),
                subtitle: String::new(),
                artwork: None,
            })
        };
        let mut library = Library::default();
        for id in 0..SEARCHED_LIMIT + 5 {
            library.remember_search(&card(id));
        }
        library.remember_search(&card(10));
        assert_eq!(library.searched.len(), SEARCHED_LIMIT);
        assert_eq!(library.searched[0].id(), "10");
        assert_eq!(
            library.searched.iter().filter(|i| i.id() == "10").count(),
            1
        );
    }

    #[test]
    fn libraries_without_playlists_still_load() {
        let library: Library = serde_json::from_str(r#"{"favorites":[]}"#).unwrap();
        assert!(library.playlists.is_empty());
    }

    #[test]
    fn damaged_documents_are_set_aside() {
        let data = std::env::temp_dir().join(format!("luma-store-{}", std::process::id()));
        let paths = Paths {
            data: data.clone(),
            cache: data.clone(),
        };
        paths
            .save(
                "settings.json",
                &Settings {
                    volume: 0.3,
                    ..Settings::default()
                },
            )
            .unwrap();
        assert_eq!(paths.load::<Settings>("settings.json").unwrap().volume, 0.3);

        fs::write(data.join("settings.json"), b"{ roto").unwrap();
        assert!(paths.load::<Settings>("settings.json").is_none());
        assert!(data.join("settings.damaged").exists());
        fs::remove_dir_all(data).unwrap();
    }
}
