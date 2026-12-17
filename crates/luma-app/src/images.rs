//! Descarga de carátulas para GPUI, con caché en disco.

use futures::{FutureExt, channel::oneshot, future::BoxFuture};
use gpui::http_client::{AsyncBody, HttpClient, Request, Response, Url, http::HeaderValue};
use luma_core::local;
use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::Read,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
        mpsc::{Sender, channel},
    },
    thread,
};

const WORKERS: usize = 6;
const MAX_IMAGE: u64 = 8 << 20;
/// Marca al final de la dirección con el tamaño que se mostrará; no sale a la red.
const SIZE: &str = "luma-size=";

struct Job {
    url: String,
    reply: oneshot::Sender<anyhow::Result<Vec<u8>>>,
}

pub struct ImageClient {
    jobs: Mutex<Sender<Job>>,
}

impl ImageClient {
    pub fn new(folder: PathBuf, covers: PathBuf) -> Arc<Self> {
        let (jobs, inbox) = channel::<Job>();
        let inbox = Arc::new(Mutex::new(inbox));
        let http = luma_core::catalog::agent();
        for _ in 0..WORKERS {
            let (inbox, http, folder) = (inbox.clone(), http.clone(), folder.clone());
            let covers = covers.clone();
            thread::spawn(move || {
                loop {
                    let Ok(job) = inbox.lock().unwrap().recv() else {
                        return;
                    };
                    // Nadie espera ya esta imagen: se cambió de página.
                    if !job.reply.is_canceled() {
                        let (url, size) = split_size(&job.url);
                        let answer = match local::cover_file(url, &covers) {
                            // Las carátulas de canciones del equipo no salen a internet.
                            Some(file) => fs::read(file)
                                .map(|bytes| {
                                    size.and_then(|size| shrink(&bytes, size)).unwrap_or(bytes)
                                })
                                .map_err(Into::into),
                            None => fetch(&http, &folder, &job.url, url, size),
                        };
                        let _ = job.reply.send(answer);
                    }
                }
            });
        }
        Arc::new(Self {
            jobs: Mutex::new(jobs),
        })
    }
}

impl HttpClient for ImageClient {
    fn user_agent(&self) -> Option<&HeaderValue> {
        None
    }

    fn proxy(&self) -> Option<&Url> {
        None
    }

    fn send(
        &self,
        request: Request<AsyncBody>,
    ) -> BoxFuture<'static, anyhow::Result<Response<AsyncBody>>> {
        let (reply, result) = oneshot::channel();
        let url = request.uri().to_string();
        let _ = self.jobs.lock().unwrap().send(Job { url, reply });
        async move { Ok(Response::new(AsyncBody::from(result.await??))) }.boxed()
    }
}

/// La dirección y, si se pidió, el tamaño en que se va a mostrar.
fn split_size(url: &str) -> (&str, Option<(u32, u32)>) {
    let Some((base, size)) = url.rsplit_once(SIZE) else {
        return (url, None);
    };
    let base = base.strip_suffix(['?', '&']).unwrap_or(base);
    let size = size
        .split_once('x')
        .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
    (base, size)
}

/// Encoge una imagen mucho más grande de lo que se muestra. Decodificada,
/// una carátula de 1200 px ocupa casi 6 MB; a 400 px, menos de 1.
fn shrink(bytes: &[u8], (width, height): (u32, u32)) -> Option<Vec<u8>> {
    let picture = image::load_from_memory(bytes).ok()?;
    let (w, h) = (picture.width(), picture.height());
    let scale = (width as f32 / w as f32).max(height as f32 / h as f32);
    if scale > 0.8 {
        return None;
    }
    let (w, h) = (
        (w as f32 * scale).round() as u32,
        (h as f32 * scale).round() as u32,
    );
    let small = picture.resize_exact(w.max(1), h.max(1), image::imageops::FilterType::Triangle);
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(small.to_rgb8())
        .write_to(&mut out, image::ImageFormat::Jpeg)
        .ok()?;
    Some(out.into_inner())
}

fn fetch(
    http: &ureq::Agent,
    folder: &Path,
    key: &str,
    url: &str,
    size: Option<(u32, u32)>,
) -> anyhow::Result<Vec<u8>> {
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    let file = folder.join(format!("{:016x}", hasher.finish()));
    if let Ok(bytes) = fs::read(&file) {
        return Ok(bytes);
    }
    let mut bytes = Vec::new();
    http.get(url)
        .call()?
        .into_body()
        .into_reader()
        .take(MAX_IMAGE)
        .read_to_end(&mut bytes)?;
    if let Some(small) = size.and_then(|size| shrink(&bytes, size)) {
        bytes = small;
    }
    // La caché es una mejora: si el disco falla, la imagen se muestra igual.
    let temporary = file.with_extension(format!("{:?}", thread::current().id()));
    let _ = fs::create_dir_all(folder)
        .and_then(|()| fs::write(&temporary, &bytes))
        .and_then(|()| fs::rename(&temporary, &file));
    Ok(bytes)
}

/// Pide la carátula al tamaño en que se va a mostrar.
pub fn sized(url: &str, pixels: u32) -> String {
    wide(url, pixels, pixels)
}

/// Píxeles de pantalla por cada punto de la interfaz, por mil.
static DENSITY: AtomicU32 = AtomicU32::new(2000);

/// Lo recuerda en cada dibujo: cambia con la pantalla y con el zoom.
pub fn set_density(density: f32) {
    DENSITY.store((density.clamp(0.5, 4.) * 1000.) as u32, Ordering::Relaxed);
}

/// Lo mismo para una portada apaisada. Los tamaños se dan para una pantalla
/// de densidad doble; en una normal basta la mitad, y ocupa la cuarta parte.
pub fn wide(url: &str, width: u32, height: u32) -> String {
    let factor = DENSITY.load(Ordering::Relaxed) as f32 / 2000.;
    let fit = |pixels: u32| ((pixels as f32 * factor).round() as u32).max(16);
    let (width, height) = (fit(width), fit(height));
    let url = match url.rsplit_once("=w") {
        Some((base, _)) if url.contains("googleusercontent.com") => {
            format!("{base}=w{width}-h{height}-p-l90-rj")
        }
        _ => url.to_owned(),
    };
    let join = if url.contains('?') { '&' } else { '?' };
    format!("{url}{join}{SIZE}{width}x{height}")
}

#[cfg(test)]
mod tests {
    use super::sized;

    #[test]
    fn only_resizable_hosts_are_rewritten() {
        assert_eq!(
            sized("https://lh3.googleusercontent.com/a-b=w60-h60-l90-rj", 200),
            "https://lh3.googleusercontent.com/a-b=w200-h200-p-l90-rj?luma-size=200x200"
        );
        let video = "https://i.ytimg.com/vi/x/hqdefault.jpg?a=w1";
        let asked = sized(video, 200);
        assert_eq!(asked, format!("{video}&luma-size=200x200"));
        assert_eq!(super::split_size(&asked), (video, Some((200, 200))));
    }
}
