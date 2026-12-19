//! Windows-only platform helpers for the native shell: single instance,
//! waking the existing window, and `--hidden` argument parsing.

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, RECT,
    };
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR,
        DWMWA_USE_IMMERSIVE_DARK_MODE,
    };
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, GetClientRect, GetWindowRect, SetForegroundWindow, ShowWindow,
        SystemParametersInfoW, SPI_GETWORKAREA, SW_RESTORE, SW_SHOW,
        SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };

    pub const SINGLE_INSTANCE_NAME: &str = "Local\\WindowsSmsBridge.Native.SingleInstance";
    const MAIN_WINDOW_TITLE: &str = "Windows SMS Bridge";

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Keeps the named mutex alive for the lifetime of the process.
    pub struct SingleInstanceGuard {
        handle: Option<HANDLE>,
    }

    impl Drop for SingleInstanceGuard {
        fn drop(&mut self) {
            if let Some(handle) = self.handle.take() {
                unsafe {
                    let _ = CloseHandle(handle);
                }
            }
        }
    }

    /// Returns `Some` when this process owns the single-instance mutex.
    /// Returns `None` when another instance is already running.
    pub fn acquire_single_instance() -> Option<SingleInstanceGuard> {
        let name = wide(SINGLE_INSTANCE_NAME);
        match unsafe { CreateMutexW(None, false, PCWSTR(name.as_ptr())) } {
            Ok(handle) => {
                let last_error = unsafe { GetLastError() };
                if last_error == ERROR_ALREADY_EXISTS {
                    unsafe {
                        let _ = CloseHandle(handle);
                    }
                    None
                } else {
                    Some(SingleInstanceGuard {
                        handle: Some(handle),
                    })
                }
            }
            Err(_) => {
                // If the mutex cannot be created for an unrelated reason, do
                // not block normal startup.
                Some(SingleInstanceGuard { handle: None })
            }
        }
    }

    /// Restores, shows, and focuses the main window of the running instance.
    pub fn wake_existing_window() -> bool {
        let title = wide(MAIN_WINDOW_TITLE);
        match unsafe { FindWindowW(PCWSTR::null(), PCWSTR(title.as_ptr())) } {
            Ok(hwnd) => {
                unsafe {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                    let _ = ShowWindow(hwnd, SW_SHOW);
                    let _ = SetForegroundWindow(hwnd);
                }
                true
            }
            Err(_) => false,
        }
    }

    fn work_area_from_rect(rect: RECT) -> crate::core::toast::WorkArea {
        crate::core::toast::WorkArea {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        }
    }

    fn primary_work_area() -> Option<crate::core::toast::WorkArea> {
        let mut rect = RECT::default();
        let result = unsafe {
            SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                Some(&mut rect as *mut RECT as *mut c_void),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
        };
        result.ok().map(|_| work_area_from_rect(rect))
    }

    fn monitor_work_area(hwnd: windows::Win32::Foundation::HWND) -> Option<crate::core::toast::WorkArea> {
        let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
        if monitor.is_invalid() {
            return primary_work_area();
        }
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
            Some(work_area_from_rect(info.rcWork))
        } else {
            primary_work_area()
        }
    }

    /// Physical work area of the monitor hosting the main window. Falls back
    /// to the primary monitor while the window does not exist yet.
    pub fn main_window_work_area() -> Option<crate::core::toast::WorkArea> {
        let title = wide(MAIN_WINDOW_TITLE);
        match unsafe { FindWindowW(PCWSTR::null(), PCWSTR(title.as_ptr())) } {
            Ok(hwnd) => monitor_work_area(hwnd),
            Err(_) => primary_work_area(),
        }
    }

    /// Physical client-area size the main window can occupy on its monitor:
    /// the monitor work area minus the real native frame (title bar, borders
    /// and invisible resize edges).
    pub fn main_window_usable_client_area() -> Option<crate::core::toast::WorkArea> {
        let title = wide(MAIN_WINDOW_TITLE);
        let hwnd = unsafe { FindWindowW(PCWSTR::null(), PCWSTR(title.as_ptr())) }.ok()?;
        let work = monitor_work_area(hwnd)?;
        let mut outer = RECT::default();
        let mut client = RECT::default();
        unsafe { GetWindowRect(hwnd, &mut outer) }.ok()?;
        unsafe { GetClientRect(hwnd, &mut client) }.ok()?;
        let chrome_w =
            ((outer.right - outer.left) - (client.right - client.left)).max(0);
        let chrome_h =
            ((outer.bottom - outer.top) - (client.bottom - client.top)).max(0);
        let width = ((work.right - work.left) - chrome_w).max(1);
        let height = ((work.bottom - work.top) - chrome_h).max(1);
        Some(crate::core::toast::WorkArea {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        })
    }

    /// Whether this process was launched by the boot registration rather than
    /// by a person opening the executable. `--hidden` is the legacy spelling.
    pub fn start_hidden_from_args<I: IntoIterator<Item = String>>(args: I) -> bool {
        args.into_iter()
            .any(|arg| arg == "--autostart" || arg == "--hidden")
    }

    /// Only an automatic launch may start in the tray, and only while the
    /// "minimize on startup" preference is enabled. A manual double-click must
    /// always show the window, regardless of that saved preference.
    pub fn should_start_hidden<I: IntoIterator<Item = String>>(args: I, pref: bool) -> bool {
        pref && start_hidden_from_args(args)
    }

    /// DWM expects a `COLORREF`: `0x00BBGGRR`, not the RGB order used by the
    /// palette tokens.
    pub fn colorref([r, g, b]: [u8; 3]) -> u32 {
        r as u32 | ((g as u32) << 8) | ((b as u32) << 16)
    }

    /// Paints the native caption bar with the active solid theme. Returns
    /// `false` only while the main window cannot be found; older Windows
    /// builds may ignore individual DWM attributes, which is harmless.
    pub fn apply_titlebar_colors(
        dark: bool,
        background: [u8; 3],
        foreground: [u8; 3],
        border: [u8; 3],
    ) -> bool {
        let title = wide(MAIN_WINDOW_TITLE);
        let Ok(hwnd) = (unsafe { FindWindowW(PCWSTR::null(), PCWSTR(title.as_ptr())) }) else {
            return false;
        };
        let dark_mode = u32::from(dark);
        let caption = colorref(background);
        let text = colorref(foreground);
        let edge = colorref(border);
        let size = std::mem::size_of::<u32>() as u32;
        unsafe {
            // Set the mode before the colours: changing it can otherwise reset
            // the caption colour on some Windows 11 builds.
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark_mode as *const u32 as *const c_void,
                size,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_CAPTION_COLOR,
                &caption as *const u32 as *const c_void,
                size,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_TEXT_COLOR,
                &text as *const u32 as *const c_void,
                size,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                &edge as *const u32 as *const c_void,
                size,
            );
        }
        true
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn hidden_flag_is_recognised() {
            let arg = |value: &str| value.to_string();
            assert!(start_hidden_from_args(vec![arg("app.exe"), arg("--autostart")]));
            assert!(start_hidden_from_args(vec![arg("app.exe"), arg("--hidden")]));
            assert!(!start_hidden_from_args(vec![arg("app.exe")]));
            assert!(!should_start_hidden(vec![arg("app.exe")], true));
            assert!(should_start_hidden(
                vec![arg("app.exe"), arg("--autostart")],
                true
            ));
            assert!(!should_start_hidden(
                vec![arg("app.exe"), arg("--autostart")],
                false
            ));
        }

        #[test]
        fn single_instance_name_is_stable() {
            assert_eq!(SINGLE_INSTANCE_NAME, "Local\\WindowsSmsBridge.Native.SingleInstance");
        }

        #[test]
        fn colorref_uses_blue_green_red_byte_order() {
            assert_eq!(colorref([0x12, 0x34, 0x56]), 0x0056_3412);
            assert_eq!(colorref([0x0B, 0x10, 0x0E]), 0x000E_100B);
            assert_eq!(colorref([0, 0, 0]), 0);
            assert_eq!(colorref([255, 255, 255]), 0x00FF_FFFF);
        }
    }
}

#[cfg(windows)]
pub use imp::*;
