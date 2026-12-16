//! Windows-only platform helpers for the native shell: single instance,
//! waking the existing window, and `--hidden` argument parsing.

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR,
        DWMWA_USE_IMMERSIVE_DARK_MODE,
    };
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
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
