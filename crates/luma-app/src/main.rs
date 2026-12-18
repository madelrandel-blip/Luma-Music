#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

/// Atajo con la tecla principal de cada sistema: Cmd en macOS, Ctrl en el resto.
macro_rules! shortcut {
    ($key:literal) => {
        if cfg!(target_os = "macos") {
            concat!("cmd-", $key)
        } else {
            concat!("ctrl-", $key)
        }
    };
}

mod ahead;
mod artist;
mod assets;
mod context;
mod crop;
mod field;
mod flow;
mod found;
mod home;
mod hover;
mod images;
mod library;
mod luma;
mod lyrics;
mod menu;
mod mini;
mod pages;
mod playing;
mod playlists;
mod profile;
mod results;
mod settings;
mod system;
mod theme;
mod update;
mod welcome;
mod wheel;
mod widgets;

use futures::{StreamExt, channel::mpsc};
use gpui::{
    App, Bounds, Focusable, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size,
};
use luma_core::store::{Paths, Settings};

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let paths = Paths::system();
    let hardware = paths
        .load::<Settings>(luma::SETTINGS)
        .is_none_or(|s| s.hardware);
    system::choose_graphics(hardware);
    update::tidy();
    let minimized = std::env::args().any(|argument| argument == system::MINIMIZED);
    // Dos copias a la vez se pisarían los datos: la segunda muestra la primera.
    let (call, mut calls) = mpsc::unbounded();
    let called = move || {
        let _ = call.unbounded_send(());
    };
    if system::only_copy(&paths.data, !minimized, called).is_none() {
        return;
    }
    // Los cursores de Luma, con el aire del menú de la Wii.
    #[cfg(windows)]
    if let Err(error) = gpui_platform_windows::use_own_cursors(
        include_bytes!("../assets/cursors/normal.cur"),
        include_bytes!("../assets/cursors/link.cur"),
    ) {
        log::warn!("Se usarán los cursores del sistema: {error:#}");
    }
    gpui_platform::application()
        .with_assets(assets::Assets)
        .with_http_client(images::ImageClient::new(
            paths.artwork(),
            paths.local_covers(),
        ))
        .run(move |cx: &mut App| {
            let font = include_bytes!("../assets/VarelaRound-Regular.ttf");
            if let Err(error) = cx.text_system().add_fonts(vec![font.as_slice().into()]) {
                log::error!("No se pudo cargar la tipografía: {error:#}");
            }
            cx.bind_keys(field::key_bindings());
            cx.bind_keys(luma::key_bindings());
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1240.), px(800.)),
                    cx,
                ))),
                window_min_size: Some(size(px(1080.), px(680.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Luma Music".into()),
                    appears_transparent: true,
                    ..Default::default()
                }),
                // Se crea visible aunque vaya a minimizarse: si naciera oculta,
                // GPUI conservaría al restaurarla un tamaño provisional.
                focus: !minimized,
                app_id: Some("luma-music".into()),
                ..Default::default()
            };
            let opened = cx.open_window(options, move |window, cx| {
                let main = window.window_handle();
                let view = cx.new(|cx| luma::Luma::new(paths, main, cx));
                if minimized {
                    window.minimize_window();
                }
                window.focus(&view.focus_handle(cx), cx);
                let weak = view.downgrade();
                window.on_window_should_close(cx, move |window, cx| {
                    let minimize = weak
                        .read_with(cx, |luma, _| luma.settings.close_minimizes)
                        .unwrap_or(false);
                    if minimize {
                        window.minimize_window();
                    } else {
                        // También cierra el mini reproductor.
                        cx.quit();
                    }
                    !minimize
                });
                view
            });
            cx.spawn(async move |cx| {
                let window = match opened.await {
                    Ok(window) => window,
                    Err(error) => {
                        log::error!("No se pudo abrir la ventana: {error:#}");
                        cx.update(|cx| cx.quit());
                        return;
                    }
                };
                while calls.next().await.is_some() {
                    let _ = window.update(cx, |_, window, _| window.activate_window());
                }
            })
            .detach();
            if !minimized {
                cx.activate(true);
            }
        });
}
