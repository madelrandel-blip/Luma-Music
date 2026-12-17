//! Altavoces y auriculares disponibles.

use rodio::{
    CpalError, CpalErrorKind, DeviceSinkBuilder, DeviceTrait, MixerDeviceSink,
    cpal::{self, traits::HostTrait},
};

/// Salida de audio del equipo.
#[derive(Clone, Debug, PartialEq)]
pub struct Output {
    /// No cambia al desconectarla ni al reiniciar.
    pub id: String,
    pub name: String,
}

/// Salidas conectadas. Puede tardar: conviene llamarla fuera de la interfaz.
pub fn outputs() -> Vec<Output> {
    let devices = match cpal::default_host().output_devices() {
        Ok(devices) => devices,
        Err(error) => {
            log::warn!("No se pudieron consultar las salidas de audio: {error}");
            return Vec::new();
        }
    };
    devices
        .filter_map(|device| {
            Some(Output {
                id: device.id().ok()?.to_string(),
                name: device.description().ok()?.name().to_owned(),
            })
        })
        .collect()
}

/// Abre la salida elegida o, si no está, la predeterminada. `lost` se llama si
/// se desconecta mientras suena; a la predeterminada la sigue el sistema.
pub fn open(id: &str, lost: impl Fn() + Clone + Send + 'static) -> Result<MixerDeviceSink, String> {
    let chosen = id
        .parse()
        .ok()
        .and_then(|id| cpal::default_host().device_by_id(&id))
        .and_then(|device| {
            let warn = move |error: CpalError| {
                log::warn!("Salida de audio: {error}");
                if matches!(
                    error.kind(),
                    CpalErrorKind::DeviceNotAvailable | CpalErrorKind::StreamInvalidated
                ) {
                    lost();
                }
            };
            DeviceSinkBuilder::from_device(device)
                .map(|builder| builder.with_error_callback(warn))
                .and_then(|builder| builder.open_sink_or_fallback())
                .inspect_err(|error| log::warn!("No se pudo usar la salida elegida: {error}"))
                .ok()
        });
    let mut output = match chosen {
        Some(output) => output,
        None => DeviceSinkBuilder::open_default_sink()
            .map_err(|error| format!("No hay salida de audio disponible: {error}"))?,
    };
    output.log_on_drop(false);
    Ok(output)
}
