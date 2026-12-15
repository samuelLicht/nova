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

/// Pulsa una tecla multimedia, como las del teclado. Windows la manda a la
/// app que está sonando (Spotify, el navegador…).
#[cfg(windows)]
pub fn press_media_key(key: crate::tools::MediaKey) -> Result<()> {
    use crate::tools::MediaKey;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
        VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK, VK_MEDIA_STOP,
    };
    let vk = match key {
        MediaKey::PlayPause => VK_MEDIA_PLAY_PAUSE,
        MediaKey::Next => VK_MEDIA_NEXT_TRACK,
        MediaKey::Previous => VK_MEDIA_PREV_TRACK,
        MediaKey::Stop => VK_MEDIA_STOP,
    };
    let input = |flags: KEYBD_EVENT_FLAGS| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let inputs = [input(KEYBD_EVENT_FLAGS(0)), input(KEYEVENTF_KEYUP)];
    // SAFETY: arreglo de entradas de teclado bien formado y su tamaño real.
    let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
    if sent as usize == inputs.len() {
        Ok(())
    } else {
        Err(NovaError::Tool(
            "Windows no aceptó la tecla multimedia".into(),
        ))
    }
}
