//! Contract tests for the opt-in Windows test-control surface (config, token,
//! data-dir isolation, launch plan). Only compiled with the `test-control`
//! feature; the default build has no `test_control` module at all.

#![cfg(feature = "test-control")]

use std::collections::HashMap;

use windows_native::test_control::config::{TestConfig, TestLaunch};
use windows_native::test_control::PROTOCOL;

const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const APPDATA: &str = "C:\\Users\\x\\AppData\\Roaming";
const TEST_DIR: &str = "C:\\Temp\\smsbridge-test-dir";

fn mkargs(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn env(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn valid_env() -> HashMap<String, String> {
    env(&[
        ("APPDATA", APPDATA),
        ("SMSBRIDGE_TEST_TOKEN", TOKEN),
        ("SMSBRIDGE_TEST_PORT", "18080"),
        ("SMSBRIDGE_TEST_DATA_DIR", TEST_DIR),
    ])
}

fn expect_test(args: &[&str], env: &HashMap<String, String>) -> TestConfig {
    match TestConfig::from_parts(&mkargs(args), env) {
        Ok(TestLaunch::Test(cfg)) => cfg,
        other => panic!("expected TestLaunch::Test, got {other:?}"),
    }
}

fn expect_error(args: &[&str], env: &HashMap<String, String>) -> (&'static str, i32) {
    match TestConfig::from_parts(&mkargs(args), env) {
        Err(err) => (err.code, err.exit_code),
        other => panic!("expected config error, got {other:?}"),
    }
}

#[test]
fn protocol_constant_is_versioned() {
    assert_eq!(PROTOCOL, "smsbridge-test/1");
}

#[test]
fn no_flag_is_production_plan() {
    let launch = TestConfig::from_parts(&mkargs(&["windows-native.exe"]), &valid_env()).unwrap();
    assert!(matches!(launch, TestLaunch::Production));
}

#[test]
fn no_flag_ignores_test_env() {
    // Garbage test env without --test-mode must not fail or be read at all.
    let garbage = env(&[
        ("APPDATA", APPDATA),
        ("SMSBRIDGE_TEST_TOKEN", "not-a-token"),
        ("SMSBRIDGE_TEST_PORT", "not-a-port"),
        ("SMSBRIDGE_TEST_DATA_DIR", "relative"),
    ]);
    let launch = TestConfig::from_parts(&mkargs(&["windows-native.exe", "--other"]), &garbage).unwrap();
    assert!(matches!(launch, TestLaunch::Production));
}

#[test]
fn missing_or_non_hex_token_is_bad_config() {
    let cases: Vec<(&str, Option<&str>)> = vec![
        ("missing", None),
        ("empty", Some("")),
        ("short", Some("0123456789abcdef")),
        ("63 chars", Some(&TOKEN[..63])),
        ("65 chars", Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0")),
        ("non-hex", Some("zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz")),
        ("inner space", Some("0123456789abcdef 123456789abcdef0123456789abcdef0123456789abcdef01")),
    ];
    let mut seen: Option<String> = None;
    let _ = &mut seen;
    for (label, token) in cases {
        let mut e = valid_env();
        e.remove("SMSBRIDGE_TEST_TOKEN");
        if let Some(t) = token {
            e.insert("SMSBRIDGE_TEST_TOKEN".into(), t.to_string());
        }
        let (code, exit) = expect_error(&["windows-native.exe", "--test-mode"], &e);
        assert_eq!(code, "bad_test_config", "case {label}");
        assert_eq!(exit, 2, "case {label}");
        // The error surface itself must never carry the rejected value.
        if let Some(t) = token {
            let err = TestConfig::from_parts(&mkargs(&["windows-native.exe", "--test-mode"]), &e).unwrap_err();
            let rendered = format!("{:?} {}", err, err.code);
            assert!(!rendered.contains(t) || t.is_empty(), "error leaked token in case {label}");
        }
    }
}

#[test]
fn debug_never_contains_token() {
    let cfg = expect_test(&["windows-native.exe", "--test-mode"], &valid_env());
    let dbg = format!("{:?}", cfg);
    assert!(!dbg.contains(TOKEN), "Debug leaked the token: {dbg}");
    let launch = TestLaunch::Test(cfg);
    let dbg_launch = format!("{:?}", launch);
    assert!(!dbg_launch.contains(TOKEN), "Debug leaked the token: {dbg_launch}");
    assert!(!dbg_launch.contains(&TOKEN.to_uppercase()), "Debug leaked uppercased token");
}

#[test]
fn port_must_be_1024_to_65535() {
    for bad in ["0", "80", "1023", "65536", "70000", "abc", "-1", "+8080", " 8080", "8080 ", "8080.0", ""] {
        let mut e = valid_env();
        e.insert("SMSBRIDGE_TEST_PORT".into(), bad.to_string());
        let (code, exit) = expect_error(&["windows-native.exe", "--test-mode"], &e);
        assert_eq!(code, "bad_test_config", "port {bad:?}");
        assert_eq!(exit, 2, "port {bad:?}");
    }
    let mut e = valid_env();
    e.remove("SMSBRIDGE_TEST_PORT");
    assert_eq!(
        expect_error(&["windows-native.exe", "--test-mode"], &e),
        ("bad_test_config", 2)
    );
    for good in [("1024", 1024u16), ("65535", 65535), ("8787", 8787)] {
        let mut e = valid_env();
        e.insert("SMSBRIDGE_TEST_PORT".into(), good.0.to_string());
        let cfg = expect_test(&["windows-native.exe", "--test-mode"], &e);
        assert_eq!(cfg.port, good.1, "port {}", good.0);
    }
}

#[test]
fn production_data_dir_and_child_are_rejected() {
    let prod = format!("{APPDATA}\\Windows SMS Bridge");
    let rejected = [
        prod.clone(),
        format!("{prod}\\sub"),
        format!("{prod}\\nested\\deeper"),
        prod.to_lowercase(),
        format!("{}\\Sub", prod.to_lowercase()),
        format!("{prod}\\"),
    ];
    for dir in rejected {
        let mut e = valid_env();
        e.insert("SMSBRIDGE_TEST_DATA_DIR".into(), dir.clone());
        let (code, exit) = expect_error(&["windows-native.exe", "--test-mode"], &e);
        assert_eq!(code, "bad_test_config", "dir {dir:?}");
        assert_eq!(exit, 2, "dir {dir:?}");
    }
    // Missing, relative or empty data dir is a config error too.
    for bad in [None, Some(""), Some("relative\\dir"), Some(".\\test")] {
        let mut e = valid_env();
        e.remove("SMSBRIDGE_TEST_DATA_DIR");
        if let Some(d) = bad {
            e.insert("SMSBRIDGE_TEST_DATA_DIR".into(), d.to_string());
        }
        assert_eq!(
            expect_error(&["windows-native.exe", "--test-mode"], &e),
            ("bad_test_config", 2),
            "data dir {bad:?}"
        );
    }
    // A sibling directory that merely shares the prefix is fine.
    for ok in [
        format!("{APPDATA}\\Windows SMS Bridge Test"),
        format!("{APPDATA}\\Other\\test-data"),
        format!("{prod}\\..\\Other"),
        TEST_DIR.to_string(),
    ] {
        let mut e = valid_env();
        e.insert("SMSBRIDGE_TEST_DATA_DIR".into(), ok.clone());
        let cfg = expect_test(&["windows-native.exe", "--test-mode"], &e);
        assert!(!cfg.data_dir.as_os_str().is_empty(), "dir {ok:?}");
    }
}

#[test]
fn test_mode_plan_uses_config_data_dir() {
    // SMSGLASS_DATA_DIR is the production override and must never steer test mode.
    let mut e = valid_env();
    e.insert("SMSGLASS_DATA_DIR".into(), "C:\\Elsewhere\\production-data".into());
    let launch = TestConfig::from_parts(&mkargs(&["windows-native.exe", "--test-mode"]), &e).unwrap();
    let cfg = match &launch {
        TestLaunch::Test(cfg) => cfg.clone(),
        other => panic!("expected test plan, got {other:?}"),
    };
    assert_eq!(cfg.data_dir.to_string_lossy(), TEST_DIR);
    let chosen = windows_native::test_control::config::data_dir_for_launch(
        &launch,
        std::path::Path::new("C:\\Users\\x\\AppData\\Roaming"),
        &e,
    );
    assert_eq!(chosen.to_string_lossy(), TEST_DIR);
    assert_ne!(chosen.to_string_lossy(), "C:\\Elsewhere\\production-data");

    // Production plan still honors SMSGLASS_DATA_DIR / appdata exactly as before.
    let prod_launch = TestConfig::from_parts(&mkargs(&["windows-native.exe"]), &e).unwrap();
    let prod_dir = windows_native::test_control::config::data_dir_for_launch(
        &prod_launch,
        std::path::Path::new("C:\\Users\\x\\AppData\\Roaming"),
        &e,
    );
    assert_eq!(prod_dir.to_string_lossy(), "C:\\Elsewhere\\production-data");
    let mut clean = valid_env();
    clean.remove("SMSGLASS_DATA_DIR");
    let prod_plain = windows_native::test_control::config::data_dir_for_launch(
        &prod_launch,
        std::path::Path::new("C:\\Users\\x\\AppData\\Roaming"),
        &clean,
    );
    assert_eq!(prod_plain.to_string_lossy(), "C:\\Users\\x\\AppData\\Roaming\\Windows SMS Bridge");
}

#[test]
fn feature_absent_guard_returns_64() {
    assert_eq!(
        windows_native::ui::test_mode_unavailable_guard(&mkargs(&["windows-native.exe", "--test-mode"])),
        Some(64)
    );
    assert_eq!(
        windows_native::ui::test_mode_unavailable_guard(&mkargs(&["windows-native.exe"])),
        None
    );
    assert_eq!(
        windows_native::ui::test_mode_unavailable_guard(&mkargs(&["windows-native.exe", "--other"])),
        None
    );
    assert_eq!(
        windows_native::ui::TEST_CONTROL_UNAVAILABLE_MESSAGE,
        "smsbridge: test_control_unavailable"
    );
}

#[test]
fn token_compare_accepts_upper_and_lower_hex() {
    let cfg = expect_test(&["windows-native.exe", "--test-mode"], &valid_env());
    assert!(cfg.token_matches(Some(TOKEN)));
    assert!(cfg.token_matches(Some(&TOKEN.to_uppercase())));
    let mixed: String = TOKEN
        .chars()
        .enumerate()
        .map(|(i, c)| if i % 2 == 0 { c.to_ascii_uppercase() } else { c })
        .collect();
    assert!(cfg.token_matches(Some(&mixed)));
    assert!(!cfg.token_matches(None));
    assert!(!cfg.token_matches(Some("")));
    assert!(!cfg.token_matches(Some(&TOKEN[..63])));
    assert!(!cfg.token_matches(Some(&format!("{TOKEN}0"))));
    let wrong = format!("{}1", &TOKEN[..63]);
    let wrong = if TOKEN.ends_with('1') {
        format!("{}2", &TOKEN[..63])
    } else {
        wrong
    };
    assert!(!cfg.token_matches(Some(&wrong)));

    // Uppercase configured token is normalized so the wire form stays lowercase-insensitive.
    let mut e = valid_env();
    e.insert("SMSBRIDGE_TEST_TOKEN".into(), TOKEN.to_uppercase());
    let cfg = expect_test(&["windows-native.exe", "--test-mode"], &e);
    assert!(cfg.token_matches(Some(TOKEN)));
    assert!(cfg.token_matches(Some(&TOKEN.to_uppercase())));
}
