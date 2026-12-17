//! Respaldo para cuando YouTube no responde a [`super::direct`]: localiza el
//! audio con yt-dlp, que Luma descarga la primera vez que le hace falta.

use anyhow::{Context, Result, bail, ensure};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Mutex,
    time::Duration,
};

const RELEASES: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download";
const BINARY: &str = if cfg!(windows) {
    "yt-dlp.exe"
} else if cfg!(target_os = "macos") {
    "yt-dlp_macos"
} else {
    "yt-dlp_linux"
};
/// Ante un fallo, solo se actualiza si la copia tiene más de un día.
const FRESH: Duration = Duration::from_secs(24 * 60 * 60);

pub struct Extractor {
    http: ureq::Agent,
    folder: PathBuf,
    /// Evita dos instalaciones a la vez.
    installing: Mutex<()>,
}

impl Extractor {
    pub fn new(folder: PathBuf, http: ureq::Agent) -> Self {
        Self {
            http,
            folder,
            installing: Mutex::new(()),
        }
    }

    /// `light` pide la versión que menos datos gasta.
    pub fn audio_url(&self, id: &str, light: bool) -> Result<String> {
        self.install(false)?;
        self.run(id, light).or_else(|error| {
            // YouTube cambia a menudo: una versión nueva suele arreglarlo.
            if !self.is_stale() {
                return Err(error);
            }
            log::warn!("Actualizando yt-dlp tras un fallo: {error:#}");
            self.install(true)?;
            self.run(id, light)
        })
    }

    fn path(&self) -> PathBuf {
        self.folder.join(BINARY)
    }

    fn is_stale(&self) -> bool {
        fs::metadata(self.path())
            .and_then(|info| info.modified())
            .is_ok_and(|time| time.elapsed().is_ok_and(|age| age > FRESH))
    }

    fn run(&self, id: &str, light: bool) -> Result<String> {
        let mut command = command(&self.path(), light);
        command
            .args(["--get-url", "--"])
            .arg(page(id))
            .stdin(Stdio::null());
        let output = command.output().context("No se pudo ejecutar yt-dlp")?;
        if !output.status.success() {
            let errors = String::from_utf8_lossy(&output.stderr);
            let reason = errors.lines().last().unwrap_or("motivo desconocido");
            bail!("YouTube no entregó el audio: {reason}");
        }
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .find(|line| line.starts_with("https://"))
            .map(str::to_owned)
            .context("YouTube no entregó el audio")
    }

    fn install(&self, replace: bool) -> Result<()> {
        let _guard = self.installing.lock().unwrap();
        if self.path().exists() && !(replace && self.is_stale()) {
            return Ok(());
        }
        let sums = self.download("SHA2-256SUMS")?;
        let expected = String::from_utf8_lossy(&sums)
            .lines()
            .find_map(|line| {
                let (hash, name) = line.split_once(char::is_whitespace)?;
                (name.trim() == BINARY).then(|| hash.to_ascii_lowercase())
            })
            .context("No se encontró la suma de verificación de yt-dlp")?;
        let binary = self.download(BINARY)?;
        let actual: String = Sha256::digest(&binary)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        ensure!(
            actual == expected,
            "La descarga de yt-dlp no superó la verificación"
        );

        fs::create_dir_all(&self.folder)?;
        let temporary = self.folder.join("yt-dlp.part");
        fs::write(&temporary, binary)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&temporary, fs::Permissions::from_mode(0o755))?;
        }
        fs::rename(temporary, self.path())?;
        Ok(())
    }

    fn download(&self, name: &str) -> Result<Vec<u8>> {
        let response = self
            .http
            .get(format!("{RELEASES}/{name}"))
            .call()
            .context("No se pudo descargar yt-dlp")?;
        let mut bytes = Vec::new();
        response.into_body().into_reader().read_to_end(&mut bytes)?;
        Ok(bytes)
    }
}

fn page(id: &str) -> String {
    format!("https://music.youtube.com/watch?v={id}")
}

fn command(path: &Path, light: bool) -> Command {
    let mut command = Command::new(path);
    command
        .args(["--ignore-config", "--no-playlist", "--no-warnings"])
        // AAC en MP4: lo decodifica Luma sin necesitar ffmpeg.
        .args([
            "--format",
            if light {
                "139/140/bestaudio[ext=m4a]"
            } else {
                "140/bestaudio[ext=m4a]/139"
            },
        ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}
