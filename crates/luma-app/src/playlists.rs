//! Listas propias: su página, el menú para añadir canciones y los avisos.

use crate::{
    assets::Icon,
    context::Target,
    hover::Lit,
    library::hero,
    luma::{Luma, Route},
    theme::{self, px},
    widgets::{artwork, gradient, icon, text_button, tinted_button},
};
use anyhow::Context as _;
use gpui::{
    AnyElement, App, ClickEvent, Context, Div, Focusable, FontWeight, MouseButton, ObjectFit,
    Pixels, Point, SharedString, Window, anchored, div, img, prelude::*,
};
use luma_core::i18n::{fill, t};
use luma_core::{
    links::{self, Shared},
    local,
    model::{Card, CardKind},
    model::{Track, clock},
    store::Playlist,
};
use std::{path::PathBuf, time::Duration};

/// La ventana de una lista que aún no existe: la que se va a importar.
pub const NEW_LIST: u64 = u64::MAX;

/// Lo que trajo un enlace.
enum Loaded {
    Song(Track),
    Playlist(Option<String>, Vec<Track>),
}

/// Lo elegido en la ventana de una lista, hasta guardar.
#[derive(Default)]
pub struct ListDraft {
    pub cover: Option<PathBuf>,
    pub drop_cover: bool,
    pub shallow: bool,
    pub color: Option<u8>,
    /// Otra carpeta de la que leer las canciones.
    pub folder: Option<PathBuf>,
}

const SEA: (u32, u32) = (0x5cc6ea, 0x0f7fae);
const NAME_LIMIT: usize = 80;
const TOAST: Duration = Duration::from_millis(2600);

/// Canciones que esperan lista y el punto donde se abre el menú.
pub struct Adding {
    tracks: Vec<Track>,
    at: Point<Pixels>,
}

/// Canción que se arrastra para cambiarla de sitio.
struct Moved {
    id: String,
    title: String,
}

pub struct MovedLabel(pub SharedString);

impl Render for MovedLabel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .max_w(px(280.))
            .truncate()
            .px_4()
            .py_2()
            .rounded_full()
            .font_family(theme::FONT)
            .text_sm()
            .text_color(theme::color(theme::TEXT))
            .bg(theme::color(theme::PANEL))
            .border_2()
            .border_color(theme::color(theme::GLOW))
            .child(self.0.clone())
    }
}

pub fn songs(count: usize) -> String {
    match count {
        1 => t("1 canción").into(),
        _ => fill("{count} canciones", &[&count]),
    }
}

/// Carpeta de una lista importada. Las importadas antes de guardarla se
/// reconocen porque todas sus canciones son archivos de una misma carpeta.
fn folder_of(list: &Playlist) -> Option<PathBuf> {
    if list.folder.is_some() {
        return list.folder.clone();
    }
    let mut common: Option<PathBuf> = None;
    for track in &list.tracks {
        let parent = local::path_of(&track.id)?.parent()?.to_path_buf();
        common = Some(match common {
            None => parent,
            Some(mut folder) => {
                while !parent.starts_with(&folder) {
                    folder = folder.parent()?.to_path_buf();
                }
                folder
            }
        });
    }
    common
}

/// Portada hecha con las carátulas de la lista.
pub fn cover(list: &Playlist, side: f32, radius: f32) -> AnyElement {
    if let Some(file) = &list.cover {
        return div()
            .flex_none()
            .size(px(side))
            .rounded(px(radius))
            .overflow_hidden()
            .child(
                img(file.clone())
                    .size(px(side))
                    .rounded(px(radius))
                    .object_fit(ObjectFit::Cover),
            )
            .into_any_element();
    }
    if let Some(color) = list.color {
        return tinted_cover(color, side, radius);
    }
    let mut urls: Vec<&str> = Vec::new();
    for url in list.tracks.iter().filter_map(|t| t.artwork.as_deref()) {
        if !urls.contains(&url) {
            urls.push(url);
        }
        if urls.len() == 4 {
            let gap = side / 40.;
            let part = (side - gap) / 2.;
            return div()
                .flex()
                .flex_none()
                .flex_col()
                .gap(px(gap))
                .children(urls.chunks(2).map(|pair| {
                    let parts = pair.iter().map(|url| artwork(Some(url), part, radius / 2.));
                    div().flex().gap(px(gap)).children(parts)
                }))
                .into_any_element();
        }
    }
    if let Some(url) = urls.first() {
        return artwork(Some(url), side, radius);
    }
    blank_cover(side, radius)
}

/// Colores para el icono de una lista: de arriba y de abajo del degradado.
pub const COLORS: [(u32, u32); 8] = [
    (0xa9e2f6, 0x3aa9d6),
    (0xf7a8c4, 0xe0457b),
    (0xc9b3f5, 0x7b52d6),
    (0xa8e6b4, 0x2fa34f),
    (0xfcd28a, 0xf08a1c),
    (0xf7a59b, 0xd93a2b),
    (0xfbe58d, 0xe0b416),
    (0xd5dbe1, 0x7b8794),
];

/// Portada genérica: una nota sobre el degradado de Luma.
pub fn blank_cover(side: f32, radius: f32) -> AnyElement {
    tinted_cover(0, side, radius)
}

pub fn tinted_cover(color: u8, side: f32, radius: f32) -> AnyElement {
    let (top, bottom) = COLORS[color as usize % COLORS.len()];
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(side))
        .rounded(px(radius))
        .bg(gradient(top, bottom))
        .child(icon(Icon::Note, side * 0.48, theme::WHITE))
        .into_any_element()
}

impl Luma {
    // Cambios

    fn create_playlist(&mut self) -> u64 {
        let id = self.library.create_playlist();
        self.save_library();
        id
    }

    /// Crea una lista, la abre y deja escribir su nombre.
    pub fn new_playlist(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.create_playlist();
        self.open(Route::Playlist(id), cx);
        self.begin_rename(id, window, cx);
    }

    pub fn edit_playlist(
        &mut self,
        id: u64,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Playlist),
    ) {
        if let Some(list) = self.library.playlist_mut(id) {
            change(list);
            self.save_library();
            cx.notify();
        }
    }

    /// Abre la ventana para una lista nueva que leerá la carpeta elegida.
    fn begin_import(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.forget_list_draft();
        let name: String = folder
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(t("Canciones del equipo"))
            .chars()
            .take(NAME_LIMIT)
            .collect();
        self.flipped = None;
        self.list_draft = ListDraft {
            folder: Some(folder),
            ..ListDraft::default()
        };
        self.playlist_field.update(cx, |field, cx| {
            field.set_text(&name, cx);
            field.select_all(cx);
        });
        window.focus(&self.playlist_field.read(cx).focus_handle(cx), cx);
        self.renaming = Some(NEW_LIST);
        cx.notify();
    }

    /// Abre la ventana para editar la lista.
    pub fn begin_rename(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(list) = self.library.playlist(id).cloned() else {
            return;
        };
        self.forget_list_draft();
        self.flipped = None;
        self.list_draft = ListDraft {
            cover: None,
            drop_cover: false,
            shallow: list.shallow,
            color: list.color,
            folder: None,
        };
        self.playlist_field.update(cx, |field, cx| {
            field.set_text(&list.name, cx);
            field.select_all(cx);
        });
        window.focus(&self.playlist_field.read(cx).focus_handle(cx), cx);
        self.renaming = Some(id);
        cx.notify();
    }

    /// Guarda lo de la ventana. Un nombre vacío se queda como estaba.
    pub fn finish_rename(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.renaming.take() else {
            return;
        };
        self.refocus = true;
        let text = self.playlist_field.read(cx).text().trim().to_owned();
        let draft = std::mem::take(&mut self.list_draft);
        let creating = id == NEW_LIST;
        let id = if creating {
            let id = self.create_playlist();
            let name = draft
                .folder
                .as_ref()
                .and_then(|folder| folder.file_name())
                .and_then(|name| name.to_str())
                .unwrap_or(t("Canciones del equipo"))
                .chars()
                .take(NAME_LIMIT)
                .collect();
            self.edit_playlist(id, cx, |list| {
                list.name = name;
                // Distinto del borrador, para que se lea la carpeta.
                list.shallow = !draft.shallow;
            });
            self.open(Route::Playlist(id), cx);
            id
        } else {
            id
        };
        let mut old = None;
        let mut rescan = None;
        self.edit_playlist(id, cx, |list| {
            if !text.is_empty() {
                list.name = text.chars().take(NAME_LIMIT).collect();
            }
            list.color = draft.color;
            if let Some(cover) = draft.cover {
                old = list.cover.replace(cover);
            } else if draft.drop_cover {
                old = list.cover.take();
            }
            if list.shallow != draft.shallow || draft.folder.is_some() {
                list.shallow = draft.shallow;
                list.folder = draft.folder.clone().or_else(|| folder_of(list));
                rescan = list.folder.clone();
            }
        });
        if let Some(old) = old {
            let _ = std::fs::remove_file(old);
        }
        if let Some(folder) = rescan {
            self.rescan(id, folder, !draft.shallow, cx);
        }
        cx.notify();
    }

    /// Cierra la ventana sin guardar.
    pub fn cancel_rename(&mut self) -> bool {
        let renaming = self.renaming.take().is_some();
        self.forget_list_draft();
        self.refocus |= renaming;
        renaming
    }

    /// Elige otra carpeta para la lista; se lee al guardar.
    fn pick_list_folder(&mut self, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t("Usar esta carpeta").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                if this.renaming.is_some() {
                    this.list_draft.folder = paths.into_iter().next();
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn forget_list_draft_cover(&mut self) {
        if let Some(file) = self.list_draft.cover.take() {
            let _ = std::fs::remove_file(file);
        }
    }

    fn forget_list_draft(&mut self) {
        if let Some(file) = std::mem::take(&mut self.list_draft).cover {
            let _ = std::fs::remove_file(file);
        }
    }

    /// Vuelve a leer la carpeta de una lista importada.
    fn rescan(&mut self, id: u64, folder: PathBuf, deep: bool, cx: &mut Context<Self>) {
        let covers = self.paths.local_covers();
        self.notice(t("Leyendo las canciones de la carpeta…").into(), cx);
        cx.spawn(async move |this, cx| {
            let tracks = cx
                .background_executor()
                .spawn(async move { local::scan(&folder, &covers, deep) })
                .await;
            let _ = this.update(cx, |this, cx| {
                let count = tracks.len();
                this.edit_playlist(id, cx, |list| list.tracks = tracks);
                this.notice(songs(count), cx);
            });
        })
        .detach();
    }

    /// Ventana con el nombre, la portada y, si salió de una carpeta, sus subcarpetas.
    pub fn list_editor(&self, id: u64, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let list = self.library.playlist(id).cloned().unwrap_or_default();
        let draft = &self.list_draft;
        let mut shown = list.clone();
        if draft.drop_cover {
            shown.cover = None;
        }
        if draft.cover.is_some() {
            shown.cover = draft.cover.clone();
        }
        shown.color = draft.color;
        let has_cover = shown.cover.is_some();
        let label = |text: &'static str| {
            div()
                .text_size(px(13.))
                .text_color(theme::color(theme::DIM))
                .child(text)
        };
        let picture = div()
            .id("list-editor-cover")
            .group("list-editor-cover")
            .relative()
            .flex_none()
            .cursor_pointer()
            .child(cover(&shown, 180., 16.))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .items_center()
                    .justify_center()
                    .rounded(px(16.))
                    .bg(gpui::rgba(0x06344799))
                    .text_color(theme::color(theme::WHITE))
                    .font_weight(FontWeight::BOLD)
                    .invisible()
                    .group_hover("list-editor-cover", |s| s.visible())
                    .child(icon(Icon::Pencil, 32., theme::WHITE))
                    .child(t("Elegir imagen")),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.pick_image(crate::crop::Shape::Square, cx, |this, file, cx| {
                    this.forget_list_draft_cover();
                    this.list_draft.cover = Some(file);
                    cx.notify();
                })
            }));
        let mut fields = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap_3()
            .child(label(t("Nombre")))
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(px(42.))
                    .px_4()
                    .rounded_full()
                    .border_2()
                    .border_color(theme::color(theme::GLOW))
                    .child(self.playlist_field.clone()),
            );
        let swatch = |id: usize, choice: Option<u8>| {
            let picked = draft.color.unwrap_or(0) == choice.unwrap_or(0) && !has_cover;
            let (top, bottom) = COLORS[choice.unwrap_or(0) as usize];
            div()
                .id(("list-color", id))
                .flex()
                .items_center()
                .justify_center()
                .size(px(26.))
                .rounded_full()
                .cursor_pointer()
                .bg(gradient(top, bottom))
                .border_2()
                .border_color(theme::color(if picked {
                    theme::TEXT
                } else {
                    theme::PANEL
                }))
                .lit(|el, amount| el.shadow(crate::widgets::glow_at(amount)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.forget_list_draft_cover();
                    this.list_draft.drop_cover = true;
                    this.list_draft.color = choice;
                    cx.notify();
                }))
        };
        fields = fields.child(label(t("Color"))).child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .children((0..COLORS.len()).map(|i| swatch(i, Some(i as u8)))),
        );
        if has_cover {
            fields = fields.child(div().flex().child(
                text_button("list-editor-uncover", t("Quitar portada")).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.forget_list_draft_cover();
                        this.list_draft.drop_cover = true;
                        cx.notify();
                    },
                )),
            ));
        }
        let folder = draft
            .folder
            .clone()
            .or_else(|| folder_of(&list))
            .map(|folder| {
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .p_4()
                    .rounded(px(14.))
                    .bg(theme::color(theme::RAISED))
                    .child(icon(Icon::Folder, 22., theme::GLOW))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .child(
                                div()
                                    .font_weight(FontWeight::BOLD)
                                    .child(t("Leer las subcarpetas")),
                            )
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(theme::color(theme::DIM))
                                    .truncate()
                                    .child(folder.display().to_string()),
                            ),
                    )
                    .child(
                        div()
                            .id("list-editor-folder")
                            .flex_none()
                            .text_size(px(13.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme::color(theme::GLOW))
                            .cursor_pointer()
                            .hover(|s| s.underline())
                            .child(t("Cambiar carpeta"))
                            .on_click(cx.listener(|this, _, _, cx| this.pick_list_folder(cx))),
                    )
                    .child(
                        self.switch("list-editor-deep", !draft.shallow)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.list_draft.shallow = !this.list_draft.shallow;
                                this.flipped = Some("list-editor-deep");
                                cx.notify();
                            })),
                    )
            });
        let panel = div()
            .id("list-editor")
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
                    .child(
                        crate::profile::heading(if id == NEW_LIST {
                            t("Importar una carpeta")
                        } else {
                            t("Editar lista")
                        })
                        .flex_1(),
                    )
                    .child(
                        tinted_button("list-editor-close", Icon::Close, t("Cerrar"), theme::TEXT)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.cancel_rename();
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_6()
                    .child(picture)
                    .child(fields),
            )
            .children(folder)
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        text_button("list-editor-cancel", t("Cancelar")).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.cancel_rename();
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        div()
                            .id("list-editor-save")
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
                            .child(if id == NEW_LIST {
                                t("Crear")
                            } else {
                                t("Guardar")
                            })
                            .on_click(cx.listener(|this, _, _, cx| this.finish_rename(cx))),
                    ),
            );
        div()
            .id("list-editor-backdrop")
            .occlude()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::rgba(0x06344766))
            .on_click(cx.listener(|this, _, _, cx| {
                this.cancel_rename();
                cx.notify();
            }))
            .child(panel)
    }

    /// Borra sin preguntar: ya se eligió en el menú.
    pub fn forget_playlist(&mut self, id: u64, cx: &mut Context<Self>) {
        self.confirm_clear = true;
        let shown = self.route == Route::Playlist(id);
        let route = self.route.clone();
        self.delete_playlist(id, cx);
        // Si se estaba viendo otra cosa, se queda ahí.
        if !shown {
            self.route = route;
            self.load(cx);
        }
    }

    /// Crea una lista con las canciones de una carpeta del equipo.
    pub fn import_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t("Importar esta carpeta").into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else {
                return;
            };
            let Some(folder) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update_in(cx, |this, window, cx| this.begin_import(folder, window, cx));
        })
        .detach();
    }

    pub fn open_link_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.link_open = true;
        self.link_busy = false;
        self.link_field
            .update(cx, |field, cx| field.set_text("", cx));
        window.focus(&self.link_field.read(cx).focus_handle(cx), cx);
        cx.notify();
    }

    pub fn close_link_dialog(&mut self, cx: &mut Context<Self>) {
        self.link_open = false;
        self.refocus = true;
        cx.notify();
    }

    /// Una lista se guarda entre las del usuario; una canción empieza a sonar.
    pub fn load_link(&mut self, cx: &mut Context<Self>) {
        if self.link_busy {
            return;
        }
        let text = self.link_field.read(cx).text().to_owned();
        let Some(shared) = links::read(&text) else {
            let text = t("Ese enlace no es de una canción ni de una lista de YouTube.");
            return self.notice(text.into(), cx);
        };
        self.link_busy = true;
        cx.notify();
        let catalog = self.catalog.clone();
        let work = cx.background_executor().spawn(async move {
            match shared {
                Shared::Song(id) => {
                    let radio = catalog.similar(&id)?;
                    let song = radio.into_iter().find(|track| track.id == id);
                    anyhow::Ok(Loaded::Song(song.context("sin la canción")?))
                }
                Shared::Playlist(id) => {
                    let card = Card {
                        kind: CardKind::Playlist,
                        id: format!("VL{id}"),
                        title: String::new(),
                        subtitle: String::new(),
                        artwork: None,
                    };
                    let page = catalog.open(&card)?;
                    let name = page.header.as_ref().map(|header| header.title.clone());
                    let mut tracks = page.songs();
                    if let Some(token) = &page.more {
                        tracks.extend(catalog.rest(token));
                    }
                    anyhow::ensure!(!tracks.is_empty(), "la lista está vacía");
                    Ok(Loaded::Playlist(name, tracks))
                }
            }
        });
        cx.spawn(async move |this, cx| {
            let loaded = work.await;
            let _ = this.update(cx, |this, cx| {
                this.link_busy = false;
                match loaded {
                    Ok(Loaded::Song(track)) => {
                        this.close_link_dialog(cx);
                        this.play_all(vec![track], 0, cx);
                    }
                    Ok(Loaded::Playlist(name, tracks)) => {
                        this.close_link_dialog(cx);
                        let name: String = name
                            .filter(|name| !name.trim().is_empty())
                            .unwrap_or_else(|| t("Lista de YouTube").into())
                            .chars()
                            .take(NAME_LIMIT)
                            .collect();
                        let mut seen = std::collections::HashSet::new();
                        let tracks: Vec<Track> = tracks
                            .into_iter()
                            .filter(|track| seen.insert(track.id.clone()))
                            .collect();
                        let count = tracks.len();
                        let id = this.create_playlist();
                        this.edit_playlist(id, cx, |list| {
                            list.name = name;
                            list.tracks = tracks;
                        });
                        this.open(Route::Playlist(id), cx);
                        this.notice(songs(count), cx);
                    }
                    Err(error) => {
                        log::warn!("No se pudo cargar el enlace: {error:#}");
                        this.notice(t("No se pudo cargar el enlace.").into(), cx);
                    }
                }
            });
        })
        .detach();
    }

    pub fn link_dialog(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let busy = self.link_busy;
        let panel = div()
            .id("link-dialog")
            .occlude()
            .flex()
            .flex_col()
            .gap_4()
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
                    .child(crate::profile::heading(t("Cargar un enlace")).flex_1())
                    .child(
                        tinted_button("link-close", Icon::Close, t("Cerrar"), theme::TEXT)
                            .on_click(cx.listener(|this, _, _, cx| this.close_link_dialog(cx))),
                    ),
            )
            .child(div().text_color(theme::color(theme::DIM)).child(t(
                "Pega el enlace de una canción, un vídeo o una lista de YouTube o YouTube Music.",
            )))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .h(px(44.))
                    .px_4()
                    .rounded_full()
                    .border_2()
                    .border_color(theme::color(theme::GLOW))
                    .child(icon(Icon::Link, 18., theme::DIM))
                    .child(div().flex_1().min_w_0().child(self.link_field.clone())),
            )
            .child(div().text_size(px(13.)).text_color(theme::color(theme::DIM)).child(t(
                "Las listas se guardan entre las tuyas; las canciones y los vídeos empiezan a sonar.",
            )))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        text_button("link-cancel", t("Cancelar"))
                            .on_click(cx.listener(|this, _, _, cx| this.close_link_dialog(cx))),
                    )
                    .child(
                        div()
                            .id("link-load")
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
                            .child(if busy { t("Cargando el enlace…") } else { t("Cargar") })
                            .on_click(cx.listener(|this, _, _, cx| this.load_link(cx))),
                    ),
            );
        div()
            .id("link-backdrop")
            .occlude()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::rgba(0x06344766))
            .on_click(cx.listener(|this, _, _, cx| this.close_link_dialog(cx)))
            .child(panel)
    }

    /// El primer toque pide confirmación; el segundo borra.
    fn delete_playlist(&mut self, id: u64, cx: &mut Context<Self>) {
        if !self.confirm_clear {
            self.confirm_clear = true;
            cx.notify();
            return;
        }
        let name = self.library.playlist(id).map(|list| list.name.clone());
        self.cancel_rename();
        self.library.delete_playlist(id);
        self.save_library();
        // Volver atrás no debe llevar a una lista que ya no existe.
        self.history.retain(|route| *route != Route::Playlist(id));
        self.future.retain(|route| *route != Route::Playlist(id));
        self.route = Route::Library;
        self.load(cx);
        self.notice(fill("«{}» borrada", &[&name.unwrap_or_default()]), cx);
    }

    pub fn choose_playlist(
        &mut self,
        tracks: Vec<Track>,
        at: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.adding = Some(Adding { tracks, at });
        cx.notify();
    }

    /// Añade a una lista lo que esperaba, o a una nueva. Una canción suelta
    /// que ya estaba se quita: el menú la muestra marcada.
    fn add_to_playlist(&mut self, id: Option<u64>, cx: &mut Context<Self>) {
        if let Some(Adding { tracks, .. }) = self.adding.take() {
            self.add_tracks(id, &tracks, cx);
        }
    }

    pub fn add_tracks(&mut self, id: Option<u64>, tracks: &[Track], cx: &mut Context<Self>) {
        let id = id.unwrap_or_else(|| self.create_playlist());
        let Some(list) = self.library.playlist_mut(id) else {
            return;
        };
        let text = match (tracks, list.add(tracks)) {
            ([track], 0) => {
                list.remove(&track.id);
                fill("Quitada de «{}»", &[&list.name])
            }
            (_, 0) => fill("Ya estaban en «{}»", &[&list.name]),
            (_, 1) => fill("Añadida a «{}»", &[&list.name]),
            (_, added) => fill("{added} canciones añadidas a «{}»", &[&added, &list.name]),
        };
        self.save_library();
        self.notice(text, cx);
    }

    /// Muestra un aviso que se va solo.
    pub fn notice(&mut self, text: String, cx: &mut Context<Self>) {
        let number = self.toast.as_ref().map_or(0, |(number, _)| number + 1);
        self.toast = Some((number, text));
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TOAST).await;
            this.update(cx, |this, cx| {
                if this.toast.as_ref().is_some_and(|(last, _)| *last == number) {
                    this.toast = None;
                    cx.notify();
                }
            })
        })
        .detach();
    }

    // Vistas

    pub fn toast(&self) -> Option<impl IntoElement + use<>> {
        let (_, text) = self.toast.as_ref()?;
        Some(
            div()
                .absolute()
                .bottom(px(112.))
                .left_0()
                .w_full()
                .flex()
                .justify_center()
                .child(
                    div()
                        .max_w(px(460.))
                        .truncate()
                        .px_5()
                        .py_2()
                        .rounded_full()
                        .bg(theme::color(theme::DEEP))
                        .text_color(theme::color(theme::WHITE))
                        .shadow_lg()
                        .child(text.clone()),
                ),
        )
    }

    /// Menú para elegir lista, junto al botón que lo abrió.
    pub fn playlist_menu(
        &self,
        adding: &Adding,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let row = |id: (&'static str, usize)| {
            div()
                .id(id)
                .flex()
                .flex_none()
                .items_center()
                .gap_3()
                .p(px(6.))
                .rounded(px(10.))
                .cursor_pointer()
                .lit(|el, amount| el.bg(theme::tint(theme::MIST, amount)))
        };
        let lists: Vec<AnyElement> = self
            .library
            .playlists
            .iter()
            .map(|list| {
                let id = list.id;
                let there = adding.tracks.iter().all(|track| list.contains(&track.id));
                row(("add-to", id as usize))
                    .child(cover(list, 34., 8.))
                    .child(div().flex_1().min_w_0().truncate().child(list.name.clone()))
                    .when(there, |row| row.child(icon(Icon::Check, 18., theme::DEEP)))
                    .on_click(cx.listener(move |this, _, _, cx| this.add_to_playlist(Some(id), cx)))
                    .into_any_element()
            })
            .collect();
        let create = row(("add-new", 0))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(34.))
                    .rounded(px(8.))
                    .bg(theme::color(theme::MIST))
                    .child(icon(Icon::Plus, 18., theme::DEEP)),
            )
            .child(t("Lista nueva"))
            .on_click(cx.listener(|this, _, _, cx| this.add_to_playlist(None, cx)));
        let menu = div()
            .occlude()
            .w(px(270.))
            .p_2()
            .rounded(px(16.))
            .bg(theme::color(theme::PANEL))
            .border_2()
            .border_color(theme::color(theme::GLOW))
            .shadow_lg()
            .child(
                div()
                    .px_2()
                    .pb_1()
                    .text_size(px(13.))
                    .text_color(theme::color(theme::DIM))
                    .child(t("Añadir a una lista")),
            )
            .child(create)
            .when(!lists.is_empty(), |menu| {
                menu.child(
                    div()
                        .id("add-lists")
                        .flex()
                        .flex_col()
                        .max_h(px(280.))
                        .overflow_y_scroll()
                        .children(lists),
                )
            });
        div()
            .id("add-backdrop")
            .occlude()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .on_click(cx.listener(|this, _, _, cx| {
                this.adding = None;
                cx.notify();
            }))
            .child(
                anchored()
                    .position(adding.at)
                    .snap_to_window_with_margin(px(12.))
                    .child(menu),
            )
    }

    pub fn add_button(
        &self,
        id: &'static str,
        track: &Track,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let track = track.clone();
        crate::widgets::icon_button(id, Icon::Plus, t("Añadir a una lista")).on_click(cx.listener(
            move |this, event: &ClickEvent, _, cx| {
                this.choose_playlist(vec![track.clone()], event.position(), cx);
            },
        ))
    }

    /// Tus listas como tarjetas, para la página de la biblioteca.
    pub fn playlist_cards(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_wrap()
            .gap_2()
            .children(self.library.playlists.iter().map(|list| {
                let id = list.id;
                div()
                    .id(("playlist-card", id as usize))
                    .on_mouse_down(
                        MouseButton::Right,
                        self.on_context(Target::Playlist(id), cx),
                    )
                    .flex()
                    .flex_col()
                    .gap_2()
                    .w(px(172.))
                    .p(px(10.))
                    .rounded(px(16.))
                    .cursor_pointer()
                    .lit(|el, amount| el.bg(theme::veil_at(amount)))
                    .child(cover(list, 152., 12.))
                    .child(
                        div()
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(list.name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(theme::color(theme::DIM))
                                    .child(songs(list.tracks.len())),
                            ),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.open(Route::Playlist(id), cx)))
            }))
    }

    pub fn playlist_page(&self, id: u64, cx: &mut Context<Self>) -> Div {
        let Some(list) = self.library.playlist(id) else {
            return div().child(t("Esta lista ya no existe."));
        };
        let mut summary = songs(list.tracks.len());
        let seconds: Option<u32> = list.tracks.iter().map(|track| track.seconds).sum();
        // Solo si se conocen todas las duraciones el total es cierto.
        if let Some(seconds) = seconds.filter(|seconds| *seconds > 0) {
            summary += &format!(", {}", clock(seconds));
        }
        let title = self
            .hero_title()
            .id("playlist-name")
            .line_clamp(2)
            .cursor_pointer()
            .tooltip(crate::widgets::tooltip(t("Editar lista")))
            .child(list.name.clone())
            .on_click(cx.listener(move |this, _, window, cx| this.begin_rename(id, window, cx)));
        let delete = text_button(
            "delete-playlist",
            if self.confirm_clear {
                t("Pulsa otra vez para borrarla")
            } else {
                t("Borrar lista")
            },
        )
        .on_click(cx.listener(move |this, _, _, cx| this.delete_playlist(id, cx)));
        let page = div().flex().flex_col().gap_5().child(hero(
            SEA,
            div()
                .id("playlist-cover")
                .group("playlist-cover")
                .relative()
                .flex_none()
                .cursor_pointer()
                .tooltip(crate::widgets::tooltip(t("Editar lista")))
                .child(cover(list, 160., 16.))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(16.))
                        .bg(gpui::rgba(0x00000066))
                        .invisible()
                        .group_hover("playlist-cover", |s| s.visible())
                        .child(icon(Icon::Pencil, 44., theme::WHITE)),
                )
                .on_click(
                    cx.listener(move |this, _, window, cx| this.begin_rename(id, window, cx)),
                ),
            title,
            summary,
        ));
        if list.tracks.is_empty() {
            return page
                .child(div().text_color(theme::color(theme::DIM)).child(t(
                    "Todavía está vacía. Busca una canción y pulsa su botón +.",
                )))
                .child(
                    div()
                        .flex()
                        .gap_3()
                        .child(text_button("find-songs", t("Buscar canciones")).on_click(
                            cx.listener(|this, _, window, cx| this.focus_search(window, cx)),
                        ))
                        .child(delete),
                );
        }
        page.child(
            self.play_buttons(&list.tracks, cx)
                .child(div().flex_1())
                .child(delete),
        )
        .child(
            div()
                .child(self.track_heading(3.))
                .child(self.playlist_rows(list, cx)),
        )
    }

    fn playlist_rows(&self, list: &Playlist, cx: &mut Context<Self>) -> Div {
        let id = list.id;
        div()
            .flex()
            .flex_col()
            .children(list.tracks.iter().enumerate().map(|(index, track)| {
                let target = track.id.clone();
                let moved = Moved {
                    id: track.id.clone(),
                    title: track.title.clone(),
                };
                self.track_row("own", index + 1, track, Some(id), cx)
                    .id(SharedString::from(format!("own-track-{}", track.id)))
                    .lit_and(
                        |row, amount| row.bg(theme::veil_at(amount)),
                        self.on_aim(track, cx),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(list) = this.library.playlist(id) {
                            this.play_here(list.tracks.clone(), index, cx);
                        }
                    }))
                    // Arrastrar una fila sobre otra la cambia de sitio.
                    .on_drag(moved, |moved, _, _, cx: &mut App| {
                        cx.new(|_| MovedLabel(moved.title.clone().into()))
                    })
                    .drag_over::<Moved>(|style, _, _, _| style.bg(theme::color(theme::MIST)))
                    .on_drop(cx.listener(move |this, moved: &Moved, _, cx| {
                        this.edit_playlist(id, cx, |list| list.move_to(&moved.id, &target));
                    }))
            }))
    }
}
