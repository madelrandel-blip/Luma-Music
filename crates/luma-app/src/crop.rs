//! Recorte de imágenes antes de usarlas en el perfil: se arrastra para
//! encuadrar, se acerca con el deslizador o la rueda y se puede girar.

use crate::{
    assets::Icon,
    hover::Lit,
    luma::{Luma, Slider},
    profile::{COVER_ASPECT, heading},
    theme::{self, px},
    widgets::{gradient, icon, slider, text_button, tinted_button},
};
use gpui::{
    Context, Div, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent, ObjectFit, Pixels,
    Point, ScrollEvent, Stateful, div, hsla, img, prelude::*, rgba,
};
use image::{DynamicImage, codecs::jpeg::JpegEncoder, imageops::FilterType};
use luma_core::i18n::t;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

/// Hueco donde se ve la imagen.
const AREA: (f32, f32) = (480., 300.);
/// Lo que más se puede acercar, en veces.
const CLOSEST: f32 = 4.;

#[derive(Clone, Copy, PartialEq)]
pub enum Shape {
    /// Foto del perfil: un círculo.
    Round,
    /// Portada: una franja ancha.
    Wide,
    /// Portada de una lista: un cuadrado.
    Square,
}

impl Shape {
    /// Tamaño del marco dentro del hueco.
    fn frame(self) -> (f32, f32) {
        match self {
            Shape::Round => (240., 240.),
            Shape::Wide => (440., 440. / COVER_ASPECT),
            Shape::Square => (260., 260.),
        }
    }

    /// Tamaño del archivo que se guarda.
    fn output(self) -> (u32, u32) {
        match self {
            Shape::Round => (512, 512),
            Shape::Wide => (1700, 500),
            Shape::Square => (640, 640),
        }
    }

    fn prefix(self) -> &'static str {
        match self {
            Shape::Round => "perfil",
            Shape::Wide => "portada",
            Shape::Square => t("lista"),
        }
    }
}

type Then = Box<dyn FnOnce(&mut Luma, PathBuf, &mut Context<Luma>)>;

pub struct Crop {
    shape: Shape,
    original: Arc<DynamicImage>,
    /// La imagen girada, la que se recorta.
    image: Arc<DynamicImage>,
    /// El archivo que se muestra: el elegido o una copia girada.
    shown: PathBuf,
    source: PathBuf,
    turns: u8,
    /// 0 sin acercar, 1 lo más cerca.
    pub zoom: f32,
    /// Centro del marco dentro de la imagen, de 0 a 1.
    center: (f32, f32),
    /// Dónde empezó a arrastrarse y dónde estaba el centro entonces.
    pan: Option<(Point<Pixels>, (f32, f32))>,
    /// Hubo arrastre: el clic que lo acaba no cierra nada.
    dragged: bool,
    busy: bool,
    then: Option<Then>,
}

impl Crop {
    fn size(&self) -> (f32, f32) {
        (self.image.width() as f32, self.image.height() as f32)
    }

    /// Píxeles de pantalla por píxel de la imagen.
    fn scale(&self) -> f32 {
        let ((w, h), (fw, fh)) = (self.size(), self.shape.frame());
        (fw / w).max(fh / h) * (1. + self.zoom * (CLOSEST - 1.))
    }

    /// El marco no puede salirse de la imagen.
    fn settle(&mut self) {
        let ((w, h), (fw, fh), scale) = (self.size(), self.shape.frame(), self.scale());
        let half = (fw / (w * scale) / 2., fh / (h * scale) / 2.);
        // Si el marco cubre la imagen justo, el redondeo puede cruzar los límites.
        let keep = |value: f32, half: f32| {
            if half >= 0.5 {
                0.5
            } else {
                value.max(half).min(1. - half)
            }
        };
        self.center = (keep(self.center.0, half.0), keep(self.center.1, half.1));
    }
}

impl Luma {
    /// Pide una imagen, deja encuadrarla y pasa el recorte a `then`.
    pub fn pick_image(
        &mut self,
        shape: Shape,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, PathBuf, &mut Context<Self>) + 'static,
    ) {
        let chosen = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t("Elegir imagen").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else {
                return;
            };
            let Some(source) = paths.into_iter().next() else {
                return;
            };
            let path = source.clone();
            let opened = cx
                .background_executor()
                .spawn(async move { image::open(&path) })
                .await;
            let _ = this.update(cx, |this, cx| match opened {
                Ok(image) => {
                    let image = Arc::new(image);
                    let mut crop = Crop {
                        shape,
                        original: image.clone(),
                        image,
                        shown: source.clone(),
                        source,
                        turns: 0,
                        zoom: 0.,
                        center: (0.5, 0.5),
                        pan: None,
                        dragged: false,
                        busy: false,
                        then: Some(Box::new(then)),
                    };
                    crop.settle();
                    this.crop = Some(crop);
                    cx.notify();
                }
                Err(error) => {
                    log::error!("No se pudo abrir la imagen: {error}");
                    this.notice(t("Esa imagen no se puede abrir.").into(), cx);
                }
            });
        })
        .detach();
    }

    pub fn close_crop(&mut self, cx: &mut Context<Self>) {
        if let Some(crop) = self.crop.take() {
            self.forget_turned(&crop);
        }
        cx.notify();
    }

    /// La copia girada se hizo solo para verla.
    fn forget_turned(&self, crop: &Crop) {
        if crop.shown != crop.source {
            let _ = fs::remove_file(&crop.shown);
        }
    }

    pub fn set_crop_zoom(&mut self, zoom: f32, cx: &mut Context<Self>) {
        if let Some(crop) = &mut self.crop {
            crop.zoom = zoom.clamp(0., 1.);
            crop.settle();
            cx.notify();
        }
    }

    /// Mientras se arrastra la imagen, el marco recorre otra parte.
    pub fn pan_crop(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(crop) = &mut self.crop else { return };
        let Some((from, center)) = crop.pan else {
            return;
        };
        let ((w, h), scale) = (crop.size(), crop.scale());
        let moved = ((at.x - from.x) / px(1.), (at.y - from.y) / px(1.));
        crop.center = (
            center.0 - moved.0 / (w * scale),
            center.1 - moved.1 / (h * scale),
        );
        crop.dragged = true;
        crop.settle();
        cx.notify();
    }

    pub fn end_pan(&mut self) {
        if let Some(crop) = &mut self.crop {
            crop.pan = None;
        }
    }

    fn turn_crop(&mut self, cx: &mut Context<Self>) {
        let Some(crop) = &mut self.crop else { return };
        if crop.busy {
            return;
        }
        crop.busy = true;
        let image = crop.image.clone();
        let folder = self.paths.cache.clone();
        let work = cx.background_executor().spawn(async move {
            let turned = image.rotate90();
            let file = folder.join(format!("girada-{}.png", stamp()));
            fs::create_dir_all(&folder)?;
            turned.save(&file)?;
            anyhow::Ok((turned, file))
        });
        cx.spawn(async move |this, cx| {
            let turned = work.await;
            let _ = this.update(cx, |this, cx| {
                let Some(mut crop) = this.crop.take() else {
                    return;
                };
                crop.busy = false;
                match turned {
                    Ok((image, file)) => {
                        this.forget_turned(&crop);
                        crop.image = Arc::new(image);
                        crop.shown = file;
                        crop.turns = (crop.turns + 1) % 4;
                        crop.center = (1. - crop.center.1, crop.center.0);
                        crop.settle();
                    }
                    Err(error) => log::error!("No se pudo girar la imagen: {error:#}"),
                }
                this.crop = Some(crop);
                cx.notify();
            });
        })
        .detach();
    }

    fn reset_crop(&mut self, cx: &mut Context<Self>) {
        let Some(mut crop) = self.crop.take() else {
            return;
        };
        self.forget_turned(&crop);
        crop.image = crop.original.clone();
        crop.shown = crop.source.clone();
        crop.turns = 0;
        crop.zoom = 0.;
        crop.center = (0.5, 0.5);
        crop.settle();
        self.crop = Some(crop);
        cx.notify();
    }

    /// Recorta, guarda el resultado en los datos de Luma y se lo pasa a quien lo pidió.
    fn apply_crop(&mut self, cx: &mut Context<Self>) {
        let Some(crop) = &mut self.crop else { return };
        if crop.busy {
            return;
        }
        crop.busy = true;
        let ((w, h), (fw, fh), scale) = (crop.size(), crop.shape.frame(), crop.scale());
        let (cw, ch) = (fw / scale, fh / scale);
        let x = (crop.center.0 * w - cw / 2.).max(0.);
        let y = (crop.center.1 * h - ch / 2.).max(0.);
        let (image, shape) = (crop.image.clone(), crop.shape);
        let folder = self.paths.data.clone();
        let work = cx.background_executor().spawn(async move {
            let cut = image.crop_imm(x as u32, y as u32, cw.round() as u32, ch.round() as u32);
            let (ow, oh) = shape.output();
            let done = cut.resize_exact(ow, oh, FilterType::Lanczos3);
            fs::create_dir_all(&folder)?;
            let file = folder.join(format!("{}-{}.jpg", shape.prefix(), stamp()));
            save_jpeg(&done, &file)?;
            anyhow::Ok(file)
        });
        cx.spawn(async move |this, cx| {
            let saved = work.await;
            let _ = this.update(cx, |this, cx| {
                let Some(mut crop) = this.crop.take() else {
                    return;
                };
                this.forget_turned(&crop);
                match (saved, crop.then.take()) {
                    (Ok(file), Some(then)) => then(this, file, cx),
                    (Err(error), _) => {
                        log::error!("No se pudo guardar el recorte: {error:#}");
                        this.notice(t("No se pudo guardar la imagen.").into(), cx);
                    }
                    _ => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    // Vista

    pub fn crop_view(&self, crop: &Crop, cx: &mut Context<Self>) -> Stateful<Div> {
        let ((w, h), (fw, fh), scale) = (crop.size(), crop.shape.frame(), crop.scale());
        let (dw, dh) = (w * scale, h * scale);
        let left = AREA.0 / 2. - crop.center.0 * dw;
        let top = AREA.1 / 2. - crop.center.1 * dh;
        let round = crop.shape == Shape::Round;
        // Un borde enorme alrededor del marco oscurece lo que se queda fuera.
        const DIM: f32 = 420.;
        let corner = if round { fw / 2. } else { 4. };
        let area = div()
            .id("crop-area")
            .relative()
            .flex_none()
            .w(px(AREA.0))
            .h(px(AREA.1))
            .overflow_hidden()
            .rounded(px(12.))
            .bg(theme::color(0x1c2b33))
            .cursor_grab()
            .child(
                img(crop.shown.clone())
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .w(px(dw))
                    .h(px(dh))
                    .object_fit(ObjectFit::Fill),
            )
            .child(
                div()
                    .absolute()
                    .left(px((AREA.0 - fw) / 2. - DIM))
                    .top(px((AREA.1 - fh) / 2. - DIM))
                    .w(px(fw + DIM * 2.))
                    .h(px(fh + DIM * 2.))
                    .rounded(px(corner + DIM))
                    .border(px(DIM))
                    .border_color(hsla(0., 0., 0., 0.6)),
            )
            .child(
                div()
                    .absolute()
                    .left(px((AREA.0 - fw) / 2.))
                    .top(px((AREA.1 - fh) / 2.))
                    .w(px(fw))
                    .h(px(fh))
                    .rounded(px(corner))
                    .border(px(3.))
                    .border_color(theme::color(theme::WHITE)),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    if let Some(crop) = &mut this.crop {
                        crop.pan = Some((event.position, crop.center));
                        crop.dragged = false;
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                this.pan_crop(event.position, cx);
                // El tirador del deslizador también se arrastra por encima del diálogo.
                this.drag_to(event.position, cx);
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.end_pan();
                    this.end_drag(cx);
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.end_pan();
                    this.end_drag(cx);
                }),
            )
            .on_scroll(cx.listener(|this, event: &ScrollEvent, window, cx| {
                let delta = event.delta.pixel_delta(window.line_height()).y / px(1.);
                let zoom = this.crop.as_ref().map_or(0., |crop| crop.zoom);
                this.set_crop_zoom(zoom + delta / 600., cx);
            }));
        let zoom_row = div()
            .flex()
            .items_center()
            .gap_3()
            .child(div().flex_1())
            .child(icon(Icon::Picture, 16., theme::DIM))
            .child(div().w(px(200.)).child(
                slider("crop-zoom", &self.crop_zoom, crop.zoom, theme::GLOW).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseDownEvent, _, cx| {
                        this.begin_drag(Slider::CropZoom, event.position, cx);
                    }),
                ),
            ))
            .child(icon(Icon::Picture, 24., theme::DIM))
            .child(div().flex_1())
            .child(
                tinted_button("crop-turn", Icon::Turn, t("Girar"), theme::TEXT)
                    .on_click(cx.listener(|this, _, _, cx| this.turn_crop(cx))),
            );
        let panel = div()
            .id("crop-panel")
            .occlude()
            .flex()
            .flex_col()
            .gap_5()
            .p_6()
            .rounded(px(20.))
            .bg(theme::color(theme::PANEL))
            .border_2()
            .border_color(theme::color(theme::GLOW))
            .shadow_lg()
            .on_click(|_, _, cx| cx.stop_propagation())
            // El ratón puede salirse del hueco mientras se arrastra.
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                this.pan_crop(event.position, cx);
                // El tirador del deslizador también se arrastra por encima del diálogo.
                this.drag_to(event.position, cx);
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .child(heading(t("Editar imagen")).flex_1())
                    .child(
                        tinted_button("crop-close", Icon::Close, t("Cerrar"), theme::TEXT)
                            .on_click(cx.listener(|this, _, _, cx| this.close_crop(cx))),
                    ),
            )
            .child(area)
            .child(zoom_row)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .id("crop-reset")
                            .flex_1()
                            .cursor_pointer()
                            .text_color(theme::color(theme::DEEP))
                            .hover(|style| style.underline())
                            .child(t("Reiniciar"))
                            .on_click(cx.listener(|this, _, _, cx| this.reset_crop(cx))),
                    )
                    .child(
                        text_button("crop-cancel", t("Cancelar"))
                            .on_click(cx.listener(|this, _, _, cx| this.close_crop(cx))),
                    )
                    .child(
                        div()
                            .id("crop-apply")
                            .flex()
                            .items_center()
                            .h(px(36.))
                            .px_5()
                            .rounded_full()
                            .cursor_pointer()
                            .bg(gradient(0x5cc6ea, 0x1597c9))
                            .text_color(theme::color(theme::WHITE))
                            .font_weight(FontWeight::BOLD)
                            .when(crop.busy, |button| button.opacity(0.6))
                            .lit(|el, amount| el.shadow(crate::widgets::glow_at(amount)))
                            .child(t("Aplicar"))
                            .on_click(cx.listener(|this, _, _, cx| this.apply_crop(cx))),
                    ),
            );
        div()
            .id("crop-backdrop")
            .occlude()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x06344788))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                this.pan_crop(event.position, cx);
                // El tirador del deslizador también se arrastra por encima del diálogo.
                this.drag_to(event.position, cx);
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.end_pan();
                    this.end_drag(cx);
                }),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                // Soltar tras arrastrar fuera del hueco no es cerrar.
                match &mut this.crop {
                    Some(crop) if crop.dragged => crop.dragged = false,
                    _ => this.close_crop(cx),
                }
            }))
            .child(panel)
    }
}

fn stamp() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

fn save_jpeg(image: &DynamicImage, file: &Path) -> anyhow::Result<()> {
    let out = fs::File::create(file)?;
    let mut encoder = JpegEncoder::new_with_quality(std::io::BufWriter::new(out), 92);
    encoder.encode_image(&image.to_rgb8())?;
    Ok(())
}
