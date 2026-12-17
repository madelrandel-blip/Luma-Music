//! Configuración.

use crate::{
    assets::Icon,
    hover::Lit,
    luma::{Luma, MAX_CROSSFADE, Slider},
    system::{self, Startup},
    theme::{self, px},
    widgets::{icon, slider, text_button},
};
use gpui::{
    Animation, AnimationExt, AnyElement, Bounds, Context, Div, FontWeight, MouseButton,
    MouseDownEvent, PathBuilder, Pixels, Stateful, canvas, deferred, div, point, prelude::*,
    relative,
};
use luma_core::i18n::{fill, t, translate};
use luma_core::{
    audio::{BANDS, MAX_GAIN},
    catalog::Catalog,
    store::Settings,
};
use std::{fs, sync::Arc, time::Duration};

type Choice = (&'static str, &'static str);
const THEMES: [Choice; 4] = [
    ("system", "Según el sistema"),
    ("light", "Claro"),
    ("dark", "Oscuro"),
    ("amoled", "Full Amoled"),
];

/// Un país que el catálogo de Luma sabe mostrar.
pub fn is_country(code: &str) -> bool {
    COUNTRIES.iter().any(|(key, _)| *key == code)
}
const LANGUAGES: [Choice; 3] = [("es", "Español"), ("en", "English"), ("pt", "Português")];
const COUNTRIES: [Choice; 10] = [
    ("AR", "Argentina"),
    ("BR", "Brasil"),
    ("CL", "Chile"),
    ("CO", "Colombia"),
    ("EC", "Ecuador"),
    ("ES", "España"),
    ("US", "Estados Unidos"),
    ("MX", "México"),
    ("PE", "Perú"),
    ("VE", "Venezuela"),
];
/// En megabytes.
const CACHE_LIMITS: [Choice; 4] = [
    ("200", "200 MB"),
    ("500", "500 MB"),
    ("1024", "1 GB"),
    ("4096", "4 GB"),
];
const PRESETS: [(&str, [f32; 6]); 6] = [
    ("Sin correcciones", [0.; 6]),
    ("Más graves", [6., 4., 1., 0., 0., 0.]),
    ("Más agudos", [0., 0., 0., 1., 4., 6.]),
    ("Voces", [-3., -1., 2., 4., 3., 0.]),
    ("Fiesta", [5., 3., -1., 0., 3., 5.]),
    ("Suave", [2., 1., 0., -1., -2., -4.]),
];
const CUSTOM: &str = "Personalizado";
const ZOOMS: [f32; 7] = [0.7, 0.8, 0.9, 1., 1.1, 1.2, 1.3];

impl Luma {
    pub fn settings_page(&self, cx: &mut Context<Self>) -> Div {
        let settings = &self.settings;
        let limit = settings.cache_limit_mb.to_string();
        let preset = PRESETS
            .iter()
            .find(|(_, bands)| *bands == settings.sound.bands)
            .map_or(CUSTOM, |(name, _)| name);
        let presets: Vec<Choice> = PRESETS.iter().map(|(name, _)| (*name, *name)).collect();
        let zooms = ZOOMS.iter().enumerate().map(|(index, zoom)| {
            let active = (settings.zoom - zoom).abs() < 0.01;
            div()
                .id(("zoom", index))
                .flex()
                .flex_col()
                .flex_1()
                .items_center()
                .gap_1()
                .cursor_pointer()
                .child(
                    div()
                        .size(px(18.))
                        .rounded_full()
                        .border_color(theme::color(if active { theme::DEEP } else { theme::LINE }))
                        .map(|dot| {
                            if active {
                                dot.border_4()
                            } else {
                                dot.border_2()
                            }
                        }),
                )
                .child(format!("{:.0} %", zoom * 100.))
                .on_click(cx.listener(|this, _, _, cx| this.set_zoom(*zoom, cx)))
        });
        let zooms: Vec<_> = zooms.collect();

        div()
            .flex()
            .flex_col()
            .gap_8()
            .w_full()
            .max_w(px(820.))
            .mx_auto()
            .child(
                div()
                    .text_3xl()
                    .font_weight(FontWeight::BOLD)
                    .child(t("Configuración")),
            )
            .child(
                group(t("Idioma y país"))
                    .child(row(
                        t("Idioma"),
                        t("Los menús de Luma y los títulos del catálogo."),
                        self.select(
                            "language",
                            &settings.language,
                            &LANGUAGES,
                            |this, value, cx| {
                                this.settings.language = value.into();
                                luma_core::i18n::set_language(value);
                                this.reload_catalog(cx);
                                cx.refresh_windows();
                            },
                            cx,
                        ),
                    ))
                    .child(row(
                        t("País"),
                        t("Decide qué recomendaciones y novedades ves."),
                        self.select(
                            "country",
                            &settings.country,
                            &COUNTRIES,
                            |this, value, cx| {
                                this.settings.country = value.into();
                                this.reload_catalog(cx);
                            },
                            cx,
                        ),
                    )),
            )
            .child(group(t("Autoplay")).child(self.toggle(
                "autoplay",
                t("Seguir con canciones parecidas"),
                t("Cuando se acabe la cola, Luma pondrá música similar."),
                |s| &mut s.autoplay,
                cx,
            )))
            .child(
                group(t("Visualización"))
                    .child(row(
                        t("Tema"),
                        t("Los colores de Luma."),
                        self.select(
                            "theme",
                            &settings.theme,
                            &THEMES,
                            |this, value, cx| {
                                this.settings.theme = value.into();
                                this.apply_settings(cx);
                                cx.refresh_windows();
                            },
                            cx,
                        ),
                    ))
                    .child(self.toggle(
                        "library",
                        t("Biblioteca desplegada"),
                        t("Muestra los nombres junto a las carátulas de la izquierda."),
                        |s| &mut s.library_open,
                        cx,
                    ))
                    .child(self.toggle(
                        "show-playing",
                        t("Mostrar el panel de la canción al reproducir"),
                        "",
                        |s| &mut s.show_playing,
                        cx,
                    )),
            )
            .child(
                group(t("Nivel de zoom"))
                    .child(detail(t("También puedes cambiarlo con Ctrl y + o Ctrl y −.")))
                    .child(card().child(div().flex().children(zooms))),
            )
            .child(
                group(t("Sonido"))
                    .child(self.output_row(cx))
                    .child(self.crossfade_row(cx))
                    .child(self.toggle(
                        "normalize",
                        t("Igualar el volumen"),
                        t("Todas las canciones suenan igual de fuertes."),
                        |s| &mut s.sound.normalize,
                        cx,
                    ))
                    .child(self.toggle(
                        "mono",
                        t("Audio mono"),
                        t("Los dos altavoces reproducen lo mismo."),
                        |s| &mut s.sound.mono,
                        cx,
                    ))
                    .child(self.toggle(
                        "equalizer",
                        t("Ecualizador"),
                        "",
                        |s| &mut s.sound.equalizer,
                        cx,
                    ))
                    .child(
                        card()
                            .child(row(
                                t("Valores predefinidos"),
                                "",
                                self.select(
                                    "preset",
                                    preset,
                                    &presets,
                                    |this, value, cx| {
                                        let found = PRESETS.iter().find(|(name, _)| *name == value);
                                        if let Some((_, bands)) = found {
                                            this.settings.sound.bands = *bands;
                                            this.settings.sound.equalizer = true;
                                            this.apply_settings(cx);
                                        }
                                    },
                                    cx,
                                ),
                            ))
                            .child(self.equalizer(cx)),
                    ),
            )
            .child(
                group(t("Privacidad"))
                    .child(row(
                        t("Sesión privada"),
                        t("Lo que escuches no entra en Recientes ni en tu perfil. Termina al cerrar Luma."),
                        self.switch("private", self.private).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.flipped = Some("private");
                                this.toggle_private(cx);
                            },
                        )),
                    ))
                    .when(!self.library.recent.is_empty(), |group| {
                        group.child(row(
                            t("Recientes"),
                            t("Borra lo último que escuchaste y lo más escuchado de tu perfil."),
                            text_button(
                                "clear-recent",
                                if self.confirm_clear {
                                    t("Pulsa otra vez")
                                } else {
                                    t("Borrar")
                                },
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.clear_recent(cx))),
                        ))
                    }),
            )
            .child(group(t("Ventana")).child(self.startup_row(cx)).child(self.toggle(
                "close-minimizes",
                t("El botón Cerrar minimiza la ventana"),
                t("Para salir del todo, usa el menú de tu perfil."),
                |s| &mut s.close_minimizes,
                cx,
            )))
            .child(group(t("Rendimiento")).child(self.hardware_row(cx)))
            .child(
                group(t("Almacenamiento"))
                    .child(self.toggle(
                        "data-saver",
                        t("Ahorro de datos"),
                        t("Descarga las canciones a 49 kbps en vez de 130. Gastan menos, pero suenan más apagadas."),
                        |s| &mut s.data_saver,
                        cx,
                    ))
                    .child(row(
                        t("Espacio máximo para canciones"),
                        t("Lo escuchado se guarda para que empiece al instante."),
                        self.select(
                            "cache",
                            &limit,
                            &CACHE_LIMITS,
                            |this, value, cx| {
                                if let Ok(limit) = value.parse::<u64>() {
                                    this.settings.cache_limit_mb = limit;
                                    this.player.set_cache_limit(limit << 20);
                                    this.measure_audio();
                                    this.apply_settings(cx);
                                }
                            },
                            cx,
                        ),
                    ))
                    .child(row(
                        fill("Canciones guardadas: {} MB", &[&(self.audio_bytes >> 20)]),
                        t("Se vuelven a descargar cuando las escuches."),
                        text_button("clear-audio", t("Borrar caché"))
                            .on_click(cx.listener(|this, _, _, cx| this.clear_audio(cx))),
                    ))
                    .child(row(
                        t("Ubicación"),
                        self.paths.audio().display().to_string(),
                        text_button("open-audio", t("Abrir carpeta")).on_click(
                            cx.listener(|this, _, _, cx| cx.open_with_system(&this.paths.audio())),
                        ),
                    )),
            )
            .child(group(t("Restablecer")).child(row(
                t("Restablecer Luma"),
                t("Borra todos tus datos y Luma se abre como la primera vez."),
                text_button("reset", t("Borrar todo"))
                    .text_color(theme::color(theme::ALERT))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.confirm_reset = true;
                        cx.notify();
                    })),
            )))
    }

    /// Lo deja todo como recién instalado y vuelve a abrir Luma.
    fn reset_everything(&mut self, cx: &mut Context<Self>) {
        // Nada debe volver a escribirse mientras se cierra.
        self.wiped = true;
        self.player.set_paused(true);
        let _ = system::set_startup(Startup::Off);
        let _ = fs::remove_dir_all(&self.paths.data);
        // Las herramientas no son datos del usuario y tardan en bajarse de nuevo.
        if let Ok(entries) = fs::read_dir(&self.paths.cache) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.file_name().is_some_and(|name| name == "tools") {
                    continue;
                }
                let _ = if path.is_dir() {
                    fs::remove_dir_all(&path)
                } else {
                    fs::remove_file(&path)
                };
            }
        }
        cx.restart();
    }

    /// Aviso antes de borrarlo todo.
    pub fn reset_dialog(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let close = |this: &mut Self, cx: &mut Context<Self>| {
            this.confirm_reset = false;
            cx.notify();
        };
        let lost = [
            t("Tu nombre, tu foto y tu portada"),
            t("Tus listas, favoritas y lo guardado"),
            t("Lo que escuchaste y tus recomendaciones"),
            t("Tus ajustes y las canciones guardadas en el equipo"),
        ];
        let panel = div()
            .id("reset-dialog")
            .occlude()
            .flex()
            .flex_col()
            .gap_4()
            .w(px(520.))
            .p_6()
            .rounded(px(20.))
            .bg(theme::color(theme::PANEL))
            .border_2()
            .border_color(theme::color(theme::ALERT))
            .shadow_lg()
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(crate::profile::heading(t("¿Borrar todos tus datos?")))
            .child(div().text_color(theme::color(theme::DIM)).child(t(
                "Luma se cerrará y se abrirá como la primera vez. Se borrará:",
            )))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(lost.map(|item| div().flex().gap_2().child("•").child(item))),
            )
            .child(div().font_weight(FontWeight::BOLD).child(t(
                "No se puede deshacer. Tus archivos de música del equipo no se tocan.",
            )))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        text_button("reset-cancel", t("Cancelar"))
                            .on_click(cx.listener(move |this, _, _, cx| close(this, cx))),
                    )
                    .child(
                        div()
                            .id("reset-confirm")
                            .flex()
                            .items_center()
                            .h(px(36.))
                            .px_5()
                            .rounded_full()
                            .cursor_pointer()
                            .bg(theme::color(theme::ALERT))
                            .text_color(theme::color(theme::WHITE))
                            .font_weight(FontWeight::BOLD)
                            .child(t("Borrar todo"))
                            .on_click(cx.listener(|this, _, _, cx| this.reset_everything(cx))),
                    ),
            );
        div()
            .id("reset-backdrop")
            .occlude()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::rgba(0x06344766))
            .on_click(cx.listener(move |this, _, _, cx| close(this, cx)))
            .child(panel)
    }

    fn hardware_row(&self, cx: &mut Context<Self>) -> Div {
        let wanted = self.settings.hardware;
        let graphics = self.graphics.as_ref();
        let active = graphics.map(|graphics| !graphics.is_software_emulated);
        let explanation = match graphics {
            Some(graphics) if active == Some(true) => {
                fill("Luma se dibuja con {}.", &[&graphics.device_name.trim()])
            }
            _ => t("Luma se dibuja con el procesador, que va más lento.").into(),
        };
        let pending = active.is_some_and(|active| active != wanted);
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(row(
                t("Usar la aceleración por hardware"),
                explanation,
                self.switch("hardware", wanted)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.settings.hardware = !this.settings.hardware;
                        this.flipped = Some("hardware");
                        this.apply_settings(cx);
                    })),
            ))
            .when(pending, |column| {
                column.child(
                    card().child(row(
                        t("El cambio se aplica al volver a abrir Luma"),
                        t("La música se detendrá un momento."),
                        text_button("restart", t("Reiniciar Luma"))
                            .on_click(cx.listener(|_, _, _, cx| cx.restart())),
                    )),
                )
            })
    }

    fn startup_row(&self, cx: &mut Context<Self>) -> Div {
        const OPTIONS: [(Startup, Choice); 3] = [
            (Startup::Off, ("off", "No")),
            (Startup::Minimized, ("minimized", "Sí, minimizada")),
            (Startup::Open, ("open", "Sí")),
        ];
        let current = OPTIONS.iter().find(|(startup, _)| *startup == self.startup);
        let current = current.map_or("", |(_, (key, _))| key);
        row(
            t("Abrir Luma al iniciar sesión en el equipo"),
            "",
            self.select(
                "startup",
                current,
                &OPTIONS.map(|(_, choice)| choice),
                |this, value, cx| {
                    let chosen = OPTIONS.iter().find(|(_, (key, _))| *key == value);
                    let Some((startup, _)) = chosen else { return };
                    if let Err(error) = system::set_startup(*startup) {
                        log::error!("No se pudo cambiar el arranque: {error:#}");
                        this.notice(t("Windows no permitió cambiar el arranque").into(), cx);
                    }
                    this.startup = system::startup();
                },
                cx,
            ),
        )
    }

    fn output_row(&self, cx: &mut Context<Self>) -> Div {
        let current = &self.settings.output;
        let mut options = vec![(String::new(), t("Predeterminada del sistema").to_owned())];
        for output in self.outputs.iter().flatten() {
            options.push((output.id.clone(), output.name.clone()));
        }
        if options.iter().all(|(id, _)| id != current) {
            let name = match self.outputs {
                Some(_) => t("No conectada"),
                None => t("Buscando…"),
            };
            options.push((current.clone(), name.into()));
        }
        row(
            t("Salida de audio"),
            t("Si la elegida no está conectada, se usa la predeterminada."),
            self.select(
                "output",
                current,
                &options,
                |this, value, cx| {
                    this.settings.output = value.into();
                    this.player.set_output(value);
                    this.apply_settings(cx);
                },
                cx,
            ),
        )
    }

    fn crossfade_row(&self, cx: &mut Context<Self>) -> Div {
        let seconds = self.settings.crossfade;
        let value = f32::from(seconds) / f32::from(MAX_CROSSFADE);
        let control = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_3()
            .child(div().w(px(170.)).child(
                slider("crossfade", &self.crossfade, value, theme::GLOW).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseDownEvent, _, cx| {
                        this.begin_drag(Slider::Crossfade, event.position, cx);
                    }),
                ),
            ))
            .child(div().w(px(44.)).text_right().child(match seconds {
                0 => t("No").to_owned(),
                _ => format!("{seconds} s"),
            }));
        row(
            t("Fundido entre canciones"),
            t("Una se apaga mientras empieza la siguiente."),
            control,
        )
    }

    /// Fila con un interruptor ligado a un ajuste.
    fn toggle(
        &self,
        id: &'static str,
        label: &'static str,
        explanation: &'static str,
        field: fn(&mut Settings) -> &mut bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let on = *field(&mut self.settings.clone());
        let control = self
            .switch(id, on)
            .on_click(cx.listener(move |this, _, _, cx| {
                let value = field(&mut this.settings);
                *value = !*value;
                this.flipped = Some(id);
                this.apply_settings(cx);
            }));
        row(label, explanation, control)
    }

    pub fn switch(&self, id: &'static str, on: bool) -> Stateful<Div> {
        const TRAVEL: f32 = 20.;
        let knob = div()
            .absolute()
            .top(px(3.))
            .size(px(18.))
            .rounded_full()
            .bg(theme::color(theme::PANEL))
            .shadow_sm();
        let place = move |knob: Div, progress: f32| {
            let progress = if on { progress } else { 1. - progress };
            knob.left(px(3. + TRAVEL * progress))
        };
        div()
            .id(id)
            .flex_none()
            .relative()
            .w(px(24. + TRAVEL))
            .h(px(24.))
            .rounded_full()
            .cursor_pointer()
            .bg(theme::color(if on { theme::GLOW } else { theme::LINE }))
            // Solo se anima el que se acaba de pulsar, no todos al abrir.
            .child(if self.flipped == Some(id) {
                knob.with_animation(
                    if on { "knob-on" } else { "knob-off" },
                    Animation::new(Duration::from_millis(150)).with_easing(gpui::ease_in_out),
                    place,
                )
                .into_any_element()
            } else {
                place(knob, 1.).into_any_element()
            })
    }

    /// Lista desplegable. `choose` recibe la clave elegida.
    fn select(
        &self,
        id: &'static str,
        current: &str,
        options: &[(impl AsRef<str>, impl AsRef<str>)],
        choose: fn(&mut Self, &str, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let label = options
            .iter()
            .find(|(key, _)| key.as_ref() == current)
            .map_or_else(
                || current.to_owned(),
                |(_, name)| translate(name.as_ref()).to_owned(),
            );
        let frame = || {
            div()
                .w(px(240.))
                .rounded(px(12.))
                .bg(theme::color(theme::PANEL))
                .border_2()
        };
        let menu = (self.open_select == Some(id)).then(|| {
            // Tapa al propio botón: pulsar fuera, o en él, lo cierra.
            deferred(
                frame()
                    .id("options")
                    .occlude()
                    .absolute()
                    .top_0()
                    .right_0()
                    .max_h(px(300.))
                    .overflow_y_scroll()
                    .p_1()
                    .border_color(theme::color(theme::GLOW))
                    .shadow_lg()
                    .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                        this.open_select = None;
                        cx.notify();
                    }))
                    .children(options.iter().enumerate().map(|(index, (key, name))| {
                        let key = key.as_ref().to_owned();
                        div()
                            .id(index)
                            .px_3()
                            .py_1()
                            .rounded_lg()
                            .cursor_pointer()
                            .when(key == current, |option| {
                                option
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme::color(theme::DEEP))
                            })
                            .lit(|el, amount| el.bg(theme::tint(theme::MIST, amount)))
                            .child(translate(name.as_ref()).to_owned())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_select = None;
                                choose(this, &key, cx);
                                cx.notify();
                            }))
                    })),
            )
        });
        div()
            .flex_none()
            .relative()
            .child(
                frame()
                    .id(id)
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(36.))
                    .px_3()
                    .cursor_pointer()
                    .border_color(theme::color(theme::LINE))
                    .lit(|el, amount| el.border_color(theme::mix(theme::LINE, theme::GLOW, amount)))
                    .gap_2()
                    .child(div().min_w_0().truncate().child(label))
                    .child(icon(Icon::Down, 16., theme::DIM))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_select = Some(id);
                        cx.notify();
                    })),
            )
            .children(menu)
            .into_any_element()
    }

    /// Curva del ecualizador; sus puntos se arrastran en vertical.
    fn equalizer(&self, cx: &mut Context<Self>) -> Div {
        let sound = &self.settings.sound;
        let color = if sound.equalizer {
            theme::GLOW
        } else {
            theme::LINE
        };
        let heights = sound.bands.map(|gain| 0.5 - gain / MAX_GAIN / 2.);
        let track = self.equalizer.clone();
        let last = (BANDS.len() - 1) as f32;
        let curve = canvas(
            move |area, _, _| track.place(area),
            move |area: Bounds<Pixels>, (), window, _| {
                let at = |index: usize| {
                    area.origin
                        + point(
                            area.size.width * (index as f32 / last),
                            area.size.height * heights[index],
                        )
                };
                let mut below = PathBuilder::fill();
                let mut line = PathBuilder::stroke(px(3.));
                below.move_to(area.bottom_left());
                line.move_to(at(0));
                for index in 0..heights.len() {
                    below.line_to(at(index));
                    if index > 0 {
                        line.line_to(at(index));
                    }
                }
                below.line_to(area.bottom_right());
                below.close();
                if let Ok(path) = below.build() {
                    window.paint_path(path, theme::hsla(color).opacity(0.25));
                }
                if let Ok(path) = line.build() {
                    window.paint_path(path, theme::color(color));
                }
            },
        );
        let name = |frequency: f32| {
            if frequency < 1000. {
                format!("{frequency} Hz")
            } else {
                format!("{} kHz", frequency / 1000.)
            }
        };
        let scale = |text: &'static str| {
            div()
                .text_size(px(12.))
                .text_color(theme::color(theme::DIM))
                .child(text)
        };
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_none()
                            .w(px(44.))
                            .justify_between()
                            .child(scale("+12 dB"))
                            .child(scale("0"))
                            .child(scale("−12 dB")),
                    )
                    .child(
                        div()
                            .id("equalizer-curve")
                            .relative()
                            .flex_1()
                            .h(px(150.))
                            .mr(px(28.))
                            .cursor_ns_resize()
                            .children((0..BANDS.len()).map(|index| {
                                div()
                                    .absolute()
                                    .left(relative(index as f32 / last))
                                    .w(px(1.))
                                    .h_full()
                                    .bg(theme::color(theme::LINE))
                            }))
                            .child(curve.absolute().size_full())
                            .children(heights.into_iter().enumerate().map(|(index, height)| {
                                div()
                                    .absolute()
                                    .left(relative(index as f32 / last))
                                    .top(relative(height))
                                    .ml(px(-7.))
                                    .mt(px(-7.))
                                    .size(px(14.))
                                    .rounded_full()
                                    .border_3()
                                    .border_color(theme::color(color))
                                    .bg(theme::color(theme::PANEL))
                            }))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                    let x = this.equalizer.fraction(event.position.x);
                                    let band = (x * last).round() as usize;
                                    this.begin_drag(Slider::Band(band), event.position, cx);
                                }),
                            ),
                    ),
            )
            .child(
                // Cada nombre ocupa lo mismo y queda centrado bajo su punto.
                div()
                    .relative()
                    .h(px(20.))
                    .ml(px(56.))
                    .mr(px(28.))
                    .children(BANDS.iter().enumerate().map(|(index, frequency)| {
                        div()
                            .absolute()
                            .left(relative(index as f32 / last))
                            .ml(px(-28.))
                            .w(px(56.))
                            .text_center()
                            .text_size(px(12.))
                            .text_color(theme::color(theme::DIM))
                            .child(name(*frequency))
                    })),
            )
            .child(div().flex().justify_end().child(
                text_button("equalizer-reset", t("Restablecer")).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.settings.sound.bands = [0.; 6];
                        this.apply_settings(cx);
                    },
                )),
            ))
    }

    /// Guarda los ajustes y los aplica a lo que esté sonando.
    pub fn apply_settings(&mut self, cx: &mut Context<Self>) {
        self.player.set_sound(self.settings.sound.clone());
        self.player.set_data_saver(self.settings.data_saver);
        self.save_settings();
        cx.notify();
    }

    pub fn set_zoom(&mut self, zoom: f32, cx: &mut Context<Self>) {
        self.settings.zoom = zoom.clamp(ZOOMS[0], ZOOMS[ZOOMS.len() - 1]);
        self.apply_settings(cx);
    }

    /// El idioma y el país cambian todo lo que viene del catálogo.
    fn reload_catalog(&mut self, cx: &mut Context<Self>) {
        self.save_settings();
        self.catalog = Arc::new(Catalog::new(
            &self.settings.language,
            &self.settings.country,
        ));
        self.because.clear();
        self.recommend(cx);
    }

    fn saved_audio(&self) -> impl Iterator<Item = fs::DirEntry> + use<> {
        let files = fs::read_dir(self.paths.audio())
            .into_iter()
            .flatten()
            .flatten();
        files.filter(|file| {
            file.path()
                .extension()
                .is_some_and(|extension| extension == "m4a")
        })
    }

    pub fn measure_audio(&mut self) {
        let sizes = self.saved_audio().filter_map(|file| file.metadata().ok());
        self.audio_bytes = sizes.map(|info| info.len()).sum();
    }

    fn clear_audio(&mut self, cx: &mut Context<Self>) {
        // La canción que suena no se corta: ya está en memoria.
        for file in self.saved_audio() {
            let _ = fs::remove_file(file.path());
        }
        self.measure_audio();
        cx.notify();
    }

    fn clear_recent(&mut self, cx: &mut Context<Self>) {
        if self.confirm_clear {
            self.library.recent.clear();
            self.listened.clear();
            self.because.clear();
            self.recommend(cx);
            self.save_history();
            self.save_library();
        }
        self.confirm_clear = !self.confirm_clear;
        cx.notify();
    }
}

fn group(name: &'static str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(div().text_lg().font_weight(FontWeight::BOLD).child(name))
}

fn card() -> Div {
    div()
        .flex()
        .flex_col()
        .gap_4()
        .p_4()
        .rounded(px(16.))
        .bg(theme::color(theme::GROUND))
        .border_2()
        .border_color(theme::color(theme::RAISED))
}

fn detail(text: impl Into<gpui::SharedString>) -> Div {
    div()
        .text_size(px(13.))
        .text_color(theme::color(theme::DIM))
        .child(text.into())
}

fn row(
    label: impl Into<gpui::SharedString>,
    explanation: impl Into<gpui::SharedString>,
    control: impl IntoElement,
) -> Div {
    let explanation = explanation.into();
    div()
        .flex()
        .items_center()
        .gap_6()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(label.into())
                .when(!explanation.is_empty(), |text| {
                    text.child(detail(explanation))
                }),
        )
        .child(control)
}
