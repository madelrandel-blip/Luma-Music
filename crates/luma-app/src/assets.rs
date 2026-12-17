//! Iconos incluidos en el ejecutable.

use gpui::{AssetSource, Result, SharedString};
use std::borrow::Cow;

pub struct Assets;

macro_rules! icons {
    ($($name:ident = $body:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Icon { $($name),* }

        impl Icon {
            pub fn path(self) -> &'static str {
                match self { $(Self::$name => concat!("icon/", stringify!($name))),* }
            }
        }

        fn icon(path: &str) -> Option<&'static str> {
            match path {
                $(concat!("icon/", stringify!($name)) => Some(concat!(
                    r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">"#,
                    $body,
                    "</svg>"
                )),)*
                _ => None,
            }
        }
    };
}

icons! {
    Link = r#"<path d="M10 14a4 4 0 0 0 5.700 0l3-3a4 4 0 0 0-5.700-5.700l-1.200 1.200M14 10a4 4 0 0 0-5.700 0l-3 3a4 4 0 0 0 5.700 5.700l1.200-1.200"/>"#;
    Play = r#"<path d="M8 5v14l11-7z" fill="black"/>"#;
    Pause = r#"<path d="M8 5v14M16 5v14" stroke-width="4"/>"#;
    Next = r#"<path d="M6 6v12l9-6z" fill="black"/><path d="M18 6v12"/>"#;
    Previous = r#"<path d="M18 6v12l-9-6z" fill="black"/><path d="M6 6v12"/>"#;
    Shuffle = r#"<path d="M3 7h3c5 0 7 10 12 10h3M3 17h3c2 0 3.400-1.600 4.600-3.500M13.400 10.500C14.600 8.600 16 7 18 7h3M18.500 4.500 21 7l-2.500 2.500M18.500 14.500 21 17l-2.500 2.500"/>"#;
    Repeat = r#"<path d="M4 11V9a3 3 0 0 1 3-3h12M16 3l3 3-3 3M20 13v2a3 3 0 0 1-3 3H5M8 21l-3-3 3-3"/>"#;
    RepeatOne = r#"<path d="M4 11V9a3 3 0 0 1 3-3h12M16 3l3 3-3 3M20 13v2a3 3 0 0 1-3 3H5M8 21l-3-3 3-3M11 10.500l1.500-1v5"/>"#;
    Heart = r#"<path d="M12 20S4 15 4 9.200A4.200 4.200 0 0 1 12 7a4.200 4.200 0 0 1 8 2.200C20 15 12 20 12 20z"/>"#;
    HeartFull = r#"<path d="M12 20S4 15 4 9.200A4.200 4.200 0 0 1 12 7a4.200 4.200 0 0 1 8 2.200C20 15 12 20 12 20z" fill="black"/>"#;
    PlayNext = r#"<path d="M4 6h16M4 12h8M4 18h8M18 11v8M14 15h8"/>"#;
    Search = r#"<circle cx="11" cy="11" r="6.500"/><path d="M16 16l4.500 4.500"/>"#;
    Back = r#"<path d="M14.500 5.500 8 12l6.500 6.500"/>"#;
    Forward = r#"<path d="M9.500 5.500 16 12l-6.500 6.500"/>"#;
    Volume = r#"<path d="M4 9.500v5h3.500L12 18.500v-13L7.500 9.500z" fill="black"/><path d="M16 9a4.500 4.500 0 0 1 0 6"/>"#;
    // El altavoz por partes: las ondas van y vienen con el volumen.
    Speaker = r#"<path d="M3 9.500v5h3.500L11 18.500v-13L6.500 9.500z" fill="black"/>"#;
    WaveNear = r#"<path d="M14.500 9a4.500 4.500 0 0 1 0 6"/>"#;
    WaveFar = r#"<path d="M17.500 6a8.500 8.500 0 0 1 0 12"/>"#;
    Silent = r#"<path d="m15 9.500 5 5M20 9.500l-5 5"/>"#;
    Home = r#"<path d="M4 11 12 4l8 7v8.500a1 1 0 0 1-1 1h-4.500V14h-5v6.500H5a1 1 0 0 1-1-1z" fill="black"/>"#;
    Library = r#"<path d="M5 5v14M10 5v14M15 6v13h5V8z"/>"#;
    Queue = r#"<path d="M4 6h16M4 12h16M4 18h16"/>"#;
    Lyrics = r#"<path d="M14 4a5 5 0 0 1 6 6 5 5 0 0 1-8-1 5 5 0 0 1 2-5zM11.500 8.500 4 18l2 2 9.500-7.500"/>"#;
    Fullscreen = r#"<path d="M9 4H4v5M15 4h5v5M9 20H4v-5M15 20h5v-5"/>"#;
    Friends = r#"<circle cx="12" cy="7" r="3"/><path d="M6.500 20v-1.500a5.500 5.500 0 0 1 11 0V20zM5.500 5.500a2.500 2.500 0 0 0-1 4.500M2 16a4 4 0 0 1 2.500-3M18.500 5.500a2.500 2.500 0 0 1 1 4.500M22 16a4 4 0 0 0-2.500-3"/>"#;
    Person = r#"<circle cx="12" cy="8" r="4"/><path d="M4.500 20a7.500 7.500 0 0 1 15 0"/>"#;
    Explore = r#"<path d="M3 10h18l-2 10H5zM6 10V4h12v6"/><circle cx="12" cy="15" r="2"/>"#;
    Mini = r#"<path d="M20 11V6a1 1 0 0 0-1-1H5a1 1 0 0 0-1 1v11a1 1 0 0 0 1 1h5"/><rect x="13" y="14" width="8" height="6" rx="1" fill="black"/>"#;
    Plus = r#"<path d="M12 5v14M5 12h14"/>"#;
    Check = r#"<path d="m5 12.500 4.500 4.500L19 7.500"/>"#;
    Note = r#"<path d="M9 18V6l10-2v12"/><circle cx="6.500" cy="18" r="2.500" fill="black"/><circle cx="16.500" cy="16" r="2.500" fill="black"/>"#;
    Down = r#"<path d="m6 9 6 6 6-6"/>"#;
    More = r#"<path d="M5.500 12h.01M12 12h.01M18.500 12h.01" stroke-width="3.500"/>"#;
    Share = r#"<path d="M10 13.500a4 4 0 0 0 5.700.400l3-3a4 4 0 0 0-5.700-5.700l-1.500 1.500M14 10.500a4 4 0 0 0-5.700-.400l-3 3a4 4 0 0 0 5.700 5.700l1.500-1.500"/>"#;
    Radio = r#"<circle cx="12" cy="12" r="2" fill="black"/><path d="M8 16a5.700 5.700 0 0 1 0-8M16 8a5.700 5.700 0 0 1 0 8M5 19a10 10 0 0 1 0-14M19 5a10 10 0 0 1 0 14"/>"#;
    Disc = r#"<circle cx="12" cy="12" r="8.500"/><circle cx="12" cy="12" r="2.500"/>"#;
    Moon = r#"<path d="M19.500 14.500A8 8 0 0 1 9.500 4.500a8 8 0 1 0 10 10z"/>"#;
    Trash = r#"<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v6M14 11v6"/>"#;
    Folder = r#"<path d="M3 6h6l2 2h10v11H3z"/>"#;
    Pencil = r#"<path d="M5 19l1-4L16 5l3 3L9 18z"/>"#;
    Picture = r#"<rect x="3" y="5" width="18" height="14" rx="2"/><path d="M3 16l5-5 4 4 3-3 6 6"/><circle cx="16" cy="9" r="1.5"/>"#;
    Turn = r#"<path d="M20 12a8 8 0 1 1-2.3-5.7"/><path d="M20 4v4h-4"/>"#;
    Gear = r#"<circle cx="12" cy="12" r="3"/><path d="M10.300 3.500h3.400l.600 2.500 1.900 1.100 2.500-.700 1.700 2.900-1.900 1.800v2.200l1.900 1.800-1.700 2.900-2.500-.700-1.900 1.100-.600 2.500h-3.400l-.600-2.500-1.900-1.100-2.500.700-1.700-2.900 1.900-1.800v-2.200L3.600 9.300l1.700-2.900 2.500.700L9.700 6z"/>"#;
    Close = r#"<path d="M7 7l10 10M17 7 7 17" stroke-width="1.500"/>"#;
    Minimize = r#"<path d="M6 12h12" stroke-width="1.500"/>"#;
    Maximize = r#"<rect x="7" y="7" width="10" height="10" rx="1.500" stroke-width="1.500"/>"#;
}

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(icon(path).map(|svg| Cow::Borrowed(svg.as_bytes())))
    }

    fn list(&self, _: &str) -> Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}
