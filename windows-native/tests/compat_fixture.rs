//! M5 compatibility: legacy `messages.json` ↔ typed Store round trip.
//!
//! Uses an anonymous synthetic fixture (no real messages) and compares every
//! message field from the old JSON schema, including after a write/reload.

use std::path::PathBuf;
use serde_json::Value;
use windows_native::core::store::Store;

const FIELDS: [&str; 11] = [
    "id",
    "address",
    "body",
    "date",
    "type",
    "slot",
    "subId",
    "carrier",
    "simNumber",
    "read",
    "seen",
];

struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn fixture_dir(tag: &str) -> TempDir {
    let dir = std::env::temp_dir().join(format!(
        "windows-native-compat-{tag}-{}-{}",
        std::process::id(),
        windows_native::core::store::now_ms()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    TempDir(dir)
}

#[test]
fn legacy_messages_fields_survive_typed_store_round_trip() {
    let tmp = fixture_dir("roundtrip");
    let legacy: Value =
        serde_json::from_str(include_str!("fixtures/compat_legacy_messages.json")).unwrap();
    std::fs::write(
        tmp.0.join("messages.json"),
        serde_json::to_string(&legacy).unwrap(),
    )
    .unwrap();

    let mut store = Store::new(&tmp.0);
    for phone in ["p-1", "p-2"] {
        let got = store.messages_of(phone);
        let want = legacy["messages"][phone].as_array().unwrap();
        assert_eq!(got.len(), want.len());
        for (g, w) in got.iter().zip(want) {
            for key in FIELDS {
                assert_eq!(g[key], w[key], "{phone} field {key}");
            }
            assert_eq!(g.as_object().unwrap().len(), w.as_object().unwrap().len());
        }
    }

    // A write path (mark_seen ↔ JSON rewrite/reload) must not lose any field.
    assert_eq!(store.mark_seen("10086"), 1);
    drop(store);
    let store = Store::new(&tmp.0);
    let after = store.messages_of("p-1");
    assert_eq!(after[0]["seen"], true);
    assert_eq!(after[0]["body"], legacy["messages"]["p-1"][0]["body"]);
    assert_eq!(after[1], legacy["messages"]["p-1"][1]);
    assert_eq!(store.all_messages().len(), 3);
    let with_phone = store
        .all_messages()
        .into_iter()
        .find(|m| m["id"] == 201)
        .unwrap();
    assert_eq!(with_phone["phoneId"], "p-2");
}

#[test]
fn data_dir_keeps_appdata_name_and_env_override() {
    let old = std::env::var_os("SMSGLASS_DATA_DIR");
    std::env::remove_var("SMSGLASS_DATA_DIR");
    let appdata = std::path::Path::new("C:/Users/x/AppData/Roaming");
    assert_eq!(
        windows_native::controller::resolve_data_dir(appdata),
        appdata.join("Windows SMS Bridge")
    );

    std::env::set_var("SMSGLASS_DATA_DIR", " C:\\temp\\smsdata ");
    assert_eq!(
        windows_native::controller::resolve_data_dir(appdata),
        PathBuf::from("C:\\temp\\smsdata")
    );
    match old {
        Some(v) => std::env::set_var("SMSGLASS_DATA_DIR", v),
        None => std::env::remove_var("SMSGLASS_DATA_DIR"),
    }
}
