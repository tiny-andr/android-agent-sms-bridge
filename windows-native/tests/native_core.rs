//! Contract tests for the Tauri-free Controller methods that replace the old
//! 22 IPC commands. Anonymous synthetic data only.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{json, Map, Value};
use windows_native::controller::Controller;
use windows_native::core::store::Store;
use windows_native::events::recording_sink;
use windows_native::platform::Platform;

#[derive(Default)]
struct TestPlatform {
    calls: Mutex<Vec<String>>,
    export_path: Mutex<Option<PathBuf>>,
}

impl TestPlatform {
    fn take(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

impl Platform for TestPlatform {
    fn show_main_window(&self) {
        self.calls.lock().unwrap().push("show".into());
    }
    fn hide_main_window(&self) {
        self.calls.lock().unwrap().push("hide".into());
    }
    fn minimize_main_window(&self) {
        self.calls.lock().unwrap().push("minimize".into());
    }
    fn toggle_maximize_main_window(&self) -> bool {
        self.calls.lock().unwrap().push("toggle-maximize".into());
        true
    }
    fn is_main_window_maximized(&self) -> bool {
        self.calls.lock().unwrap().push("is-maximized".into());
        true
    }
    fn quit_application(&self) {
        self.calls.lock().unwrap().push("quit".into());
    }
    fn set_ui_scale(&self, scale: f64) {
        self.calls.lock().unwrap().push(format!("ui-scale:{scale}"));
    }
    fn refresh_tray(&self) {
        self.calls.lock().unwrap().push("refresh-tray".into());
    }
    fn choose_export_path(&self, _suggested_name: &str) -> Option<PathBuf> {
        self.export_path.lock().unwrap().clone()
    }
    fn open_path(&self, path: &Path) -> bool {
        self.calls.lock().unwrap().push(format!("open-path:{}", path.display()));
        true
    }
    fn open_external(&self, url: &str) -> bool {
        self.calls.lock().unwrap().push(format!("open-external:{url}"));
        true
    }
    fn reveal_in_folder(&self, path: &Path) -> bool {
        self.calls.lock().unwrap().push(format!("reveal:{}", path.display()));
        true
    }
    fn push_toast(&self, toast: windows_native::core::toast::NewToast) {
        self.calls.lock().unwrap().push(format!("toast:{}", toast.address));
    }
}

struct Fixture {
    controller: Controller,
    platform: Arc<TestPlatform>,
    log: Arc<Mutex<Vec<windows_native::events::AppEvent>>>,
    dir: PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "windows-native-native-core-{}-{}-{}",
            name,
            std::process::id(),
            windows_native::core::store::now_ms()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let store = Store::new(&dir);
        let (sink, log) = recording_sink();
        let platform = Arc::new(TestPlatform::default());
        let controller = Controller::new(dir.clone(), store, sink, platform.clone());
        Fixture {
            controller,
            platform,
            log,
            dir,
        }
    }

    fn add_phone(&self, name: &str) -> String {
        let phone = self
            .controller
            .state
            .store
            .lock()
            .unwrap()
            .add_phone(
                name,
                "http://127.0.0.1:9",
                "test-client",
                "test-token",
                "test-client",
                "",
                "",
            );
        phone["id"].as_str().unwrap().to_string()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn state_get_returns_the_legacy_snapshot_shape() {
    let f = Fixture::new("snapshot");
    let state = f.controller.state_get();
    for key in ["phones", "messages", "settings", "stats", "sync", "app"] {
        assert!(state.get(key).is_some(), "snapshot missing {key}");
    }
    assert_eq!(state["app"]["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(state["app"]["dataDir"], f.dir.to_string_lossy().as_ref());
    assert_eq!(state["stats"]["total"], 0);
    assert_eq!(state["sync"]["running"], false);
    assert!(state["app"]["update"].is_object());
    assert!(state["app"]["clientName"].is_string());
}

#[test]
fn ui_snapshot_has_no_messages_field_and_is_small() {
    let f = Fixture::new("ui-snapshot");
    let state = f.controller.ui_snapshot();
    for key in ["phones", "settings", "stats", "sync", "app"] {
        assert!(state.get(key).is_some(), "ui snapshot missing {key}");
    }
    assert!(
        state.get("messages").is_none(),
        "the resident snapshot must not carry message rows"
    );
    let text = serde_json::to_string(&state).unwrap();
    assert!(text.len() < 4096, "ui snapshot should stay tiny, got {}", text.len());
}

#[test]
fn settings_set_updates_store_emits_the_event_and_scales_the_window() {
    let f = Fixture::new("settings");
    let mut patch = Map::new();
    patch.insert("uiScale".into(), json!(1.25));
    patch.insert("syncIntervalMin".into(), json!(5.0));
    let next = f.controller.settings_set(patch).unwrap();
    assert_eq!(next["uiScale"], 1.25);
    assert_eq!(next["syncIntervalMin"], 5.0);
    assert_eq!(
        f.controller
            .state
            .store
            .lock()
            .unwrap()
            .setting_num("uiScale", 1.1),
        1.25
    );
    assert!(f
        .log
        .lock()
        .unwrap()
        .iter()
        .any(|e| e.name == "settings:update" && e.payload["uiScale"] == 1.25));
    assert!(f.platform.take().contains(&"ui-scale:1.25".to_string()));
}

#[test]
fn messages_seen_and_messages_clear_round_trip_through_the_controller() {
    let f = Fixture::new("messages");
    let phone_id = f.add_phone("Test phone");
    {
        let mut store = f.controller.state.store.lock().unwrap();
        store.upsert_messages(
            &phone_id,
            &[json!({
                "id": 101,
                "address": "10086",
                "body": "hello",
                "date": 1_700_000_000_000i64,
                "type": 1,
                "read": false,
                "slot": 0,
                "subId": 0,
                "carrier": "",
                "simNumber": 0
            })],
        );
    }
    let snapshot = f.controller.snapshot();
    assert_eq!(snapshot["stats"]["total"], 1);
    assert_eq!(snapshot["messages"][0]["address"], "10086");
    assert_eq!(snapshot["messages"][0]["body"], "hello");
    assert!(snapshot["messages"][0].get("phoneId").is_some());

    assert_eq!(f.controller.messages_seen("10086").unwrap(), 1);
    assert_eq!(f.controller.messages_seen("10086").unwrap(), 0);
    let cleared = f.controller.messages_clear(None).unwrap();
    assert_eq!(cleared["stats"]["total"], 0);
}

#[test]
fn phone_rename_and_remove_update_the_snapshot() {
    let f = Fixture::new("phones");
    let id = f.add_phone("Old name");
    let renamed = f.controller.phone_rename(&id, "New name").unwrap();
    assert_eq!(renamed["name"], "New name");
    let phones = f.controller.phone_remove(&id).unwrap();
    assert_eq!(phones.as_array().unwrap().len(), 0);
    assert_eq!(f.controller.snapshot()["phones"].as_array().unwrap().len(), 0);
}

#[test]
fn window_methods_delegate_to_the_platform_and_close_respects_close_to_tray() {
    let f = Fixture::new("window");
    f.controller.window_minimize();
    assert!(f.controller.window_toggle_maximize());
    assert!(f.controller.window_is_maximized());
    assert!(f.platform.take().contains(&"minimize".to_string()));
    assert!(f.platform.take().contains(&"toggle-maximize".to_string()));

    f.controller.window_close();
    assert!(f.platform.take().contains(&"hide".to_string()));
    {
        let mut store = f.controller.state.store.lock().unwrap();
        let mut patch = Map::new();
        patch.insert("closeToTray".into(), json!(false));
        store.update_settings(&patch);
    }
    f.controller.window_close();
    assert!(f.platform.take().contains(&"quit".to_string()));
    assert!(f.controller.state.quitting.load(std::sync::atomic::Ordering::SeqCst));
}

#[test]
fn shell_helpers_go_through_the_platform_and_guard_external_urls() {
    let f = Fixture::new("shell");
    assert!(f.controller.app_open_data_dir().unwrap());
    assert_eq!(f.controller.app_open_external("file:///etc/passwd").unwrap(), false);
    assert_eq!(f.controller.app_open_external("https://example.com/x").unwrap(), true);
    assert!(f.controller.app_reveal_config().unwrap());
    let calls = f.platform.take();
    assert!(calls.iter().any(|c| c.starts_with("open-path:")));
    assert!(calls.contains(&"open-external:https://example.com/x".to_string()));
    assert!(!calls.iter().any(|c| c.contains("file:///etc/passwd")));
    assert!(calls.iter().any(|c| c.ends_with("config.json")));
}

#[test]
fn messages_export_uses_the_platform_save_dialog_and_writes_the_csv() {
    let f = Fixture::new("export");
    let phone_id = f.add_phone("Export phone");
    {
        let mut store = f.controller.state.store.lock().unwrap();
        store.upsert_messages(
            &phone_id,
            &[json!({
                "id": 7,
                "address": "10010",
                "body": "export me",
                "date": 1_700_000_000_000i64,
                "type": 1,
                "read": false
            })],
        );
    }
    // Cancelled dialog: the legacy `{saved:false}` result and no file.
    assert_eq!(f.controller.messages_export(None).unwrap(), json!({ "saved": false }));

    let target = f.dir.join("out.csv");
    *f.platform.export_path.lock().unwrap() = Some(target.clone());
    let result: Value = f.controller.messages_export(None).unwrap();
    assert_eq!(result["saved"], true);
    assert_eq!(result["count"], 1);
    assert_eq!(result["filePath"], target.to_string_lossy().as_ref());
    let content = std::fs::read_to_string(&target).unwrap();
    assert!(content.contains("export me"));
}
