//! The seam between the toolkit-independent controller and the window shell.
//!
//! The egui binary implements this trait with its own window/tray/dialog
//! objects. Tests use [`NoPlatform`] (all methods have harmless defaults), so
//! the controller never needs a live desktop.

use std::path::{Path, PathBuf};

pub trait Platform: Send + Sync {
    fn show_main_window(&self) {}
    fn hide_main_window(&self) {}
    fn minimize_main_window(&self) {}
    fn toggle_maximize_main_window(&self) -> bool {
        false
    }
    fn is_main_window_maximized(&self) -> bool {
        false
    }
    /// Close from the UI's ✕ button after close-to-tray was evaluated by the
    /// controller: hide the window, or ask the process to exit.
    fn close_main_window(&self) {}
    fn quit_application(&self) {}
    fn set_ui_scale(&self, _scale: f64) {}
    fn refresh_tray(&self) {}

    /// Show the platform save dialog. `None` means the user cancelled.
    fn choose_export_path(&self, _suggested_name: &str) -> Option<PathBuf> {
        None
    }
    fn open_path(&self, _path: &Path) -> bool {
        false
    }
    fn open_external(&self, _url: &str) -> bool {
        false
    }
    fn reveal_in_folder(&self, _path: &Path) -> bool {
        false
    }

    /// Hand one new-SMS card to the toast window (M4 owns the actual window).
    fn push_toast(&self, _toast: crate::core::toast::NewToast) {}
}

/// Default no-op shell for controller tests.
#[derive(Default)]
pub struct NoPlatform;

impl Platform for NoPlatform {}

/// Single-instance guard and tray registration belong to the platform layer
/// too; these small traits keep their lifecycle out of the controller.
pub trait SingleInstance: Send + Sync {
    /// Return true when another instance already owns the lock and was woken.
    fn notify_existing_instance(&self) -> bool {
        false
    }
}

pub trait TrayHost: Send + Sync {
    fn install(&self) {}
    fn refresh(&self) {}
}
