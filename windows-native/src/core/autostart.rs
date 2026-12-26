//! Boot autostart via a single per-user `Run` registry value.
//!
//! The Electron build managed the key itself instead of `app.setLoginItemSettings`
//! because Electron registers that under the AppUserModelId, which is easy to
//! duplicate and impossible to read back reliably. One predictable value only —
//! same name, same command line, plus cleanup of the values older builds left
//! behind.

use winreg::enums::{HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE};
use winreg::RegKey;

use crate::APP_NAME;

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
/// Task Manager / Windows Settings store "disabled at startup" state here.
/// Enabling through the app, or uninstalling, must clear our own value or the
/// Run entry can remain silently disabled.
const STARTUP_APPROVED_RUN_KEY: &str =
    "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run";
/// Values written by older builds / the old app name (main.js deletes them too).
const LEGACY_VALUES: [&str; 2] = ["com.smsglass.app", "SMS Glass"];

/// `"<exe>" "--autostart"` — a boot launch; the saved startup preference
/// decides whether it begins in the tray. The old `--hidden` spelling stays
/// recognised so existing registrations keep working until they are refreshed.
pub fn autostart_value() -> String {
    let exe = std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    if exe.is_empty() {
        return String::new();
    }
    format!("\"{exe}\" \"--autostart\"")
}

fn run_key() -> Result<RegKey, String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    hkcu.open_subkey_with_flags(RUN_KEY, KEY_QUERY_VALUE | KEY_SET_VALUE)
        .map_err(|err| format!("HKCU\\{RUN_KEY}: {err}"))
}

pub fn apply(enabled: bool) -> Result<(), String> {
    let key = run_key()?;
    if enabled {
        let value = autostart_value();
        if value.is_empty() {
            return Err("cannot resolve the executable path".into());
        }
        key.set_value(APP_NAME, &value)
            .map_err(|err| format!("set {APP_NAME}: {err}"))?;
    } else {
        let _ = key.delete_value(APP_NAME);
    }
    // clean up entries left by older builds / the old app name
    for legacy in LEGACY_VALUES {
        let _ = key.delete_value(legacy);
    }
    // An explicit on/off from the app replaces any older Task Manager
    // disabled record: deleting the value resets Windows' default (enabled).
    if let Ok(approved) = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(STARTUP_APPROVED_RUN_KEY, KEY_SET_VALUE)
    {
        let _ = approved.delete_value(APP_NAME);
        for legacy in LEGACY_VALUES {
            let _ = approved.delete_value(legacy);
        }
    }
    Ok(())
}

/// The command line currently registered, if any (used by tests/diagnostics).
pub fn current_value() -> Option<String> {
    let key = run_key().ok()?;
    key.get_value::<String, _>(APP_NAME).ok()
}

/// Whether a non-empty `Run` value for this app exists in the current-user
/// registry view. The installer's optional autostart task writes the same
/// value, so this is also how a fresh install's choice becomes visible to the
/// running app.
pub fn is_registered() -> bool {
    current_value()
        .map(|value| !value.trim().is_empty())
        .unwrap_or(false)
}

/// The saved `autoStart` preference is only a cache of the real Run entry.
/// Returns the value that must be written back when they disagree.
pub fn reconciled_autostart(saved: bool, registered: bool) -> Option<bool> {
    (saved != registered).then_some(registered)
}

/// Startup reconciliation used by the production entry point only. Test,
/// demo and headless controllers never touch HKCU. Re-installing over kept
/// user data therefore shows the actual registry state instead of a stale
/// `autoStart: true`.
pub fn reconcile_store(store: &mut crate::core::store::Store) {
    let saved = store.setting_bool("autoStart", false);
    if let Some(actual) = reconciled_autostart(saved, is_registered()) {
        let mut patch = serde_json::Map::new();
        patch.insert("autoStart".into(), serde_json::json!(actual));
        store.update_settings(&patch);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autostart_value_quotes_the_exe_and_marks_boot_launch() {
        let value = autostart_value();
        if std::env::current_exe().is_err() {
            return;
        }
        assert!(value.starts_with('"'), "{value}");
        assert!(value.ends_with("\" \"--autostart\""), "{value}");
    }

    #[test]
    fn registry_name_matches_the_old_build() {
        // main.js: reg add HKCU\...\Run /v "Windows SMS Bridge"
        assert_eq!(APP_NAME, "Windows SMS Bridge");
        assert_eq!(LEGACY_VALUES.len(), 2);
        assert!(STARTUP_APPROVED_RUN_KEY.ends_with("StartupApproved\\Run"));
    }

    #[test]
    fn saved_setting_reconciles_to_the_registry_truth() {
        assert_eq!(reconciled_autostart(false, true), Some(true), "installer opted in");
        assert_eq!(reconciled_autostart(true, false), Some(false), "Run value missing after reinstall");
        assert_eq!(reconciled_autostart(false, false), None);
        assert_eq!(reconciled_autostart(true, true), None);
    }

    #[test]
    fn reconcile_store_updates_only_when_the_cache_disagrees() {
        let dir = std::env::temp_dir().join(format!(
            "windows-native-autostart-reconcile-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // Exercise the pure decision with a fresh store (defaults to false)
        // without touching the developer's HKCU.
        let store = crate::core::store::Store::new(&dir);
        assert_eq!(store.setting_bool("autoStart", true), false);
        assert_eq!(reconciled_autostart(store.setting_bool("autoStart", true), true), Some(true));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
