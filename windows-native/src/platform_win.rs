//! Windows-only platform helpers for the native shell: single instance,
//! waking the existing window, and `--hidden` argument parsing.

#[cfg(windows)]
mod imp {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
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

    pub fn start_hidden_from_args<I: IntoIterator<Item = String>>(args: I) -> bool {
        args.into_iter().any(|arg| arg == "--hidden")
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn hidden_flag_is_recognised() {
            let args = vec!["app.exe".to_string(), "--hidden".to_string()];
            assert!(start_hidden_from_args(args));
            assert!(!start_hidden_from_args(vec!["app.exe".to_string()]));
        }

        #[test]
        fn single_instance_name_is_stable() {
            assert_eq!(SINGLE_INSTANCE_NAME, "Local\\WindowsSmsBridge.Native.SingleInstance");
        }
    }
}

#[cfg(windows)]
pub use imp::*;
