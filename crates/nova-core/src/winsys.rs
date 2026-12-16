//! Funciones de Windows para ver y controlar el equipo: capturar la pantalla,
//! bloquear la sesión, el brillo del monitor y el portapapeles.
//!
//! En otros sistemas cada función devuelve un error claro, así el resto del
//! código y las pruebas no dependen de Windows.

use crate::error::{NovaError, Result};
use crate::screen::Capture;

#[cfg(not(windows))]
fn only_windows<T>() -> Result<T> {
    Err(NovaError::Tool("esto solo funciona en Windows".into()))
}

/// Captura la ventana que estás usando (sin contar las de NOVA) o, con
/// `whole`, el monitor donde está esa ventana.
#[cfg(windows)]
pub fn capture(whole: bool) -> Result<Capture> {
    win::capture(whole)
}

#[cfg(not(windows))]
pub fn capture(_whole: bool) -> Result<Capture> {
    only_windows()
}

#[cfg(windows)]
pub fn lock() -> Result<()> {
    unsafe { windows::Win32::System::Shutdown::LockWorkStation() }
        .map_err(|e| NovaError::Tool(format!("no se pudo bloquear el equipo: {e}")))
}

#[cfg(not(windows))]
pub fn lock() -> Result<()> {
    only_windows()
}

/// Brillo actual del monitor principal, de 0 a 100.
#[cfg(windows)]
pub fn brightness() -> Result<u8> {
    win::brightness(None)
}

#[cfg(not(windows))]
pub fn brightness() -> Result<u8> {
    only_windows()
}

#[cfg(windows)]
pub fn set_brightness(level: u8) -> Result<u8> {
    win::brightness(Some(level.min(100)))
}

#[cfg(not(windows))]
pub fn set_brightness(_level: u8) -> Result<u8> {
    only_windows()
}

#[cfg(windows)]
pub fn clipboard_text() -> Result<String> {
    win::clipboard_text()
}

#[cfg(not(windows))]
pub fn clipboard_text() -> Result<String> {
    only_windows()
}

#[cfg(windows)]
pub fn set_clipboard_text(text: &str) -> Result<()> {
    win::set_clipboard_text(text)
}

#[cfg(not(windows))]
pub fn set_clipboard_text(_text: &str) -> Result<()> {
    only_windows()
}

#[cfg(windows)]
mod win {
    use super::*;
    use windows::Win32::Devices::Display::{
        DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
        GetPhysicalMonitorsFromHMONITOR, SetMonitorBrightness, PHYSICAL_MONITOR,
    };
    use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND, POINT, RECT};
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetDIBits, GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, ReleaseDC, SelectObject,
        BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, DIB_RGB_COLORS, HDC, HGDIOBJ, HMONITOR,
        MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY, SRCCOPY,
    };
    use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable,
        OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    use windows::Win32::System::Ole::CF_UNICODETEXT;
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindow, GetWindowLongW, GetWindowRect, GetWindowTextLengthW,
        GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, GWL_EXSTYLE,
        GW_HWNDNEXT, PW_RENDERFULLCONTENT, WS_EX_TOOLWINDOW,
    };

    /// Lo más grande que se captura, para no pedir memoria de más.
    const MAX_SIDE: i32 = 8192;

    fn title(hwnd: HWND) -> String {
        let mut buf = [0u16; 512];
        let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }

    fn cloaked(hwnd: HWND) -> bool {
        let mut value: u32 = 0;
        unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                &mut value as *mut u32 as *mut _,
                std::mem::size_of::<u32>() as u32,
            )
        }
        .is_ok()
            && value != 0
    }

    /// Una ventana normal de otra app, visible y con título.
    fn usable(hwnd: HWND, me: u32) -> bool {
        unsafe {
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == me || !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                return false;
            }
            if GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 {
                return false;
            }
            if GetWindowTextLengthW(hwnd) == 0 || cloaked(hwnd) {
                return false;
            }
            let mut r = RECT::default();
            GetWindowRect(hwnd, &mut r).is_ok()
                && r.right - r.left >= 100
                && r.bottom - r.top >= 100
        }
    }

    /// La ventana que usa la persona: la de adelante o, si es NOVA, la que
    /// sigue debajo.
    fn target_window() -> Option<HWND> {
        let me = unsafe { GetCurrentProcessId() };
        let mut hwnd = unsafe { GetForegroundWindow() };
        for _ in 0..500 {
            if hwnd.is_invalid() {
                return None;
            }
            if usable(hwnd, me) {
                return Some(hwnd);
            }
            hwnd = unsafe { GetWindow(hwnd, GW_HWNDNEXT) }.ok()?;
        }
        None
    }

    /// Un bitmap en memoria donde se dibuja la captura; se libera solo.
    struct Canvas {
        screen: HDC,
        dc: HDC,
        bitmap: HGDIOBJ,
        old: HGDIOBJ,
        width: i32,
        height: i32,
    }

    impl Canvas {
        fn new(width: i32, height: i32) -> Result<Self> {
            if width <= 0 || height <= 0 || width > MAX_SIDE || height > MAX_SIDE {
                return Err(NovaError::Tool(
                    "el tamaño de la ventana no es válido".into(),
                ));
            }
            unsafe {
                let screen = GetDC(None);
                let dc = CreateCompatibleDC(Some(screen));
                let bitmap: HGDIOBJ = CreateCompatibleBitmap(screen, width, height).into();
                let old = SelectObject(dc, bitmap);
                Ok(Self {
                    screen,
                    dc,
                    bitmap,
                    old,
                    width,
                    height,
                })
            }
        }

        fn pixels(&self, title: String) -> Result<Capture> {
            let mut info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: self.width,
                    // Negativo: filas de arriba abajo.
                    biHeight: -self.height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bgra = vec![0u8; (self.width * self.height * 4) as usize];
            let lines = unsafe {
                SelectObject(self.dc, self.old);
                let lines = GetDIBits(
                    self.dc,
                    windows::Win32::Graphics::Gdi::HBITMAP(self.bitmap.0),
                    0,
                    self.height as u32,
                    Some(bgra.as_mut_ptr() as *mut _),
                    &mut info,
                    DIB_RGB_COLORS,
                );
                SelectObject(self.dc, self.bitmap);
                lines
            };
            if lines == 0 {
                return Err(NovaError::Tool("no se pudo leer la captura".into()));
            }
            Capture::from_bgra(self.width as u32, self.height as u32, &bgra, title)
        }
    }

    impl Drop for Canvas {
        fn drop(&mut self) {
            unsafe {
                SelectObject(self.dc, self.old);
                let _ = DeleteObject(self.bitmap);
                let _ = DeleteDC(self.dc);
                ReleaseDC(None, self.screen);
            }
        }
    }

    fn copy_screen(rect: RECT, title: String) -> Result<Capture> {
        let canvas = Canvas::new(rect.right - rect.left, rect.bottom - rect.top)?;
        unsafe {
            BitBlt(
                canvas.dc,
                0,
                0,
                canvas.width,
                canvas.height,
                Some(canvas.screen),
                rect.left,
                rect.top,
                SRCCOPY | CAPTUREBLT,
            )
        }
        .map_err(|e| NovaError::Tool(format!("no se pudo capturar la pantalla: {e}")))?;
        canvas.pixels(title)
    }

    fn monitor_rect(monitor: HMONITOR) -> Result<RECT> {
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
            Ok(info.rcMonitor)
        } else {
            Err(NovaError::Tool("no encontré el monitor".into()))
        }
    }

    pub fn capture(whole: bool) -> Result<Capture> {
        let window = target_window();
        if whole || window.is_none() {
            let monitor = match window {
                Some(w) => unsafe { MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST) },
                None => unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) },
            };
            return copy_screen(monitor_rect(monitor)?, String::new());
        }
        let hwnd = window.expect("revisado arriba");
        let name = title(hwnd);
        let mut rect = RECT::default();
        unsafe { GetWindowRect(hwnd, &mut rect) }
            .map_err(|e| NovaError::Tool(format!("no se pudo medir la ventana: {e}")))?;
        // PrintWindow dibuja la ventana aunque NOVA esté encima.
        let canvas = Canvas::new(rect.right - rect.left, rect.bottom - rect.top)?;
        let printed =
            unsafe { PrintWindow(hwnd, canvas.dc, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT)) };
        if printed.as_bool() {
            let shot = canvas.pixels(name.clone())?;
            if !shot.is_blank() {
                return Ok(shot);
            }
        }
        drop(canvas);
        // Algunas apps no se dejan dibujar así: se copia lo que se ve.
        copy_screen(rect, name)
    }

    /// Lee el brillo y, si se pide, lo cambia. Usa DDC/CI, que la mayoría de
    /// monitores trae activado en su menú.
    pub fn brightness(new: Option<u8>) -> Result<u8> {
        let unsupported = || {
            NovaError::Tool(
                "tu monitor no deja cambiar el brillo desde Windows; revisa que DDC/CI esté \
                 activado en el menú del monitor"
                    .into(),
            )
        };
        unsafe {
            let window = GetForegroundWindow();
            let monitor = if window.is_invalid() {
                MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY)
            } else {
                MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST)
            };
            let mut count = 0u32;
            GetNumberOfPhysicalMonitorsFromHMONITOR(monitor, &mut count)
                .map_err(|_| unsupported())?;
            if count == 0 {
                return Err(unsupported());
            }
            let mut monitors = vec![PHYSICAL_MONITOR::default(); count as usize];
            GetPhysicalMonitorsFromHMONITOR(monitor, &mut monitors).map_err(|_| unsupported())?;
            let handle: HANDLE = monitors[0].hPhysicalMonitor;
            let (mut min, mut cur, mut max) = (0u32, 0u32, 0u32);
            let read = GetMonitorBrightness(handle, &mut min, &mut cur, &mut max);
            let result = if read == 0 || max <= min {
                Err(unsupported())
            } else if let Some(level) = new {
                let raw = min + (max - min) * level as u32 / 100;
                if SetMonitorBrightness(handle, raw) == 0 {
                    Err(unsupported())
                } else {
                    Ok(level)
                }
            } else {
                Ok(((cur.saturating_sub(min)) * 100 / (max - min)).min(100) as u8)
            };
            let _ = DestroyPhysicalMonitors(&monitors);
            result
        }
    }

    /// Abre el portapapeles y lo cierra al terminar.
    struct Clipboard;

    impl Clipboard {
        fn open() -> Result<Self> {
            // Otra app puede tenerlo abierto un instante.
            for _ in 0..10 {
                if unsafe { OpenClipboard(None) }.is_ok() {
                    return Ok(Self);
                }
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
            Err(NovaError::Tool(
                "el portapapeles está ocupado; intenta otra vez".into(),
            ))
        }
    }

    impl Drop for Clipboard {
        fn drop(&mut self) {
            let _ = unsafe { CloseClipboard() };
        }
    }

    pub fn clipboard_text() -> Result<String> {
        let format = CF_UNICODETEXT.0 as u32;
        if unsafe { IsClipboardFormatAvailable(format) }.is_err() {
            return Err(NovaError::Tool("no hay texto copiado".into()));
        }
        let _open = Clipboard::open()?;
        unsafe {
            let handle = GetClipboardData(format)
                .map_err(|_| NovaError::Tool("no hay texto copiado".into()))?;
            let global = HGLOBAL(handle.0);
            let ptr = GlobalLock(global) as *const u16;
            if ptr.is_null() {
                return Err(NovaError::Tool("no se pudo leer lo copiado".into()));
            }
            let mut len = 0usize;
            while *ptr.add(len) != 0 && len < 1_000_000 {
                len += 1;
            }
            let text = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
            let _ = GlobalUnlock(global);
            Ok(text)
        }
    }

    pub fn set_clipboard_text(text: &str) -> Result<()> {
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let _open = Clipboard::open()?;
        unsafe {
            EmptyClipboard().map_err(|e| NovaError::Tool(format!("no se pudo copiar: {e}")))?;
            let global = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2)
                .map_err(|e| NovaError::Tool(format!("no se pudo copiar: {e}")))?;
            let ptr = GlobalLock(global) as *mut u16;
            if ptr.is_null() {
                return Err(NovaError::Tool("no se pudo copiar".into()));
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
            let _ = GlobalUnlock(global);
            // Desde aquí la memoria es de Windows.
            SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(global.0)))
                .map_err(|e| NovaError::Tool(format!("no se pudo copiar: {e}")))?;
        }
        Ok(())
    }
}
