//! Esquina superior derecha: amigos y perfil.

use crate::{
    assets::Icon,
    context::Target,
    crop::Shape,
    hover::Lit,
    luma::{Luma, Route, Side},
    pages::section,
    theme::{self, px},
    widgets::{artwork, gradient, icon, text_button, tinted_button, tooltip},
};
use gpui::{
    Animation, AnimationExt, AnyElement, Bounds, ClickEvent, ClipboardItem, Context, Div,
    Focusable, FontWeight, ObjectFit, PathBuilder, Pixels, Stateful, Window, canvas, div,
    ease_out_quint, img, point, prelude::*, relative, rgba,
};
use luma_core::i18n::{fill, t};
use luma_core::model::{Card, CardKind, Item, Shelf, Track};
use std::{f32::consts::TAU, fs, path::PathBuf, time::Duration};

/// Alto de la portada del perfil.
/// Alto de la portada, la foto y su aro.
/// Forma de la portada, ancho entre alto: la misma que el recorte, para
/// que se vea igual que al encuadrarla.
pub const COVER_ASPECT: f32 = 3.4;
const PHOTO: f32 = 150.;
const RING: f32 = 7.;
/// Lo que ocupa la cabecera debajo de la portada: media foto y el nombre.
const BELOW_COVER: f32 = 170.;
const TOP_ARTISTS: usize = 10;
const TOP_TRACKS: usize = 50;
/// Canciones que se ven sin pulsar «Mostrar todo».
const TRACKS_SHOWN: usize = 5;

impl Luma {
    pub fn header_actions(&self, cx: &mut Context<Self>) -> Div {
        let steps = self.steps();
        let done = steps.iter().filter(|step| step.1).count();
        let progress = done as f32 / steps.len() as f32;
        let complete = done == steps.len();
        let side = self.side;
        let expanded = self.menu_open || self.pill_hover;
        let button = |id, kind, label, target: Side| {
            let active = side == target;
            tinted_button(
                id,
                kind,
                label,
                if active { theme::DEEP } else { theme::TEXT },
            )
            .when(active, |button| button.bg(theme::color(theme::MIST)))
        };
        div()
            .flex()
            .items_center()
            .gap_1()
            .h_full()
            .child(
                button("friends", Icon::Friends, t("Amigos"), Side::Friends)
                    .on_click(cx.listener(|this, _, _, cx| this.show_side(Side::Friends, cx))),
            )
            .child(
                div()
                    .id("profile")
                    .aria_label(t("Tu perfil"))
                    .occlude()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_1()
                    .ml_1()
                    .h(px(44.))
                    .rounded_full()
                    .cursor_pointer()
                    .when(expanded, |pill| pill.bg(theme::color(theme::RAISED)))
                    .lit_and(
                        |el, amount| el.bg(theme::veil_at(amount)),
                        cx.listener(|this, over: &bool, _, cx| {
                            this.pill_hover = *over;
                            cx.notify();
                        }),
                    )
                    // Señalado, el anillo se separa y dice cuánto falta.
                    .when(expanded && !complete, |pill| {
                        let counter = ringed(progress).child(
                            div()
                                .text_size(px(12.))
                                .font_weight(FontWeight::BOLD)
                                .child(format!("{done}/{}", steps.len())),
                        );
                        pill.child(
                            counter.with_animation(
                                "steps",
                                Animation::new(Duration::from_millis(160))
                                    .with_easing(ease_out_quint()),
                                |ring, shown| ring.w(px(44. * shown)).opacity(shown),
                            ),
                        )
                    })
                    .child(if expanded || complete {
                        ringed(0.).child(self.avatar(34.))
                    } else {
                        ringed(progress).child(self.avatar(34.))
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.menu_open = true;
                        cx.notify();
                    })),
            )
    }

    /// Primeros pasos para dejar Luma a tu gusto, y si ya están hechos.
    fn steps(&self) -> [(&'static str, bool); 5] {
        [
            (t("Escribe tu nombre"), !self.settings.name.is_empty()),
            (t("Elige una foto"), self.settings.photo.is_some()),
            (t("Escucha cinco canciones"), self.library.recent.len() >= 5),
            (
                t("Marca una canción como favorita"),
                !self.library.favorites.is_empty(),
            ),
            (
                t("Guarda un artista, disco o lista"),
                !self.library.saved.is_empty(),
            ),
        ]
    }

    fn steps_card(&self) -> Option<Div> {
        let steps = self.steps();
        let done = steps.iter().filter(|step| step.1).count();
        (done < steps.len()).then(|| {
            div()
                .flex()
                .flex_col()
                .gap_2()
                .p_4()
                .rounded(px(16.))
                .bg(theme::color(theme::MIST))
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .child(fill("Primeros pasos: {done} de {}", &[&done, &steps.len()])),
                )
                .children(steps.into_iter().map(|(label, done)| {
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .size(px(14.))
                                .rounded_full()
                                .border_2()
                                .border_color(theme::color(theme::DEEP))
                                .when(done, |dot| dot.bg(theme::color(theme::DEEP))),
                        )
                        .when(done, |row| {
                            row.text_color(theme::color(theme::DIM)).line_through()
                        })
                        .child(label)
                }))
        })
    }

    /// Foto del perfil o, si no hay, la inicial del nombre.
    fn avatar(&self, side: f32) -> AnyElement {
        self.avatar_of(self.settings.photo.as_ref(), side)
    }

    fn avatar_of(&self, photo: Option<&PathBuf>, side: f32) -> AnyElement {
        if let Some(photo) = photo {
            return img(photo.clone())
                .flex_none()
                .size(px(side))
                .rounded_full()
                .object_fit(ObjectFit::Cover)
                .into_any_element();
        }
        let initial = self
            .settings
            .name
            .chars()
            .next()
            .map(|c| c.to_uppercase().to_string());
        let frame = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(side))
            .rounded_full()
            .bg(theme::color(theme::MIST))
            .text_color(theme::color(theme::DEEP))
            .font_weight(FontWeight::BOLD)
            .text_size(px(side * 0.5));
        match initial {
            Some(initial) => frame.child(initial),
            None => frame.child(icon(Icon::Person, side * 0.6, theme::DEEP)),
        }
        .into_any_element()
    }

    // Amigos

    pub fn friends_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let track: Option<Track> = self.queue.current().cloned();
        let dim = |text: &'static str| div().text_color(theme::color(theme::DIM)).child(text);
        div()
            .flex()
            .flex_col()
            .gap_4()
            .p_5()
            .child(heading(t("Amigos")))
            .child(dim(
                "Luma todavía no tiene cuentas, así que no puede mostrar lo que escuchan tus \
                 amigos. Sí puedes enviarles lo que suena:",
            ))
            .child(match track {
                None => dim(t("Pon una canción para compartirla.")),
                Some(track) => {
                    let copied = self.copied.as_deref() == Some(track.id.as_str());
                    div()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .p_4()
                        .rounded(px(16.))
                        .bg(theme::color(theme::MIST))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_3()
                                .child(artwork(track.artwork.as_deref(), 52., 8.))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .truncate()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child(track.title.clone()),
                                        )
                                        .child(div().truncate().child(track.artist_line())),
                                ),
                        )
                        .child(
                            div().flex().child(
                                text_button(
                                    "share",
                                    if copied {
                                        t("Enlace copiado")
                                    } else {
                                        t("Copiar enlace")
                                    },
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(format!(
                                            "https://music.youtube.com/watch?v={}",
                                            track.id
                                        )));
                                        this.copied = Some(track.id.clone());
                                        cx.notify();
                                    },
                                )),
                            ),
                        )
                }
            })
            .into_any_element()
    }

    // Perfil

    pub fn profile_name(&self) -> String {
        match self.settings.name.as_str() {
            "" => t("Tu perfil").into(),
            name => name.into(),
        }
    }

    /// Calcula lo más escuchado y busca las fotos de artista que falten.
    pub fn load_top(&mut self, cx: &mut Context<Self>) {
        self.top_tracks = self.listened.top_tracks(TOP_TRACKS);
        self.top_artists = self.listened.top_artists(TOP_ARTISTS);
        let missing = self
            .top_artists
            .iter()
            .filter(|card| card.artwork.is_none());
        for card in missing.cloned().collect::<Vec<_>>() {
            let saved = self.library.saved.iter();
            let known = saved.clone().find(|saved| saved.id == card.id);
            if let Some(artwork) = known.and_then(|known| known.artwork.clone()) {
                self.found_artist(Card {
                    artwork: Some(artwork),
                    ..card
                });
                continue;
            }
            let (catalog, id) = (self.catalog.clone(), card.id.clone());
            let work = cx
                .background_executor()
                .spawn(async move { catalog.page(&id) });
            cx.spawn(async move |this, cx| {
                let header = match work.await {
                    Ok(page) => page.header.unwrap_or_default(),
                    Err(error) => {
                        log::info!("Sin foto de {}: {error:#}", card.title);
                        return;
                    }
                };
                let _ = this.update(cx, |this, cx| {
                    if header.artwork.is_some() {
                        this.found_artist(Card {
                            artwork: header.artwork,
                            ..card
                        });
                        this.save_history();
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }

    fn found_artist(&mut self, card: Card) {
        if let Some(shown) = self.top_artists.iter_mut().find(|old| old.id == card.id) {
            *shown = card.clone();
        }
        self.listened.remember_artist(card);
    }

    pub fn profile_page(&self, cx: &mut Context<Self>) -> Div {
        let following: Vec<Item> = self
            .library
            .saved
            .iter()
            .filter(|card| card.kind == CardKind::Artist)
            .cloned()
            .map(Item::Card)
            .collect();
        let shelf = |title: &str, items: Vec<Item>| Shelf {
            title: title.into(),
            items,
            link: None,
        };
        let artists = self.top_artists.iter().cloned().map(Item::Card).collect();
        let artists = shelf(t("Artistas principales este mes"), artists);
        let tracks = self.top_tracks.iter().cloned().map(Item::Track).collect();
        let tracks = shelf(t("Canciones principales este mes"), tracks);
        let first = &self.top_tracks[..self.top_tracks.len().min(TRACKS_SHOWN)];
        let nothing = artists.items.is_empty() && tracks.items.is_empty();
        let untitled = Shelf {
            title: String::new(),
            ..artists.clone()
        };
        let actions = div()
            .flex()
            .items_center()
            .gap_2()
            .ml(px(-8.))
            .child(
                big_button("profile-settings", Icon::Gear, t("Configuración"))
                    .on_click(cx.listener(|this, _, _, cx| this.open(Route::Settings, cx))),
            )
            .child(
                big_button("profile-more", Icon::More, t("Más opciones")).on_click(cx.listener(
                    |this, event: &ClickEvent, window, cx| {
                        this.open_context(Target::Profile, event.position(), window, cx);
                    },
                )),
            );
        div()
            .relative()
            .flex()
            .flex_col()
            .gap_8()
            .child(
                // El color de la portada se apaga poco a poco debajo de ella.
                div()
                    .absolute()
                    .top(px(self.cover_height() - 20.))
                    .left(px(-24.))
                    .right(px(-24.))
                    .h(px(260.))
                    .bg(gradient(0xc4ecfa, theme::PANEL)),
            )
            .child(self.profile_banner(following.len(), cx))
            .child(actions)
            .when(nothing, |page| {
                page.child(div().text_color(theme::color(theme::DIM)).child(t(
                    "Escucha música y aquí verás tus artistas y canciones del mes.",
                )))
            })
            .when(!artists.items.is_empty(), |page| {
                page.child(
                    self.top_heading(("top-all", 0), &artists, cx)
                        .child(self.carousel(0, &untitled, cx)),
                )
            })
            .when(!tracks.items.is_empty(), |page| {
                page.child(
                    self.top_heading(("top-all", 1), &tracks, cx)
                        .child(self.track_list("top", first, cx)),
                )
            })
            .when(!self.library.playlists.is_empty(), |page| {
                page.child(section(t("Tus listas")).child(self.playlist_cards(cx)))
            })
            .when(!following.is_empty(), |page| {
                page.child(self.carousel(1, &shelf(t("Siguiendo"), following), cx))
            })
            .children(self.steps_card())
    }

    fn top_heading(&self, id: (&'static str, usize), shelf: &Shelf, cx: &mut Context<Self>) -> Div {
        div().relative().flex().flex_col().gap_3().child(
            div()
                .flex()
                .items_end()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .truncate()
                                .text_size(px(22.))
                                .line_height(px(30.))
                                .font_weight(FontWeight::BOLD)
                                .child(shelf.title.clone()),
                        )
                        .child(
                            div()
                                .text_color(theme::color(theme::DIM))
                                .child(t("Solo visibles para ti")),
                        ),
                )
                .child(self.show_all(id, shelf, cx)),
        )
    }

    /// Como en Discord: la portada arriba, la foto montada sobre su borde y
    /// el nombre debajo.
    /// La portada ocupa todo el ancho de la página, con su forma fija.
    fn cover_height(&self) -> f32 {
        ((self.page_width + 48.) / COVER_ASPECT).clamp(200., 460.)
    }

    pub fn profile_banner_height(&self) -> f32 {
        self.cover_height() + BELOW_COVER
    }

    fn profile_banner(&self, following: usize, cx: &mut Context<Self>) -> Div {
        let name = self.profile_name();
        let lists = self.library.playlists.len();
        let summary = fill(
            "{following} siguiendo • {lists} {}",
            &[
                &following,
                &lists,
                &t(if lists == 1 { t("lista") } else { t("listas") }),
            ],
        );
        // Tan grande como quepa en una línea.
        let letters = name.chars().count() as f32;
        let size = (self.page_width / (letters * 0.64)).clamp(28., 56.);
        div()
            .relative()
            .flex()
            .flex_col()
            .mx(px(-24.))
            .mt(px(-20.))
            .h(px(self.profile_banner_height()))
            .child(
                div()
                    .id("profile-cover")
                    .cursor_pointer()
                    .child(cover(
                        self.settings.banner.clone(),
                        self.cover_height(),
                        16.,
                        true,
                    ))
                    .on_click(cx.listener(|this, _, window, cx| this.edit_profile(window, cx))),
            )
            .child(
                // El aro del color del fondo la separa de la portada.
                div()
                    .absolute()
                    .top(px(self.cover_height() - PHOTO / 2. - RING))
                    .left(px(24.))
                    .p(px(RING))
                    .rounded_full()
                    .bg(theme::color(0xd3f0fb))
                    .child(self.photo_button("banner-photo", PHOTO).on_click(
                        cx.listener(|this, _, window, cx| this.edit_profile(window, cx)),
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .px(px(24.))
                    .pt(px(PHOTO / 2. + RING + 14.))
                    .child(
                        div()
                            .id("banner-name")
                            .cursor_pointer()
                            .truncate()
                            .text_size(px(size))
                            .line_height(relative(1.2))
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme::color(theme::TEXT))
                            .child(name)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.edit_profile(window, cx)),
                            ),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(15.))
                            .text_color(theme::color(theme::DIM))
                            .child(summary),
                    ),
            )
    }

    /// La foto, que al señalarla invita a cambiarla.
    pub fn photo_button(&self, id: &'static str, side: f32) -> Stateful<Div> {
        self.photo_button_of(id, self.settings.photo.as_ref(), side)
    }

    fn photo_button_of(
        &self,
        id: &'static str,
        photo: Option<&PathBuf>,
        side: f32,
    ) -> Stateful<Div> {
        div()
            .id(id)
            .group(id)
            .relative()
            .flex_none()
            .size(px(side))
            .rounded_full()
            .cursor_pointer()
            .child(self.avatar_of(photo, side))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .rounded_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .bg(rgba(0x063447a6))
                    .text_color(theme::color(theme::WHITE))
                    .invisible()
                    .group_hover(id, |style| style.visible())
                    .child(icon(Icon::Pencil, side * 0.2, theme::WHITE))
                    .child(t("Cambiar foto")),
            )
    }

    pub fn edit_profile(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editing_profile = true;
        let name = self.settings.name.clone();
        self.name_field.update(cx, |field, cx| {
            field.set_text(&name, cx);
            field.select_all(cx);
        });
        window.focus(&self.name_field.focus_handle(cx), cx);
        cx.notify();
    }

    /// Cierra el editor sin guardar: lo elegido se olvida.
    pub fn close_editor(&mut self, cx: &mut Context<Self>) {
        let draft = std::mem::take(&mut self.draft);
        for file in [draft.photo, draft.banner].into_iter().flatten() {
            self.forget_copy(file);
        }
        self.editing_profile = false;
        self.refocus = true;
        cx.notify();
    }

    /// Ventana para cambiar el nombre y la foto.
    pub fn profile_editor(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let photo = self
            .draft
            .photo
            .clone()
            .or_else(|| self.settings.photo.clone());
        let close = cx.listener(|this, _: &ClickEvent, _, cx| this.close_editor(cx));
        let panel = div()
            .id("profile-editor")
            .occlude()
            .flex()
            .flex_col()
            .gap_5()
            .w(px(560.))
            .p_6()
            .rounded(px(20.))
            .bg(theme::color(theme::PANEL))
            .border_2()
            .border_color(theme::color(theme::GLOW))
            .shadow_lg()
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .items_center()
                    .child(heading(t("Detalles del perfil")).flex_1())
                    .child(
                        tinted_button("editor-close", Icon::Close, t("Cerrar"), theme::TEXT)
                            .on_click(close),
                    ),
            )
            .child(
                div()
                    .relative()
                    .h(px(EDITOR_COVER + EDITOR_PHOTO / 2.))
                    .child(self.banner_picker(cx))
                    .child(
                        div()
                            .absolute()
                            .top(px(EDITOR_COVER - EDITOR_PHOTO / 2. - RING))
                            .left(px(16.))
                            .p(px(RING))
                            .rounded_full()
                            .bg(theme::color(theme::PANEL))
                            .child(
                                self.photo_button_of("editor-photo", photo.as_ref(), EDITOR_PHOTO)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.pick_image(Shape::Round, cx, |this, file, cx| {
                                            if let Some(old) = this.draft.photo.replace(file) {
                                                this.forget_copy(old);
                                            }
                                            cx.notify();
                                        })
                                    })),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_6()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap_3()
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(theme::color(theme::DIM))
                                    .child(t("Nombre")),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .h(px(42.))
                                    .px_4()
                                    .rounded_full()
                                    .border_2()
                                    .border_color(theme::color(theme::GLOW))
                                    .child(self.name_field.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(theme::color(theme::DIM))
                                    .child(t("Tu nombre, tu foto y tu portada se guardan solo en este equipo.")),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        text_button("cancel-profile", t("Cancelar"))
                            .on_click(cx.listener(|this, _, _, cx| this.close_editor(cx))),
                    )
                    .child(
                        div()
                            .id("save-profile")
                            .flex()
                            .items_center()
                            .h(px(36.))
                            .px_5()
                            .rounded_full()
                            .cursor_pointer()
                            .bg(gradient(0x5cc6ea, 0x1597c9))
                            .text_color(theme::color(theme::WHITE))
                            .font_weight(FontWeight::BOLD)
                            .lit(|el, amount| el.shadow(crate::widgets::glow_at(amount)))
                            .child(t("Guardar"))
                            .on_click(cx.listener(|this, _, _, cx| this.save_profile(cx))),
                    ),
            );
        div()
            .id("editor-backdrop")
            .occlude()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x06344766))
            .on_click(cx.listener(|this, _, _, cx| this.close_editor(cx)))
            .child(panel)
    }

    pub fn rename(&mut self, name: &str, cx: &mut Context<Self>) {
        self.settings.name = name.trim().chars().take(40).collect();
        self.save_settings();
        cx.notify();
    }

    /// En la bienvenida la foto se usa en cuanto se elige.
    pub fn pick_photo(&mut self, cx: &mut Context<Self>) {
        self.pick_image(Shape::Round, cx, |this, file, cx| {
            this.set_photo(Some(file), cx)
        });
    }

    pub fn set_photo(&mut self, photo: Option<PathBuf>, cx: &mut Context<Self>) {
        let previous = std::mem::replace(&mut self.settings.photo, photo);
        self.save_settings();
        if let Some(previous) = previous {
            self.forget_copy(previous);
        }
        cx.notify();
    }

    /// Guarda lo del editor y lo cierra.
    pub fn save_profile(&mut self, cx: &mut Context<Self>) {
        let name = self.name_field.read(cx).text().to_owned();
        self.settings.name = name.trim().chars().take(40).collect();
        let draft = std::mem::take(&mut self.draft);
        let mut old = Vec::new();
        if let Some(photo) = draft.photo {
            old.extend(self.settings.photo.replace(photo));
        }
        if let Some(banner) = draft.banner {
            old.extend(self.settings.banner.replace(banner));
        }
        self.save_settings();
        old.into_iter().for_each(|file| self.forget_copy(file));
        self.close_editor(cx);
    }

    /// Solo se borra la copia que hizo Luma, nunca el archivo original.
    fn forget_copy(&self, file: PathBuf) {
        if file.starts_with(&self.paths.data) {
            let _ = fs::remove_file(file);
        }
    }

    /// Vista previa de la portada; al pulsarla se elige otra.
    fn banner_picker(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let banner = self
            .draft
            .banner
            .clone()
            .or_else(|| self.settings.banner.clone());
        let label = if banner.is_some() {
            t("Cambiar portada")
        } else {
            t("Elegir portada")
        };
        div()
            .id("editor-banner")
            .group("editor-banner")
            .relative()
            .h(px(EDITOR_COVER))
            .cursor_pointer()
            .child(cover(banner, EDITOR_COVER, 14., false))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .rounded(px(14.))
                    .text_color(theme::color(theme::WHITE))
                    .font_weight(FontWeight::BOLD)
                    .items_start()
                    .justify_end()
                    .p_3()
                    .bg(rgba(0x06344722))
                    .group_hover("editor-banner", |style| style.bg(rgba(0x06344799)))
                    .child(icon(Icon::Pencil, 20., theme::WHITE))
                    .child(label),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.pick_image(Shape::Wide, cx, |this, file, cx| {
                    if let Some(old) = this.draft.banner.replace(file) {
                        this.forget_copy(old);
                    }
                    cx.notify();
                })
            }))
    }
}

/// El ancho de la vista previa en el editor, entre la forma de la portada.
const EDITOR_COVER: f32 = 512. / COVER_ASPECT;
const EDITOR_PHOTO: f32 = 110.;

/// La portada elegida o, si no hay, el degradado de Luma.
/// `flat` deja rectas las esquinas de abajo, para que asome pegada al resto.
fn cover(banner: Option<PathBuf>, height: f32, radius: f32, flat: bool) -> Div {
    let round = move |el: Div| {
        if flat {
            el.rounded_t(px(radius))
        } else {
            el.rounded(px(radius))
        }
    };
    div()
        .relative()
        .w_full()
        .h(px(height))
        .map(round)
        .overflow_hidden()
        .bg(gradient(0x5cc6ea, 0x0f7fae))
        .children(banner.map(|banner| {
            let picture = img(banner)
                .absolute()
                .top_0()
                .left_0()
                .w_full()
                .h(px(height))
                .object_fit(ObjectFit::Cover);
            if flat {
                picture.rounded_t(px(radius))
            } else {
                picture.rounded(px(radius))
            }
        }))
}

/// Fotos elegidas en el editor del perfil, aún sin guardar.
#[derive(Default)]
pub struct Draft {
    pub photo: Option<PathBuf>,
    pub banner: Option<PathBuf>,
}

/// Hueco redondo para el avatar o el contador, rodeado por el anillo.
fn ringed(value: f32) -> Div {
    div()
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(44.))
        .child(ring(value))
}

/// Anillo que se completa con los primeros pasos.
fn ring(value: f32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |area: Bounds<Pixels>, (), window, _| {
            let center = area.center();
            let radius = area.size.width / 2. - px(2.);
            let mut arc = |value: f32, color: u32| {
                // Un arco completo empezaría y acabaría en el mismo punto.
                let angle = value.min(0.999) * TAU;
                let end = center + point(radius * angle.sin(), -radius * angle.cos());
                let mut path = PathBuilder::stroke(px(3.));
                path.move_to(center - point(px(0.), radius));
                path.arc_to(point(radius, radius), px(0.), value > 0.5, true, end);
                if let Ok(path) = path.build() {
                    window.paint_path(path, theme::color(color));
                }
            };
            arc(1., theme::RAISED);
            if value > 0.005 {
                arc(value, theme::GLOW);
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// Los de debajo de la portada, sin fondo y algo mayores.
fn big_button(id: &'static str, kind: Icon, label: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .aria_label(label)
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .size(px(44.))
        .rounded_full()
        .cursor_pointer()
        .lit(|el, amount| el.bg(theme::veil_at(amount)))
        .tooltip(tooltip(label))
        .child(icon(kind, 26., theme::TEXT))
}

pub fn heading(text: &'static str) -> Div {
    div().text_xl().font_weight(FontWeight::BOLD).child(text)
}
