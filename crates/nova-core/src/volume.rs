//! Volumen del altavoz predeterminado con la API de audio de Windows
//! (Core Audio, `IAudioEndpointVolume`).

use crate::error::{NovaError, Result};
use crate::tools::Volume;

#[cfg(windows)]
mod imp {
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    use super::*;

    fn endpoint() -> Result<IAudioEndpointVolume> {
        let fail = |e: windows::core::Error| NovaError::Tool(format!("no pude usar el audio: {e}"));
        // SAFETY: llamadas COM normales; CoInitializeEx puede devolver que ya
        // estaba iniciado en este hilo, lo que no es un error para nosotros.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(fail)?;
            let device = enumerator
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .map_err(fail)?;
            device.Activate(CLSCTX_ALL, None).map_err(fail)
        }
    }

    pub fn get() -> Result<Volume> {
        let volume = endpoint()?;
        let fail =
            |e: windows::core::Error| NovaError::Tool(format!("no pude leer el volumen: {e}"));
        // SAFETY: interfaz COM válida obtenida arriba.
        unsafe {
            let level = volume.GetMasterVolumeLevelScalar().map_err(fail)?;
            let muted = volume.GetMute().map_err(fail)?.as_bool();
            Ok(Volume {
                level: (level * 100.0).round().clamp(0.0, 100.0) as u8,
                muted,
            })
        }
    }

    pub fn set(level: Option<u8>, muted: Option<bool>) -> Result<()> {
        let volume = endpoint()?;
        let fail =
            |e: windows::core::Error| NovaError::Tool(format!("no pude cambiar el volumen: {e}"));
        // SAFETY: interfaz COM válida obtenida arriba; sin contexto de evento.
        unsafe {
            if let Some(level) = level {
                let scalar = f32::from(level.min(100)) / 100.0;
                volume
                    .SetMasterVolumeLevelScalar(scalar, std::ptr::null())
                    .map_err(fail)?;
            }
            if let Some(muted) = muted {
                volume.SetMute(muted, std::ptr::null()).map_err(fail)?;
            }
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub fn get() -> Result<Volume> {
        Err(NovaError::Tool(
            "el control de volumen solo está disponible en Windows".into(),
        ))
    }

    pub fn set(_level: Option<u8>, _muted: Option<bool>) -> Result<()> {
        get().map(|_| ())
    }
}

pub fn get() -> Result<Volume> {
    imp::get()
}

pub fn set(level: Option<u8>, muted: Option<bool>) -> Result<()> {
    imp::set(level, muted)
}
