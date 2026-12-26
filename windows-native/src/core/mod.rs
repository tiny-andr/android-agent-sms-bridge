//! Native-core business logic, carried over from `windows-rust/src` without
//! the Tauri application shell.
//!
//! These modules own the on-disk store, the phone protocol, sync, updates,
//! i18n, DPAPI and small Windows helpers. Nothing here depends on a UI
//! toolkit; the controller composes them and the platform shell owns windows.

pub mod autostart;
pub mod demo;
pub mod dpapi;
pub mod export;
pub mod i18n;
pub mod migrate;
pub mod release_identity;
pub mod shell_ops;
pub mod smsbridge;
pub mod store;
pub mod sync;
pub mod toast;
pub mod updater;

pub const APP_NAME: &str = "Windows SMS Bridge";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
