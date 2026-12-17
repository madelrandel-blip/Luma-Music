//! Núcleo de Luma Music: todo lo que no depende de la interfaz.
//!
//! - [`catalog`]: búsqueda y navegación del catálogo de YouTube Music.
//! - [`audio`]: obtención del audio y reproducción.
//! - [`genres`]: géneros entre los que elegir la primera vez.
//! - [`history`]: lo más escuchado del mes.
//! - [`local`]: canciones guardadas en el equipo.
//! - [`lyrics`]: letras sincronizadas.
//! - [`mixes`]: recomendaciones a partir de lo escuchado.
//! - [`queue`]: cola de reproducción.
//! - [`store`]: ajustes, biblioteca y sesión en disco.

pub mod audio;
pub mod catalog;
pub mod genres;
pub mod history;
pub mod i18n;
pub mod links;
pub mod local;
pub mod lyrics;
pub mod mixes;
pub mod model;
pub mod queue;
pub mod store;
