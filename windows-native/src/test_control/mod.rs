//! Opt-in test-control surface (`--test-mode`), compiled only with the
//! `test-control` Cargo feature. Default release builds do not contain this
//! module, do not open a port and reject `--test-mode` with exit code 64.

pub mod config;
pub mod protocol;
pub mod server;

pub use config::{ConfigError, TestConfig, TestLaunch};
pub use protocol::PROTOCOL;
