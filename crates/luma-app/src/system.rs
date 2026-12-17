//! Trato con el sistema: arranque con la sesión y una sola copia abierta.

use std::path::Path;

/// Argumento con el que Luma arranca minimizada.
pub const MINIMIZED: &str = "--minimized";

/// Decide si la ventana se dibuja con la tarjeta gráfica o con el procesador.
/// Solo cuenta antes de crear la aplicación, con un único hilo en marcha.
pub fn choose_graphics(hardware: bool) {
    // SAFETY: nadie más lee el entorno todavía. Se fija siempre porque una
    // copia reiniciada hereda el de la anterior.
    unsafe { std::env::set_var("GPUI_SOFTWARE_RENDERING", if hardware { "0" } else { "1" }) };
}

/// Qué hace Luma al iniciar sesión en el equipo.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Startup {
    #[default]
    Off,
    Minimized,
    Open,
}

impl Startup {
    /// Orden de arranque para el sistema; `None` si no debe arrancar.
    fn command(self, program: &Path) -> Option<String> {
        let program = program.display();
        match self {
            Self::Off => None,
            Self::Minimized => Some(format!("\"{program}\" {MINIMIZED}")),
            Self::Open => Some(format!("\"{program}\"")),
        }
    }

    fn from_command(command: &str) -> Self {
        if command.trim_end().ends_with(MINIMIZED) {
            Self::Minimized
        } else {
            Self::Open
        }
    }
}

#[cfg(windows)]
mod windows {
    use super::Startup;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::{
        collections::hash_map::DefaultHasher,
        hash::{Hash, Hasher},
        path::Path,
        ptr, thread,
    };
    use windows_registry::CURRENT_USER;
    use windows_sys::Win32::{
        Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, WAIT_OBJECT_0},
        Graphics::Dwm::{DWMNCRP_DISABLED, DWMWA_NCRENDERING_POLICY, DwmSetWindowAttribute},
        System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForSingleObject},
        UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow},
    };

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const INTERNATIONAL: &str = r"Control Panel\International";
    const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

    pub fn prefers_dark() -> bool {
        CURRENT_USER
            .open(PERSONALIZE)
            .and_then(|key| key.get_u32("AppsUseLightTheme"))
            .is_ok_and(|light| light == 0)
    }

    /// Idioma y región de Windows, como «es-MX».
    pub fn locale() -> Option<String> {
        CURRENT_USER
            .open(INTERNATIONAL)
            .and_then(|key| key.get_string("LocaleName"))
            .ok()
    }
    const ENTRY: &str = "Luma Music";

    pub fn startup() -> Startup {
        CURRENT_USER
            .open(RUN)
            .and_then(|key| key.get_string(ENTRY))
            .map_or(Startup::Off, |command| Startup::from_command(&command))
    }

    pub fn set_startup(startup: Startup) -> anyhow::Result<()> {
        let key = CURRENT_USER.create(RUN)?;
        match startup.command(&std::env::current_exe()?) {
            Some(command) => key.set_string(ENTRY, command)?,
            None if key.get_string(ENTRY).is_ok() => key.remove_value(ENTRY)?,
            None => {}
        }
        Ok(())
    }

    /// Quita la sombra del sistema, que sigue el rectángulo de la ventana
    /// aunque lo que se dibuje dentro tenga otra forma.
    pub fn remove_shadow(window: &gpui::Window) {
        let handle = HasWindowHandle::window_handle(window).map(|handle| handle.as_raw());
        let Ok(RawWindowHandle::Win32(handle)) = handle else {
            return;
        };
        let policy = DWMNCRP_DISABLED;
        // SAFETY: la ventana está abierta y el valor tiene el tamaño indicado.
        let result = unsafe {
            DwmSetWindowAttribute(
                handle.hwnd.get() as _,
                DWMWA_NCRENDERING_POLICY as u32,
                ptr::from_ref(&policy).cast(),
                size_of_val(&policy) as u32,
            )
        };
        if result < 0 {
            log::warn!("No se pudo quitar la sombra de la ventana: {result:#x}");
        }
    }

    /// Reserva la única copia que usa estos datos. Si ya hay otra devuelve
    /// `None` y, con `show`, le pide que se muestre. `called` se ejecuta cada
    /// vez que otra copia lo pide.
    pub fn only_copy(data: &Path, show: bool, called: impl Fn() + Send + 'static) -> Option<()> {
        let mut hasher = DefaultHasher::new();
        data.hash(&mut hasher);
        let name = format!("Local\\LumaMusic-{:x}", hasher.finish());
        let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
        // SAFETY: el nombre acaba en cero y vive durante la llamada; el
        // manejador solo se usa mientras está abierto.
        let (event, exists) = unsafe {
            let event = CreateEventW(ptr::null(), 0, 0, name.as_ptr());
            (event, GetLastError() == ERROR_ALREADY_EXISTS)
        };
        if event.is_null() {
            log::warn!("No se pudo comprobar si Luma ya estaba abierta");
            return Some(());
        }
        if exists {
            // SAFETY: `event` es el manejador válido que se acaba de abrir.
            unsafe {
                if show {
                    // Esta copia la acaba de abrir el usuario: cede a la otra
                    // el permiso de ponerse delante.
                    AllowSetForegroundWindow(ASFW_ANY);
                    SetEvent(event);
                }
                CloseHandle(event);
            }
            return None;
        }
        // Se queda abierto hasta que termina el proceso.
        let event = event as usize;
        thread::spawn(move || {
            // SAFETY: nadie cierra este manejador.
            while unsafe { WaitForSingleObject(event as _, INFINITE) } == WAIT_OBJECT_0 {
                called();
            }
        });
        Some(())
    }
}

#[cfg(windows)]
pub use windows::{locale, only_copy, prefers_dark, remove_shadow, set_startup, startup};

#[cfg(not(windows))]
mod other {
    use super::Startup;
    use std::path::Path;

    pub fn startup() -> Startup {
        Startup::Off
    }

    pub fn locale() -> Option<String> {
        std::env::var("LANG").ok()
    }

    pub fn prefers_dark() -> bool {
        false
    }

    pub fn set_startup(_: Startup) -> anyhow::Result<()> {
        anyhow::bail!("Solo disponible en Windows")
    }

    pub fn remove_shadow(_: &gpui::Window) {}

    pub fn only_copy(_: &Path, _: bool, _: impl Fn() + Send + 'static) -> Option<()> {
        Some(())
    }
}

#[cfg(not(windows))]
pub use other::{locale, only_copy, prefers_dark, remove_shadow, set_startup, startup};

/// Idioma de Luma y país del catálogo que tocan según el sistema.
/// Un idioma que Luma no tiene se queda en inglés.
pub fn from_locale(locale: &str) -> (&'static str, Option<String>) {
    let mut parts = locale.split(['-', '_', '.']);
    let language = match parts.next().unwrap_or_default().to_lowercase().as_str() {
        "es" => "es",
        "pt" => "pt",
        _ => "en",
    };
    let country = parts
        .next()
        .filter(|part| part.len() == 2)
        .map(str::to_uppercase);
    (language, country)
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_language_and_country_from_the_locale() {
        assert_eq!(super::from_locale("es-MX"), ("es", Some("MX".into())));
        assert_eq!(super::from_locale("pt_BR.UTF-8"), ("pt", Some("BR".into())));
        assert_eq!(super::from_locale("fr-FR"), ("en", Some("FR".into())));
        assert_eq!(super::from_locale("en"), ("en", None));
    }

    use super::*;

    #[test]
    fn startup_survives_its_own_command() {
        let program = Path::new(r"C:\Luma Music\luma-app.exe");
        for startup in [Startup::Minimized, Startup::Open] {
            let command = startup.command(program).unwrap();
            assert!(command.starts_with("\"C:\\Luma Music\\luma-app.exe\""));
            assert_eq!(Startup::from_command(&command), startup);
        }
        assert_eq!(Startup::Off.command(program), None);
    }
}
