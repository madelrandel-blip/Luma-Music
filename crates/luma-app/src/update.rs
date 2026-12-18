//! Actualizaciones: al abrir Luma se mira si en GitHub hay una versión más
//! nueva y, si la hay, se ofrece instalarla. Instalar descarga el archivo de la
//! versión, pone el nuevo ejecutable en el sitio del actual y reinicia.

use crate::{
    hover::Lit,
    luma::Luma,
    theme::{self, px},
    widgets::text_button,
};
use anyhow::{Context as _, Result, bail};
use gpui::{Context, FontWeight, IntoElement, ParentElement, Styled, div, prelude::*};
use luma_core::i18n::{fill, t};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    time::Duration,
};

const LATEST: &str = "https://api.github.com/repos/madelrandel-blip/Luma-Music/releases/latest";
const PAGE: &str = "https://github.com/madelrandel-blip/Luma-Music/releases/latest";
/// Sin prisa: que la comprobación no compita con lo que se ve al abrir.
const DELAY: Duration = Duration::from_secs(4);

/// Una versión publicada más nueva que la instalada.
#[derive(Clone)]
pub struct Release {
    pub version: String,
    pub notes: String,
    /// El archivo para este sistema; sin él solo se puede abrir la página.
    download: Option<String>,
}

pub enum Step {
    Offer,
    /// Cuánto se ha descargado, en milésimas.
    Downloading(Arc<AtomicU32>),
    Failed(String),
}

pub struct Update {
    pub release: Release,
    pub step: Step,
}

/// La versión que se está ejecutando. `LUMA_VERSION` la finge, para probar.
fn current() -> String {
    std::env::var("LUMA_VERSION").unwrap_or_else(|_| env!("CARGO_PKG_VERSION").into())
}

/// "v1.2.10" → [1, 2, 10]. Lo que no es número se ignora.
fn parts(version: &str) -> Vec<u64> {
    version
        .trim_start_matches(['v', 'V'])
        .split(['.', '-'])
        .map_while(|part| part.parse().ok())
        .collect()
}

fn newer(candidate: &str, installed: &str) -> bool {
    parts(candidate) > parts(installed)
}

/// El archivo de la versión que sirve en este sistema.
fn asset_name() -> Option<&'static str> {
    if cfg!(windows) {
        Some("Luma-Music-Windows.zip")
    } else if cfg!(target_os = "linux") && std::env::var_os("APPIMAGE").is_some() {
        Some("Luma-Music-x86_64.AppImage")
    } else {
        None
    }
}

fn check() -> Result<Option<Release>> {
    let response: serde_json::Value = luma_core::catalog::agent()
        .get(LATEST)
        .header("Accept", "application/vnd.github+json")
        .call()?
        .body_mut()
        .read_json()?;
    let tag = response["tag_name"].as_str().unwrap_or_default();
    if !newer(tag, &current()) {
        return Ok(None);
    }
    let download = asset_name().and_then(|wanted| {
        response["assets"].as_array()?.iter().find_map(|asset| {
            (asset["name"].as_str()? == wanted)
                .then(|| asset["browser_download_url"].as_str().map(str::to_owned))?
        })
    });
    let notes = response["body"].as_str().unwrap_or_default();
    Ok(Some(Release {
        version: tag.trim_start_matches('v').into(),
        notes: readable(notes),
        download,
    }))
}

/// Las notas de la versión sin las marcas de Markdown ni el enlace que GitHub
/// añade solo, que no dicen nada a quien usa Luma.
fn readable(notes: &str) -> String {
    notes
        .lines()
        .map(|line| line.replace("**", "").trim().to_owned())
        .filter(|line| !line.is_empty() && !line.contains("Full Changelog"))
        .take(8)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Baja el archivo a una carpeta temporal avisando del progreso.
fn download(url: &str, progress: &AtomicU32) -> Result<Vec<u8>> {
    let response = luma_core::catalog::agent().get(url).call()?;
    let total: u64 = response
        .headers()
        .get("content-length")
        .and_then(|value| value.to_str().ok()?.parse().ok())
        .unwrap_or(0);
    let mut reader = response.into_body().into_reader();
    let mut data = Vec::with_capacity(total as usize);
    let mut chunk = [0u8; 64 * 1024];
    loop {
        let read = reader.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        data.extend_from_slice(&chunk[..read]);
        if let Some(done) = (data.len() as u64 * 1000).checked_div(total) {
            progress.store(done.min(1000) as u32, Ordering::Relaxed);
        }
    }
    if total > 0 && (data.len() as u64) < total {
        bail!("la descarga quedó a medias");
    }
    Ok(data)
}

/// El ejecutable nuevo, sacado del archivo descargado.
fn program(data: Vec<u8>) -> Result<Vec<u8>> {
    if !cfg!(windows) {
        return Ok(data);
    }
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(data))?;
    let index = (0..archive.len())
        .find(|&index| {
            archive
                .by_index(index)
                .is_ok_and(|file| file.name().ends_with(".exe"))
        })
        .context("el archivo no trae el programa")?;
    let mut program = Vec::new();
    archive.by_index(index)?.read_to_end(&mut program)?;
    Ok(program)
}

/// Dónde está el programa que hay que reemplazar.
fn installed() -> Result<PathBuf> {
    // Un AppImage se ejecuta desde una copia montada: el de verdad es este.
    if let Some(image) = std::env::var_os("APPIMAGE") {
        return Ok(image.into());
    }
    Ok(std::env::current_exe()?)
}

fn old_copy(path: &Path) -> PathBuf {
    path.with_extension("old")
}

/// Pone el nuevo en su sitio. Un programa en marcha no se puede borrar en
/// Windows, pero sí cambiarle el nombre: el viejo se aparta y se borra al
/// abrir la próxima vez.
fn replace(program: &[u8]) -> Result<()> {
    let path = installed()?;
    let fresh = path.with_extension("new");
    fs::write(&fresh, program).context("no se pudo guardar la versión nueva")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&fresh, fs::Permissions::from_mode(0o755))?;
    }
    let old = old_copy(&path);
    let _ = fs::remove_file(&old);
    fs::rename(&path, &old).context("no se pudo apartar la versión actual")?;
    if let Err(error) = fs::rename(&fresh, &path) {
        // Que nunca se quede sin programa.
        let _ = fs::rename(&old, &path);
        return Err(error).context("no se pudo instalar la versión nueva");
    }
    Ok(())
}

fn install(url: &str, progress: &AtomicU32) -> Result<()> {
    let data = download(url, progress)?;
    replace(&program(data)?)
}

/// Lo que dejó la actualización anterior.
pub fn tidy() {
    if let Ok(path) = installed() {
        let _ = fs::remove_file(old_copy(&path));
        let _ = fs::remove_file(path.with_extension("new"));
    }
}

impl Luma {
    pub fn check_for_update(&mut self, cx: &mut Context<Self>) {
        let work = cx.background_executor().spawn(async move {
            std::thread::sleep(DELAY);
            check()
        });
        cx.spawn(async move |this, cx| {
            let found = work.await;
            this.update(cx, |this, cx| match found {
                Ok(Some(release)) => {
                    this.update = Some(Update {
                        release,
                        step: Step::Offer,
                    });
                    cx.notify();
                }
                Ok(None) => {}
                Err(error) => log::info!("No se pudo buscar una versión nueva: {error:#}"),
            })
        })
        .detach();
    }

    fn later(&mut self, cx: &mut Context<Self>) {
        self.update = None;
        cx.notify();
    }

    fn start_update(&mut self, cx: &mut Context<Self>) {
        let Some(update) = &mut self.update else {
            return;
        };
        let Some(url) = update.release.download.clone() else {
            cx.open_url(PAGE);
            return self.later(cx);
        };
        let progress = Arc::new(AtomicU32::new(0));
        update.step = Step::Downloading(progress.clone());
        let work = cx
            .background_executor()
            .spawn(async move { install(&url, &progress) });
        // Mientras baja, se redibuja de vez en cuando para mover la barra.
        cx.spawn(async move |this, cx| {
            let mut work = std::pin::pin!(work);
            let result = loop {
                let tick = cx.background_executor().timer(Duration::from_millis(200));
                match futures::future::select(work, tick).await {
                    futures::future::Either::Left((result, _)) => break result,
                    futures::future::Either::Right((_, pending)) => work = pending,
                }
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    return;
                }
            };
            let _ = this.update(cx, |this, cx| match result {
                Ok(()) => cx.restart(),
                Err(error) => {
                    log::warn!("No se pudo actualizar: {error:#}");
                    if let Some(update) = &mut this.update {
                        update.step = Step::Failed(format!("{error:#}"));
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Aviso de versión nueva.
    pub fn update_dialog(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let update = self
            .update
            .as_ref()
            .expect("solo se dibuja con una versión nueva");
        let busy = matches!(update.step, Step::Downloading(_));
        let mut panel = div()
            .id("update-dialog")
            .occlude()
            .flex()
            .flex_col()
            .gap_4()
            .w(px(500.))
            .p_6()
            .rounded(px(20.))
            .bg(theme::color(theme::PANEL))
            .border_2()
            .border_color(theme::color(theme::GLOW))
            .shadow(crate::widgets::glow())
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(crate::profile::heading(t("Hay una versión nueva de Luma")))
            .child(div().text_color(theme::color(theme::DIM)).child(fill(
                t("Luma {new} está lista. Tienes la {current}."),
                &[&update.release.version, &current()],
            )));
        if !update.release.notes.trim().is_empty() {
            panel = panel.child(
                div()
                    .max_h(px(160.))
                    .overflow_hidden()
                    .p_3()
                    .rounded(px(12.))
                    .bg(theme::color(theme::RAISED))
                    .text_size(px(13.))
                    .children(update.release.notes.lines().map(|line| {
                        div().child(line.trim_start_matches(['#', '*', '-', ' ']).to_owned())
                    })),
            );
        }
        panel = match &update.step {
            Step::Offer => panel,
            Step::Downloading(progress) => {
                let done = progress.load(Ordering::Relaxed) as f32 / 1000.;
                panel.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(div().text_size(px(13.)).child(fill(
                            t("Descargando… {percent} %"),
                            &[&((done * 100.) as u32)],
                        )))
                        .child(
                            div()
                                .h(px(6.))
                                .rounded_full()
                                .bg(theme::color(theme::RAISED))
                                .child(
                                    div()
                                        .h_full()
                                        .w(gpui::relative(done))
                                        .rounded_full()
                                        .bg(theme::color(theme::GLOW)),
                                ),
                        ),
                )
            }
            Step::Failed(error) => panel.child(
                div()
                    .text_size(px(13.))
                    .text_color(theme::color(theme::ALERT))
                    .child(fill(t("No se pudo actualizar: {error}"), &[error])),
            ),
        };
        let action = match update.step {
            Step::Failed(_) => t("Reintentar"),
            _ => t("Actualizar"),
        };
        panel = panel.child(div().flex().justify_end().gap_2().when(!busy, |row| {
            row.child(
                text_button("update-later", t("Más tarde"))
                    .on_click(cx.listener(|this, _, _, cx| this.later(cx))),
            )
            .child(
                div()
                    .id("update-now")
                    .flex()
                    .items_center()
                    .h(px(36.))
                    .px_5()
                    .rounded_full()
                    .cursor_pointer()
                    .bg(theme::color(theme::GLOW))
                    .text_color(theme::color(theme::WHITE))
                    .font_weight(FontWeight::BOLD)
                    .lit(|el, amount| el.shadow(crate::widgets::glow_at(amount)))
                    .child(action)
                    .on_click(cx.listener(|this, _, _, cx| this.start_update(cx))),
            )
        }));
        div()
            .id("update-backdrop")
            .occlude()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::rgba(0x06344766))
            .child(panel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions_by_number() {
        assert!(newer("v0.2.0", "0.1.9"));
        assert!(newer("v0.1.10", "0.1.9"));
        assert!(newer("1.0.0", "0.9.9"));
        assert!(!newer("v0.1.0", "0.1.0"));
        assert!(!newer("v0.0.9", "0.1.0"));
        assert!(!newer("", "0.1.0"));
    }
}
