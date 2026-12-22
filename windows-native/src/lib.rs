//! `windows-native` library: toolkit-independent core + controller for the
//! Windows SMS Bridge native client.
//!
//! There is deliberately no Tauri (or other webview) dependency here. The
//! binary (`src/main.rs`) owns the egui window; platform services sit behind
//! the traits in [`platform`].

pub mod controller;
pub mod core;
pub mod events;
pub mod platform;
pub mod platform_win;
pub mod query;
#[cfg(feature = "test-control")]
pub mod test_control;
pub mod ui;

pub use core::*;
