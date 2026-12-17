//! Pregunta a YouTube dónde está el audio de una canción, sin ayuda de otros
//! programas. Es lo normal; si deja de funcionar, queda [`super::tool`].

use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Value, json};
use std::{fmt, sync::Mutex};

const ENDPOINT: &str = "https://www.youtube.com/youtubei/v1";
const ORIGIN: &str = "https://www.youtube.com";
/// Cliente al que el servicio entrega direcciones que sirven tal cual.
const CLIENT_NAME: &str = "VISIONOS";
const CLIENT_VERSION: &str = "1.02";
const USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) \
    AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15";
/// AAC en MP4, normal y ligero.
const GOOD: u64 = 140;
const LIGHT: u64 = 139;

/// La canción no existe: buscarla de otra forma no la hará aparecer.
#[derive(Debug)]
pub struct Unavailable(String);

impl fmt::Display for Unavailable {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "YouTube no entregó el audio: {}", self.0)
    }
}

impl std::error::Error for Unavailable {}

pub struct Direct {
    http: ureq::Agent,
    /// Identificador anónimo que el servicio exige en cada consulta.
    visitor: Mutex<Option<String>>,
}

impl Direct {
    pub fn new(http: ureq::Agent) -> Self {
        Self {
            http,
            visitor: Mutex::default(),
        }
    }

    /// Pide el identificador, si falta, y deja la conexión abierta.
    pub fn warm_up(&self) -> Result<()> {
        self.visitor().map(drop)
    }

    /// Olvida el identificador. A algunos el servicio les da direcciones que
    /// solo dejan bajar el principio de cada canción.
    pub fn start_over(&self) {
        *self.visitor.lock().unwrap() = None;
    }

    /// `light` pide la versión que menos datos gasta.
    pub fn audio_url(&self, id: &str, light: bool) -> Result<String> {
        let visitor = self.visitor()?;
        let answer = self.ask(id, &visitor)?;
        if answer["playabilityStatus"]["status"] != "LOGIN_REQUIRED" {
            return read(&answer, light);
        }
        // El identificador ya no vale: se prueba una vez con otro.
        {
            let mut known = self.visitor.lock().unwrap();
            if known.as_ref() == Some(&visitor) {
                *known = None;
            }
        }
        read(&self.ask(id, &self.visitor()?)?, light)
    }

    fn visitor(&self) -> Result<String> {
        // Quien llegue mientras tanto espera a este en vez de pedir otro.
        let mut known = self.visitor.lock().unwrap();
        if let Some(visitor) = known.as_ref() {
            return Ok(visitor.clone());
        }
        let answer = self.call("visitor_id", json!({}), None)?;
        let visitor = answer["responseContext"]["visitorData"]
            .as_str()
            .context("YouTube no asignó un identificador")?;
        Ok(known.insert(visitor.to_owned()).clone())
    }

    fn ask(&self, id: &str, visitor: &str) -> Result<Value> {
        let body = json!({ "videoId": id, "contentCheckOk": true, "racyCheckOk": true });
        self.call("player", body, Some(visitor))
    }

    fn call(&self, method: &str, mut body: Value, visitor: Option<&str>) -> Result<Value> {
        body["context"]["client"] = json!({
            "clientName": CLIENT_NAME,
            "clientVersion": CLIENT_VERSION,
            "deviceMake": "Apple",
            "deviceModel": "RealityDevice17,1",
            "osName": "visionOS",
            "osVersion": "26.5.23O471",
            "userAgent": USER_AGENT,
            "hl": "en",
        });
        let mut request = self
            .http
            .post(format!("{ENDPOINT}/{method}?prettyPrint=false"))
            .header("origin", ORIGIN)
            .header("user-agent", USER_AGENT);
        if let Some(visitor) = visitor {
            request = request.header("x-goog-visitor-id", visitor);
        }
        request
            .send_json(&body)
            .context("No se pudo conectar con YouTube")?
            .body_mut()
            .read_json()
            .context("YouTube devolvió una respuesta inesperada")
    }
}

/// Elige el audio dentro de la respuesta.
fn read(answer: &Value, light: bool) -> Result<String> {
    let playable = &answer["playabilityStatus"];
    let reason = playable["reason"].as_str().unwrap_or("motivo desconocido");
    match playable["status"].as_str() {
        Some("OK") => {}
        Some("ERROR") => return Err(Unavailable(reason.to_owned()).into()),
        _ => bail!("YouTube no entregó el audio: {reason}"),
    }
    let formats = answer["streamingData"]["adaptiveFormats"]
        .as_array()
        .context("La respuesta no trae audio")?;
    let find = |kind: u64| {
        formats
            .iter()
            .filter(|format| format["itag"] == kind)
            .filter(|format| format["url"].as_str().is_some_and(is_secure))
            // Puede haber doblajes y versiones con el volumen comprimido.
            .min_by_key(|format| {
                let dubbed = format["audioTrack"]["audioIsDefault"] == false;
                (dubbed, format["isDrc"] == true)
            })
            .and_then(|format| format["url"].as_str())
    };
    let order = if light { [LIGHT, GOOD] } else { [GOOD, LIGHT] };
    order
        .into_iter()
        .find_map(find)
        .map(str::to_owned)
        .ok_or_else(|| anyhow!("La respuesta no trae un audio que Luma pueda leer"))
}

fn is_secure(url: &str) -> bool {
    url.starts_with("https://")
}

#[cfg(test)]
mod tests {
    use super::{Unavailable, read};
    use serde_json::json;

    #[test]
    fn picks_the_original_audio_in_the_asked_quality() {
        let answer = json!({
            "playabilityStatus": { "status": "OK" },
            "streamingData": { "adaptiveFormats": [
                { "itag": 251, "url": "https://a/opus" },
                { "itag": 139, "url": "https://a/light" },
                { "itag": 140, "url": "https://a/dub", "audioTrack": { "audioIsDefault": false } },
                { "itag": 140, "url": "https://a/drc", "isDrc": true },
                { "itag": 140, "url": "https://a/good", "audioTrack": { "audioIsDefault": true } },
            ]},
        });
        assert_eq!(read(&answer, false).unwrap(), "https://a/good");
        assert_eq!(read(&answer, true).unwrap(), "https://a/light");
    }

    #[test]
    fn only_a_missing_song_is_final() {
        let answer = |status| json!({ "playabilityStatus": { "status": status } });
        let refused = read(&answer("UNPLAYABLE"), false).unwrap_err();
        assert!(!refused.is::<Unavailable>());
        let missing = read(&answer("ERROR"), false).unwrap_err();
        assert!(missing.is::<Unavailable>());
        assert!(read(&answer("OK"), false).is_err());
    }
}
