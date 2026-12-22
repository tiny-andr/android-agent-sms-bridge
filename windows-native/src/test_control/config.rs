//! Launch configuration for the opt-in test-control surface.
//!
//! Only `--test-mode` turns any of this on. Without the flag the environment is
//! never read and the launch plan is [`TestLaunch::Production`].

use std::collections::HashMap;
use std::fmt;
use std::path::{Component, Path, PathBuf};

/// Fixed stderr code / exit status contract (see docs/testing.md).
pub const BAD_CONFIG_CODE: &str = "bad_test_config";
pub const BAD_CONFIG_EXIT: i32 = 2;
pub const UNAVAILABLE_CODE: &str = "test_control_unavailable";
pub const UNAVAILABLE_EXIT: i32 = 64;
pub const BIND_FAILED_CODE: &str = "test_control_bind_failed";
pub const BIND_FAILED_EXIT: i32 = 3;

pub const TEST_MODE_FLAG: &str = "--test-mode";
pub const ENV_TOKEN: &str = "SMSBRIDGE_TEST_TOKEN";
pub const ENV_PORT: &str = "SMSBRIDGE_TEST_PORT";
pub const ENV_DATA_DIR: &str = "SMSBRIDGE_TEST_DATA_DIR";
/// Deliberately never consulted by test mode; documented here so the rule is
/// visible next to the variables test mode does read.
pub const PRODUCTION_DATA_DIR_ENV: &str = "SMSGLASS_DATA_DIR";

const TOKEN_HEX_LEN: usize = 64;
const PORT_MIN: u32 = 1024;
const PORT_MAX: u32 = 65535;
const PRODUCTION_DIR_NAME: &str = "Windows SMS Bridge";

/// A validation failure. Carries only a fixed code and exit status — never the
/// rejected value, so printing it can never echo a token or a path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigError {
    pub code: &'static str,
    pub exit_code: i32,
}

impl ConfigError {
    fn bad_config() -> Self {
        Self {
            code: BAD_CONFIG_CODE,
            exit_code: BAD_CONFIG_EXIT,
        }
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code)
    }
}

impl std::error::Error for ConfigError {}

/// Validated test-mode configuration. The token is normalized to lowercase
/// hex and never appears in `Debug` output.
#[derive(Clone, PartialEq, Eq)]
pub struct TestConfig {
    token: String,
    pub port: u16,
    pub data_dir: PathBuf,
}

impl fmt::Debug for TestConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TestConfig")
            .field("token", &"<redacted>")
            .field("port", &self.port)
            .field("data_dir", &self.data_dir)
            .finish()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TestLaunch {
    Production,
    Test(TestConfig),
}

impl TestLaunch {
    pub fn is_test(&self) -> bool {
        matches!(self, TestLaunch::Test(_))
    }
}

impl TestConfig {
    /// Parse the launch plan from program arguments and an explicit environment.
    ///
    /// `--test-mode` absent => [`TestLaunch::Production`] and the environment is
    /// ignored completely. Present => token, port and data dir must all be
    /// valid or a fixed [`BAD_CONFIG_CODE`] / exit 2 error is returned.
    pub fn from_parts(
        args: &[String],
        env: &HashMap<String, String>,
    ) -> Result<TestLaunch, ConfigError> {
        if !args.iter().any(|a| a == TEST_MODE_FLAG) {
            return Ok(TestLaunch::Production);
        }
        let token = parse_token(env.get(ENV_TOKEN))?;
        let port = parse_port(env.get(ENV_PORT))?;
        let data_dir = parse_data_dir(env.get(ENV_DATA_DIR), env.get("APPDATA"))?;
        Ok(TestLaunch::Test(TestConfig {
            token,
            port,
            data_dir,
        }))
    }

    /// Convenience wrapper reading the real process arguments and environment.
    pub fn from_process() -> Result<TestLaunch, ConfigError> {
        let args: Vec<String> = std::env::args().collect();
        let env: HashMap<String, String> = std::env::vars().collect();
        Self::from_parts(&args, &env)
    }

    /// Normalized (lowercase) test token for the loopback server. Callers must
    /// never log or echo this value.
    pub fn token(&self) -> &str {
        &self.token
    }

    /// Constant-time comparison against a presented lowercase/uppercase token.
    pub fn token_matches(&self, candidate: Option<&str>) -> bool {
        let expected = self.token.as_bytes();
        let Some(candidate) = candidate else {
            // Burn a comparison so a missing header is not measurably cheaper.
            let _ = constant_time_eq(expected, expected);
            return false;
        };
        let lower = candidate.to_ascii_lowercase();
        let presented = lower.as_bytes();
        if presented.len() != expected.len() {
            let _ = constant_time_eq(expected, expected);
            return false;
        }
        constant_time_eq(expected, presented)
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for i in 0..a.len() {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

fn parse_token(raw: Option<&String>) -> Result<String, ConfigError> {
    let raw = raw.ok_or_else(ConfigError::bad_config)?;
    if raw.len() != TOKEN_HEX_LEN || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(ConfigError::bad_config());
    }
    Ok(raw.to_ascii_lowercase())
}

fn parse_port(raw: Option<&String>) -> Result<u16, ConfigError> {
    let raw = raw.ok_or_else(ConfigError::bad_config)?;
    if raw.is_empty() || raw.len() > 5 || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ConfigError::bad_config());
    }
    let value: u32 = raw.parse().map_err(|_| ConfigError::bad_config())?;
    if !(PORT_MIN..=PORT_MAX).contains(&value) {
        return Err(ConfigError::bad_config());
    }
    Ok(value as u16)
}

fn parse_data_dir(raw: Option<&String>, appdata: Option<&String>) -> Result<PathBuf, ConfigError> {
    let raw = raw.ok_or_else(ConfigError::bad_config)?;
    if raw.trim().is_empty() {
        return Err(ConfigError::bad_config());
    }
    let path = Path::new(raw);
    if !path.is_absolute() {
        return Err(ConfigError::bad_config());
    }
    let normalized = normalize_components(path);
    // `%APPDATA%\Windows SMS Bridge` is the production directory. Reject it
    // and every descendant; a sibling that merely shares the prefix is fine.
    if let Some(appdata) = appdata.filter(|a| !a.trim().is_empty()) {
        let production = Path::new(appdata).join(PRODUCTION_DIR_NAME);
        let production_norm = normalize_components(&production);
        if !production_norm.is_empty()
            && normalized.len() >= production_norm.len()
            && normalized[..production_norm.len()] == production_norm[..]
        {
            return Err(ConfigError::bad_config());
        }
    }
    Ok(path.to_path_buf())
}

/// Lexical, case-insensitive normalization for containment checks only.
fn normalize_components(path: &Path) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for comp in path.components() {
        match comp {
            Component::Prefix(p) => out.push(p.as_os_str().to_string_lossy().to_lowercase()),
            Component::RootDir => {}
            Component::CurDir => {}
            Component::ParentDir => {
                // Never pop the drive/UNC prefix itself.
                if out.len() > 1 {
                    out.pop();
                }
            }
            Component::Normal(part) => out.push(part.to_string_lossy().to_lowercase()),
        }
    }
    out
}

/// Pick the data directory for a parsed launch plan. Production keeps the
/// normal behavior (`SMSGLASS_DATA_DIR` override, else
/// `%APPDATA%\Windows SMS Bridge`); test mode uses ONLY the validated test dir
/// from its config and ignores every production data-dir knob.
pub fn data_dir_for_launch(
    launch: &TestLaunch,
    app_data: &Path,
    env: &HashMap<String, String>,
) -> PathBuf {
    match launch {
        TestLaunch::Test(cfg) => cfg.data_dir.clone(),
        TestLaunch::Production => {
            if let Some(dir) = env.get(PRODUCTION_DATA_DIR_ENV) {
                let dir = dir.trim();
                if !dir.is_empty() {
                    return PathBuf::from(dir);
                }
            }
            app_data.join(PRODUCTION_DIR_NAME)
        }
    }
}

/// Pure guard used by builds without the `test-control` feature: `--test-mode`
/// maps to the fixed exit code 64; anything else stays on the production path.
pub fn disabled_test_mode_exit(args: &[String]) -> Option<i32> {
    args.iter()
        .any(|a| a == TEST_MODE_FLAG)
        .then_some(UNAVAILABLE_EXIT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalization_handles_dot_and_dotdot() {
        assert_eq!(
            normalize_components(Path::new("C:\\Users\\X\\AppData\\..\\Roaming\\Y")),
            vec!["c:", "users", "x", "roaming", "y"]
        );
        assert_eq!(
            normalize_components(Path::new("C:\\..\\..\\x")),
            vec!["c:", "x"]
        );
    }
}
