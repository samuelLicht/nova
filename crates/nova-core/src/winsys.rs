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

/// Una ventana abierta de otra app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowInfo {
    /// El identificador de Windows (HWND), solo válido mientras siga abierta.
    pub id: isize,
    pub title: String,
    /// Nombre del programa en minúsculas y sin «.exe», como «chrome».
    pub process: String,
    pub minimized: bool,
}

/// Dónde poner una ventana.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    Maximize,
    Minimize,
    Restore,
    LeftHalf,
    RightHalf,
    NextMonitor,
}

/// Las ventanas abiertas de otras apps, de la de adelante a la de atrás.
/// Latitud y longitud según la ubicación de Windows. `None` si está apagada,
/// sin permiso para apps de escritorio o tarda más de 10 s. Se guarda 20
/// minutos para no preguntarle a Windows cada vez.
pub fn location() -> Option<(f64, f64)> {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    type Reading = (Instant, Option<(f64, f64)>);
    static CACHE: Mutex<Option<Reading>> = Mutex::new(None);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((when, value)) = *cache {
        // Un fallo se vuelve a intentar antes que un acierto.
        let keep = if value.is_some() { 20 * 60 } else { 5 * 60 };
        if when.elapsed() < Duration::from_secs(keep) {
            return value;
        }
    }
    let value = read_location();
    *cache = Some((Instant::now(), value));
    value
}

#[cfg(windows)]
fn read_location() -> Option<(f64, f64)> {
    std::thread::spawn(win::location).join().ok().flatten()
}

#[cfg(not(windows))]
fn read_location() -> Option<(f64, f64)> {
    None
}

#[cfg(windows)]
pub fn windows() -> Result<Vec<WindowInfo>> {
    win::list_windows()
}

#[cfg(not(windows))]
pub fn windows() -> Result<Vec<WindowInfo>> {
    only_windows()
}

/// La ventana que estás usando (sin contar las de NOVA).
#[cfg(windows)]
pub fn active_window() -> Option<WindowInfo> {
    win::active_window()
}

#[cfg(not(windows))]
pub fn active_window() -> Option<WindowInfo> {
    None
}

#[cfg(windows)]
pub fn place_window(id: isize, placement: Placement) -> Result<()> {
    win::place_window(id, placement)
}

#[cfg(not(windows))]
pub fn place_window(_id: isize, _placement: Placement) -> Result<()> {
    only_windows()
}

/// Escribe el texto en la ventana como si lo tecleara la persona.
#[cfg(windows)]
pub fn type_text(id: isize, text: &str) -> Result<()> {
    win::type_text(id, text)
}

#[cfg(not(windows))]
pub fn type_text(_id: isize, _text: &str) -> Result<()> {
    only_windows()
}

#[cfg(windows)]
mod win {
    use super::*;
    use windows::core::BOOL;
    use windows::Win32::Devices::Display::{
        DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
        GetPhysicalMonitorsFromHMONITOR, SetMonitorBrightness, PHYSICAL_MONITOR,
    };
    use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND, LPARAM, POINT, RECT};
    use windows::Win32::Graphics::Dwm::{
        DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
    };
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject,
        EnumDisplayMonitors, GetDC, GetDIBits, GetMonitorInfoW, MonitorFromPoint,
        MonitorFromWindow, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        CAPTUREBLT, DIB_RGB_COLORS, HDC, HGDIOBJ, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONEAREST,
        MONITOR_DEFAULTTOPRIMARY, SRCCOPY,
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
        EnumWindows, GetForegroundWindow, GetWindow, GetWindowLongW, GetWindowRect,
        GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow,
        IsWindowVisible, IsZoomed, SetForegroundWindow, SetWindowPos, ShowWindow, GWL_EXSTYLE,
        GW_HWNDNEXT, PW_RENDERFULLCONTENT, SWP_NOACTIVATE, SWP_NOZORDER, SW_MAXIMIZE, SW_MINIMIZE,
        SW_RESTORE, WS_EX_TOOLWINDOW,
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
        unsafe { !IsIconic(hwnd).as_bool() && listed(hwnd, me) }
    }

    /// Como [`usable`], pero también vale minimizada.
    fn listed(hwnd: HWND, me: u32) -> bool {
        unsafe {
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == me || !IsWindowVisible(hwnd).as_bool() {
                return false;
            }
            if GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 {
                return false;
            }
            if GetWindowTextLengthW(hwnd) == 0 || cloaked(hwnd) {
                return false;
            }
            if IsIconic(hwnd).as_bool() {
                return true;
            }
            let mut r = RECT::default();
            GetWindowRect(hwnd, &mut r).is_ok()
                && r.right - r.left >= 100
                && r.bottom - r.top >= 100
        }
    }

    fn process_name(hwnd: HWND) -> String {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
            PROCESS_QUERY_LIMITED_INFORMATION,
        };
        unsafe {
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
                return String::new();
            };
            let mut buf = [0u16; 1024];
            let mut size = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_WIN32,
                windows::core::PWSTR(buf.as_mut_ptr()),
                &mut size,
            )
            .is_ok();
            let _ = CloseHandle(handle);
            if !ok {
                return String::new();
            }
            let path = String::from_utf16_lossy(&buf[..size as usize]);
            let file = path.rsplit(['\\', '/']).next().unwrap_or_default();
            let file = file.to_lowercase();
            file.strip_suffix(".exe").unwrap_or(&file).to_string()
        }
    }

    fn info(hwnd: HWND) -> WindowInfo {
        WindowInfo {
            id: hwnd.0 as isize,
            title: title(hwnd),
            process: process_name(hwnd),
            minimized: unsafe { IsIconic(hwnd).as_bool() },
        }
    }

    unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> BOOL {
        let found = unsafe { &mut *(data.0 as *mut Vec<HWND>) };
        found.push(hwnd);
        BOOL(1)
    }

    pub fn list_windows() -> Result<Vec<WindowInfo>> {
        let me = unsafe { GetCurrentProcessId() };
        let mut all: Vec<HWND> = Vec::new();
        unsafe { EnumWindows(Some(collect), LPARAM(&mut all as *mut _ as isize)) }
            .map_err(|e| NovaError::Tool(format!("no pude ver las ventanas abiertas: {e}")))?;
        Ok(all
            .into_iter()
            .filter(|h| listed(*h, me))
            .map(info)
            .collect())
    }

    pub fn active_window() -> Option<WindowInfo> {
        target_window().map(info)
    }

    /// Lo que la ventana dibuja de borde invisible a cada lado (Windows 10 y 11).
    fn invisible_border(hwnd: HWND) -> RECT {
        let mut outer = RECT::default();
        let mut frame = RECT::default();
        unsafe {
            if GetWindowRect(hwnd, &mut outer).is_err()
                || DwmGetWindowAttribute(
                    hwnd,
                    DWMWA_EXTENDED_FRAME_BOUNDS,
                    &mut frame as *mut RECT as *mut _,
                    std::mem::size_of::<RECT>() as u32,
                )
                .is_err()
            {
                return RECT::default();
            }
        }
        RECT {
            left: frame.left - outer.left,
            top: frame.top - outer.top,
            right: outer.right - frame.right,
            bottom: outer.bottom - frame.bottom,
        }
    }

    fn work_area(monitor: HMONITOR) -> Result<RECT> {
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
            Ok(info.rcWork)
        } else {
            Err(NovaError::Tool("no encontré el monitor".into()))
        }
    }

    /// Pone la ventana en ese rectángulo visible, contando el borde invisible.
    fn move_to(hwnd: HWND, area: RECT) -> Result<()> {
        unsafe {
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let b = invisible_border(hwnd);
            SetWindowPos(
                hwnd,
                None,
                area.left - b.left,
                area.top - b.top,
                area.right - area.left + b.left + b.right,
                area.bottom - area.top + b.top + b.bottom,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        }
        .map_err(|e| NovaError::Tool(format!("no pude mover la ventana: {e}")))
    }

    unsafe extern "system" fn collect_monitor(
        monitor: HMONITOR,
        _dc: HDC,
        _rect: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        let found = unsafe { &mut *(data.0 as *mut Vec<HMONITOR>) };
        found.push(monitor);
        BOOL(1)
    }

    fn monitors() -> Vec<HMONITOR> {
        let mut all: Vec<HMONITOR> = Vec::new();
        unsafe {
            let _ = EnumDisplayMonitors(
                None,
                None,
                Some(collect_monitor),
                LPARAM(&mut all as *mut _ as isize),
            );
        }
        all
    }

    pub fn place_window(id: isize, placement: Placement) -> Result<()> {
        let hwnd = HWND(id as *mut _);
        let me = unsafe { GetCurrentProcessId() };
        if !unsafe { IsWindow(Some(hwnd)) }.as_bool() || !listed(hwnd, me) {
            return Err(NovaError::Tool("esa ventana ya no está abierta".into()));
        }
        let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
        match placement {
            Placement::Maximize => unsafe {
                let _ = ShowWindow(hwnd, SW_MAXIMIZE);
            },
            Placement::Minimize => unsafe {
                let _ = ShowWindow(hwnd, SW_MINIMIZE);
                return Ok(());
            },
            Placement::Restore => unsafe {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            },
            Placement::LeftHalf | Placement::RightHalf => {
                let area = work_area(monitor)?;
                let half = (area.right - area.left) / 2;
                let target = if placement == Placement::LeftHalf {
                    RECT {
                        right: area.left + half,
                        ..area
                    }
                } else {
                    RECT {
                        left: area.left + half,
                        ..area
                    }
                };
                move_to(hwnd, target)?;
            }
            Placement::NextMonitor => {
                let all = monitors();
                if all.len() < 2 {
                    return Err(NovaError::Tool("solo veo un monitor conectado".into()));
                }
                let index = all.iter().position(|m| *m == monitor).unwrap_or(0);
                let next = all[(index + 1) % all.len()];
                let from = work_area(monitor)?;
                let to = work_area(next)?;
                let zoomed = unsafe { IsZoomed(hwnd) }.as_bool();
                let mut r = RECT::default();
                unsafe {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                    let _ = GetWindowRect(hwnd, &mut r);
                }
                // Misma posición y tamaño relativos en el otro monitor.
                let scale_x = |x: i32| {
                    to.left
                        + ((x - from.left) as i64 * (to.right - to.left) as i64
                            / (from.right - from.left).max(1) as i64)
                            as i32
                };
                let scale_y = |y: i32| {
                    to.top
                        + ((y - from.top) as i64 * (to.bottom - to.top) as i64
                            / (from.bottom - from.top).max(1) as i64)
                            as i32
                };
                let target = RECT {
                    left: scale_x(r.left),
                    top: scale_y(r.top),
                    right: scale_x(r.right),
                    bottom: scale_y(r.bottom),
                };
                unsafe {
                    SetWindowPos(
                        hwnd,
                        None,
                        target.left,
                        target.top,
                        target.right - target.left,
                        target.bottom - target.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    )
                }
                .map_err(|e| NovaError::Tool(format!("no pude mover la ventana: {e}")))?;
                if zoomed {
                    unsafe {
                        let _ = ShowWindow(hwnd, SW_MAXIMIZE);
                    }
                }
            }
        }
        unsafe {
            let _ = SetForegroundWindow(hwnd);
        }
        Ok(())
    }

    /// La posición que da Windows (Wi-Fi, IP o GPS), en un hilo propio con COM.
    pub fn location() -> Option<(f64, f64)> {
        use windows::Devices::Geolocation::{
            GeolocationAccessStatus, Geolocator, PositionAccuracy,
        };
        use windows::Foundation::TimeSpan;
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
        // SAFETY: COM se inicia y se cierra en este mismo hilo.
        let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let read = || -> windows::core::Result<Option<(f64, f64)>> {
            if Geolocator::RequestAccessAsync()?.join()? != GeolocationAccessStatus::Allowed {
                return Ok(None);
            }
            let locator = Geolocator::new()?;
            locator.SetDesiredAccuracy(PositionAccuracy::Default)?;
            const SECOND: i64 = 10_000_000; // TimeSpan cuenta en pasos de 100 ns.
            let position = locator
                .GetGeopositionAsyncWithAgeAndTimeout(
                    TimeSpan {
                        Duration: 10 * 60 * SECOND,
                    },
                    TimeSpan {
                        Duration: 10 * SECOND,
                    },
                )?
                .join()?;
            let point = position.Coordinate()?.Point()?.Position()?;
            Ok(Some((point.Latitude, point.Longitude)))
        };
        let value = read().unwrap_or_else(|e| {
            log::info!("sin ubicación de Windows: {e}");
            None
        });
        if com.is_ok() {
            // SAFETY: pareja del CoInitializeEx que sí funcionó.
            unsafe { CoUninitialize() };
        }
        value.filter(|(lat, lon)| lat.is_finite() && lon.is_finite())
    }

    pub fn type_text(id: isize, text: &str) -> Result<()> {
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
            KEYEVENTF_UNICODE, VIRTUAL_KEY,
        };
        let hwnd = HWND(id as *mut _);
        if !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
            return Err(NovaError::Tool(
                "la ventana donde ibas a escribir se cerró".into(),
            ));
        }
        if unsafe { GetForegroundWindow() } != hwnd {
            unsafe {
                let _ = SetForegroundWindow(hwnd);
            }
            std::thread::sleep(std::time::Duration::from_millis(120));
            if unsafe { GetForegroundWindow() } != hwnd {
                return Err(NovaError::Tool(
                    "cambiaste de ventana; vuelve a la que quieres y dicta otra vez".into(),
                ));
            }
        }
        let key = |unit: u16, up: bool| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0),
                    wScan: unit,
                    dwFlags: if up {
                        KEYEVENTF_UNICODE | KEYEVENTF_KEYUP
                    } else {
                        KEYEVENTF_UNICODE
                    },
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        let inputs: Vec<INPUT> = text
            .encode_utf16()
            .flat_map(|u| [key(u, false), key(u, true)])
            .collect();
        for part in inputs.chunks(200) {
            let sent = unsafe { SendInput(part, std::mem::size_of::<INPUT>() as i32) };
            if sent as usize != part.len() {
                return Err(NovaError::Tool(
                    "Windows no me dejó escribir ahí; pasa con las apps abiertas como \
                     administrador"
                        .into(),
                ));
            }
        }
        Ok(())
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
