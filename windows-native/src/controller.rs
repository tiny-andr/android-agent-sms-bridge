//! Tauri-free application controller.
//!
//! Every former `#[tauri::command]` is an ordinary method here. The controller
//! owns the same state the old `app.rs` did; the only outside touches are the
//! [`EventSink`] callback and the small [`Platform`] trait implemented by the
//! native window shell.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Map, Value};

use crate::core::export;
use crate::core::i18n::{self, t};
use crate::core::smsbridge::{self, BridgeError};
use crate::core::store::{now_ms, Store};
use crate::core::sync::{sync_phone, SyncOptions, SyncOutcome, SyncProgress};
use crate::core::updater::{self, UpdateAsset};
use crate::events::{no_sink, AppEvent, EventSink};
use crate::platform::{NoPlatform, Platform};
use crate::query::{
    ConversationPage, MessagePage, SimOption, ViewCounts, ViewFilter,
};

/// `snapshot()` sends at most this many cached messages to the renderer.
/// Kept during the controller port; the paged query replaces it in M2.
pub const MAX_SNAPSHOT_MESSAGES: usize = 20000;

// --------------------------------------------------------------------- state

#[derive(Default)]
pub struct SyncState {
    pub running: bool,
    pub last_at: i64,
    pub last_summary: Option<Value>,
    pub errors: Vec<Value>,
}

#[derive(Default)]
pub struct UpdateState {
    pub available: bool,
    pub version: String,
    pub notes: String,
    pub checking: bool,
    pub applying: bool,
    pub installing: bool,
    pub progress: Option<(u64, u64)>,
    pub error: String,
}

pub struct AppState {
    pub data_dir: PathBuf,
    pub store: Mutex<Store>,
    pub quitting: AtomicBool,
    pub maximized: AtomicBool,
    pub last_clipboard_text: Mutex<Option<String>>,
    pub sync: Mutex<SyncState>,
    pub update: Mutex<UpdateState>,
    pub update_asset: Mutex<Option<UpdateAsset>>,
    /// Held while the updater is streaming bytes to `<name>.part`. quit()
    /// sets `quitting` first, then waits here, so an in-flight download sees
    /// the cancellation between chunks and removes its partial file before the
    /// process closes. Self-upgrade releases this guard before calling quit().
    update_io: Mutex<()>,
    /// One in-flight sync per phone, de-duplicated like the JS `inflight` map.
    inflight: Mutex<HashMap<String, Arc<Mutex<Option<Result<SyncOutcome, String>>>>>>,
    pub export_seq: AtomicUsize,
    /// `--demo` only: every phone/update network path refuses before any I/O.
    pub offline_demo: bool,
}

impl AppState {
    pub fn new(data_dir: PathBuf, store: Store) -> Self {
        AppState {
            data_dir,
            store: Mutex::new(store),
            quitting: AtomicBool::new(false),
            maximized: AtomicBool::new(false),
            last_clipboard_text: Mutex::new(None),
            sync: Mutex::new(SyncState::default()),
            update: Mutex::new(UpdateState::default()),
            update_asset: Mutex::new(None),
            update_io: Mutex::new(()),
            inflight: Mutex::new(HashMap::new()),
            export_seq: AtomicUsize::new(0),
            offline_demo: false,
        }
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }
}

/// Shared app controller. Cloning is cheap: all fields are handles.
#[derive(Clone)]
pub struct Controller {
    pub state: Arc<AppState>,
    sink: EventSink,
    pub platform: Arc<dyn Platform>,
    scheduler_gen: Arc<AtomicU64>,
}

impl Controller {
    pub fn new(
        data_dir: PathBuf,
        store: Store,
        sink: EventSink,
        platform: Arc<dyn Platform>,
    ) -> Self {
        Controller {
            state: Arc::new(AppState::new(data_dir, store)),
            sink,
            platform,
            scheduler_gen: Arc::new(AtomicU64::new(1)),
        }
    }

    /// Isolated offline controller for `--demo`: the store/UI are real, but
    /// phone sync, pairing probes and updater I/O are refused before any
    /// network or installer work starts. The platform is the caller's no-op
    /// shell, so tray/registry/file-dialog side effects are impossible too.
    pub fn offline_demo(
        data_dir: PathBuf,
        store: Store,
        sink: EventSink,
        platform: Arc<dyn Platform>,
    ) -> Self {
        let mut controller = Self::new(data_dir, store, sink, platform);
        Arc::get_mut(&mut controller.state)
            .expect("freshly created controller is uniquely owned")
            .offline_demo = true;
        controller
    }

    /// Controller with a recording-free sink and a no-op shell, for tests.
    pub fn headless(data_dir: PathBuf, store: Store) -> Self {
        let platform: Arc<dyn Platform> = Arc::new(NoPlatform);
        Self::new(data_dir, store, no_sink(), platform)
    }

    // -------------------------------------------------------------- events

    pub fn emit_event(&self, name: &'static str, payload: Value) {
        (self.sink)(AppEvent::new(name, payload));
    }

    pub fn emit_state_changed(&self, reason: &str) {
        self.emit_event("state:changed", json!({ "reason": reason }));
    }

    // ------------------------------------------------------------ snapshot

    pub fn state_get(&self) -> Value {
        self.snapshot()
    }

    pub fn snapshot(&self) -> Value {
        self.snapshot_with_messages(true)
    }

    /// Small resident snapshot for the native UI: everything except the
    /// message rows (those come from the paged query layer).
    pub fn ui_snapshot(&self) -> Value {
        self.snapshot_with_messages(false)
    }

    fn snapshot_with_messages(&self, include_messages: bool) -> Value {
        let state = &self.state;
        let (phones, settings, messages, stats) = {
            let store = state.store.lock().unwrap();
            let messages = if include_messages {
                let mut messages = store.all_messages();
                messages.truncate(MAX_SNAPSHOT_MESSAGES);
                Some(messages)
            } else {
                None
            };
            let (total, phones_with_messages) = store.stats();
            (
                store.list_phones(),
                store.settings(),
                messages,
                json!({ "total": total, "phones": phones_with_messages }),
            )
        };
        let autostart = settings
            .get("autoStart")
            .map(|v| match v {
                Value::Bool(b) => *b,
                Value::Number(n) => n.as_f64().map(|f| f != 0.0).unwrap_or(false),
                Value::String(s) => !s.is_empty() && s != "false",
                _ => false,
            })
            .unwrap_or(false);

        let mut app = Map::new();
        app.insert("version".into(), json!(crate::core::APP_VERSION));
        app.insert("dataDir".into(), json!(state.data_dir.to_string_lossy()));
        app.insert("autostart".into(), json!(autostart));
        app.insert("clientName".into(), json!(default_client_name()));
        app.insert("update".into(), self.update_snapshot());

        let mut root = Map::new();
        root.insert("phones".into(), json!(phones));
        if let Some(messages) = messages {
            root.insert("messages".into(), json!(messages));
        }
        root.insert("settings".into(), Value::Object(settings));
        root.insert("stats".into(), stats);
        root.insert("sync".into(), self.sync_snapshot());
        root.insert("app".into(), Value::Object(app));
        Value::Object(root)
    }

    // ------------------------------------------------------------ paged views

    pub fn query_page(&self, filter: &ViewFilter, offset: usize, limit: usize) -> MessagePage {
        let store = self.state.store.lock().unwrap();
        crate::query::query_page(&store, filter, offset, limit)
    }

    /// JSON-free page walk used to pre-measure the virtualized message list.
    pub fn visit_message_page(
        &self,
        filter: &ViewFilter,
        offset: usize,
        limit: usize,
        visit: impl FnMut(usize, &crate::core::store::MessageRow),
    ) -> usize {
        let store = self.state.store.lock().unwrap();
        crate::query::visit_message_page(&store, filter, offset, limit, visit)
    }

    pub fn conversation_page(
        &self,
        filter: &ViewFilter,
        offset: usize,
        limit: usize,
    ) -> ConversationPage {
        let store = self.state.store.lock().unwrap();
        crate::query::conversation_page(&store, filter, offset, limit)
    }

    pub fn view_counts(&self, filter: &ViewFilter) -> ViewCounts {
        let store = self.state.store.lock().unwrap();
        crate::query::view_counts(&store, filter)
    }

    pub fn sim_options(&self, filter: &ViewFilter) -> Vec<SimOption> {
        let store = self.state.store.lock().unwrap();
        crate::query::sim_options(&store, filter)
    }

    pub fn sync_snapshot(&self) -> Value {
        let sync = self.state.sync.lock().unwrap();
        let mut out = Map::new();
        out.insert("running".into(), json!(sync.running));
        out.insert("lastAt".into(), json!(sync.last_at));
        out.insert(
            "lastSummary".into(),
            sync.last_summary.clone().unwrap_or(Value::Null),
        );
        out.insert("errors".into(), json!(sync.errors));
        Value::Object(out)
    }

    pub fn update_snapshot(&self) -> Value {
        let update = self.state.update.lock().unwrap();
        let mut out = Map::new();
        out.insert("available".into(), json!(update.available));
        out.insert("version".into(), json!(update.version));
        out.insert("notes".into(), json!(update.notes));
        out.insert("checking".into(), json!(update.checking));
        out.insert("applying".into(), json!(update.applying));
        out.insert("installing".into(), json!(update.installing));
        out.insert(
            "progress".into(),
            match update.progress {
                Some((done, total)) => json!({ "done": done, "total": total }),
                None => Value::Null,
            },
        );
        out.insert("error".into(), json!(update.error));
        Value::Object(out)
    }

    // -------------------------------------------------------------- window

    pub fn window_minimize(&self) {
        self.platform.minimize_main_window();
    }

    pub fn window_toggle_maximize(&self) -> bool {
        self.platform.toggle_maximize_main_window()
    }

    pub fn window_close(&self) {
        self.close_from_ui();
    }

    pub fn window_is_maximized(&self) -> bool {
        self.platform.is_main_window_maximized()
    }

    /// The UI's own ✕ button: hide to tray, or really quit when that is disabled.
    pub fn close_from_ui(&self) {
        let close_to_tray = self.state.store.lock().unwrap().setting_bool("closeToTray", true);
        if close_to_tray {
            self.platform.hide_main_window();
        } else {
            self.quit();
        }
    }

    pub fn is_quitting(&self) -> bool {
        self.state.quitting.load(Ordering::SeqCst)
    }

    /// The single normal-exit path. Used by the tray/UI, the installer's
    /// private exit message and a successful self-upgrade handoff. Marking
    /// `quitting` first makes new work refuse; taking the store lock waits for
    /// any in-flight store write (sync/import/export) to finish; flush_db then
    /// persists the cache before the shell closes the viewport.
    pub fn quit(&self) {
        self.state.quitting.store(true, Ordering::SeqCst);
        self.bump_scheduler();
        // Wait for a streaming download to observe `quitting`, delete its
        // `.part` bytes and release this guard. Never held across the spawn of
        // the installer, so the self-upgrade path cannot deadlock here.
        let _update_io = self.state.update_io.lock().unwrap();
        {
            let store = self.state.store.lock().unwrap();
            store.flush_db();
        }
        self.platform.quit_application();
    }

    fn rejecting_work(&self) -> Result<(), String> {
        if self.is_quitting() {
            Err(t("应用正在退出，已停止接受新任务", &[]))
        } else {
            Ok(())
        }
    }

    pub fn show_window(&self) {
        self.platform.show_main_window();
    }

    pub fn hide_window(&self) {
        self.platform.hide_main_window();
    }

    pub fn apply_ui_scale(&self, value: f64) -> f64 {
        let scale = clamp_ui_scale(value);
        self.platform.set_ui_scale(scale);
        scale
    }

    /// Interface language lives in settings but the native side needs it too
    /// (tray menu, notifications, dialogs).
    pub fn apply_language(&self) -> &'static str {
        let setting = self.state.store.lock().unwrap().setting_str("lang", "auto");
        let lang = i18n::resolve_lang(&setting, &i18n::system_locale());
        i18n::set_lang(lang);
        self.platform.refresh_tray();
        lang
    }

    // ---------------------------------------------------------- health probe

    pub fn refresh_health(&self, phone_id: &str) -> Option<Value> {
        if self.state.offline_demo || self.is_quitting() {
            return None;
        }
        let state = &self.state;
        let (url, cert_pem) = {
            let store = state.store.lock().unwrap();
            let phone = store.get_phone(phone_id)?;
            (
                phone
                    .get("url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                phone
                    .get("certPem")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
            )
        };

        match smsbridge::health(&url, cert_pem.as_deref(), false, 6000) {
            Ok(health) => {
                let mut stored = match health {
                    Value::Object(map) => map,
                    other => {
                        let mut map = Map::new();
                        map.insert("value".into(), other);
                        map
                    }
                };
                stored.insert("fetchedAt".into(), json!(now_ms()));
                let stored = Value::Object(stored);
                let mut patch = Map::new();
                patch.insert("health".into(), stored);
                patch.insert("lastError".into(), json!(""));
                let mut store = state.store.lock().unwrap();
                store.update_phone(phone_id, &patch);
                Some(patch["health"].clone())
            }
            Err(err) => {
                let mut patch = Map::new();
                patch.insert("health".into(), Value::Null);
                patch.insert("lastError".into(), json!(err.message));
                let mut store = state.store.lock().unwrap();
                store.update_phone(phone_id, &patch);
                None
            }
        }
    }

    // ---------------------------------------------------------------- sync

    fn run_sync_task(
        &self,
        phone_id: &str,
        opts: SyncOptions,
    ) -> Result<SyncOutcome, String> {
        if self.state.offline_demo {
            return Err("演示模式：仅展示本地示例数据，不连接手机".to_string());
        }
        self.rejecting_work()?;
        let state = &self.state;
        let reused = {
            let mut inflight = state.inflight.lock().unwrap();
            match inflight.get(phone_id).cloned() {
                Some(cell) => Some(cell),
                None => {
                    let cell: Arc<Mutex<Option<Result<SyncOutcome, String>>>> =
                        Arc::new(Mutex::new(None));
                    inflight.insert(phone_id.to_string(), cell.clone());
                    None
                }
            }
        };

        if let Some(cell) = reused {
            let guard = cell.lock().unwrap();
            return match guard.as_ref() {
                Some(Ok(outcome)) => Ok(outcome.clone()),
                Some(Err(err)) => Err(err.clone()),
                None => Err("sync already in progress".to_string()),
            };
        }

        let outcome = {
            let mut store = state.store.lock().unwrap();
            sync_phone(&mut store, phone_id, opts, |progress| match progress {
                SyncProgress::Fetching {
                    phone_id,
                    mode,
                    count,
                } => self.emit_event(
                    "sync:progress",
                    json!({ "phoneId": phone_id, "phase": "fetching", "mode": mode, "count": count }),
                ),
                SyncProgress::Done {
                    phone_id,
                    added,
                    updated,
                    total,
                } => self.emit_event(
                    "sync:progress",
                    json!({ "phoneId": phone_id, "phase": "done", "added": added, "updated": updated, "total": total }),
                ),
            })
            .map_err(|err| err.message.clone())
        };

        if let Some(cell) = state.inflight.lock().unwrap().remove(phone_id) {
            let mut shared = outcome.clone();
            if let Ok(ref mut shared_outcome) = shared {
                shared_outcome.new_inbox.clear();
            }
            *cell.lock().unwrap() = Some(shared);
            let _ = &cell;
        }
        outcome
    }

    fn sync_one_phone(
        &self,
        phone_id: &str,
        full: bool,
        throw_on_error: bool,
    ) -> Result<Option<SyncOutcome>, BridgeError> {
        if self.state.offline_demo {
            return Err(BridgeError::new("演示模式：仅展示本地示例数据，不连接手机".to_string()));
        }
        if let Err(reason) = self.rejecting_work() {
            return Err(BridgeError::new(reason));
        }
        let exists = self
            .state
            .store
            .lock()
            .unwrap()
            .get_phone(phone_id)
            .is_some();
        if !exists {
            return Ok(None);
        }

        let outcome = self.run_sync_task(
            phone_id,
            SyncOptions {
                full,
                days: None,
                since_id: None,
            },
        );

        match outcome {
            Ok(result) => {
                self.refresh_health(phone_id);
                self.after_sync(&[(phone_id.to_string(), result.clone())]);
                Ok(Some(result))
            }
            Err(message) => {
                let unauthorized = message.to_lowercase().contains("unknown client")
                    || message.to_lowercase().contains("bad signature")
                    || message.to_lowercase().contains("revoked")
                    || message.contains("401");
                let display = if unauthorized {
                    t(
                        "配对凭据已失效：右键这台设备选「重新配对（换新密钥/证书）」",
                        &[],
                    )
                } else {
                    message.clone()
                };
                {
                    let mut store = self.state.store.lock().unwrap();
                    let mut patch = Map::new();
                    patch.insert("lastError".into(), json!(display));
                    patch.insert("authError".into(), json!(unauthorized));
                    store.update_phone(phone_id, &patch);
                }
                {
                    let mut sync = self.state.sync.lock().unwrap();
                    sync.errors.push(json!({
                        "phoneId": phone_id,
                        "message": message,
                        "code": Value::Null
                    }));
                }
                self.emit_event(
                    "sync:error",
                    json!({ "phoneId": phone_id, "message": message, "code": Value::Null }),
                );
                self.platform.refresh_tray();
                if throw_on_error {
                    Err(BridgeError::new(message))
                } else {
                    Ok(None)
                }
            }
        }
    }

    pub fn sync_one(&self, id: &str) -> Result<Value, String> {
        let outcome = self
            .sync_one_phone(id, false, true)
            .map_err(|err| err.message)?;
        let result = match outcome {
            Some(outcome) => json!({
                "phoneId": id,
                "mode": Value::Null,
                "added": outcome.added,
                "updated": outcome.updated,
                "total": outcome.total,
                "fetched": outcome.fetched,
                "lastSmsId": outcome.last_sms_id
            }),
            None => Value::Null,
        };
        Ok(json!({ "result": result, "state": self.snapshot() }))
    }

    pub fn sync_all_phones(&self, manual: bool, full: bool) -> Result<Option<Value>, String> {
        if self.state.offline_demo {
            return Err("演示模式：仅展示本地示例数据，不连接手机".to_string());
        }
        self.rejecting_work()?;
        let state = &self.state;
        {
            let sync = state.sync.lock().unwrap();
            if sync.running {
                return Ok(sync.last_summary.clone());
            }
        }
        let phones = { state.store.lock().unwrap().list_phones() };
        if phones.is_empty() {
            if manual {
                return Err(t("还没有配对任何手机", &[]));
            }
            return Ok(None);
        }

        {
            let mut sync = state.sync.lock().unwrap();
            sync.running = true;
            sync.errors.clear();
        }
        self.emit_event("sync:started", json!({ "count": phones.len() }));
        self.platform.refresh_tray();

        let mut results: Vec<(String, SyncOutcome)> = Vec::new();
        for phone in &phones {
            // An installer exit request cancels the remainder of the batch.
            // The phone already in flight holds the store lock, so quit()
            // waits for its write to finish before flushing and closing.
            if self.is_quitting() {
                break;
            }
            let id = phone
                .get("id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let name = phone
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            match self.run_sync_task(
                &id,
                SyncOptions {
                    full,
                    days: None,
                    since_id: None,
                },
            ) {
                Ok(outcome) => {
                    results.push((id.clone(), outcome));
                    self.refresh_health(&id);
                }
                Err(message) => {
                    let mut store = state.store.lock().unwrap();
                    let mut patch = Map::new();
                    patch.insert("lastError".into(), json!(message));
                    store.update_phone(&id, &patch);
                    drop(store);
                    {
                        let mut sync = state.sync.lock().unwrap();
                        sync.errors
                            .push(json!({ "phoneId": id, "name": name, "message": message }));
                    }
                    self.emit_event(
                        "sync:error",
                        json!({ "phoneId": id, "name": name, "message": message, "code": Value::Null }),
                    );
                }
            }
        }

        state.sync.lock().unwrap().running = false;
        self.after_sync(&results);

        let (errors, summary) = {
            let sync = state.sync.lock().unwrap();
            (sync.errors.clone(), sync.last_summary.clone())
        };
        if manual && results.is_empty() && !errors.is_empty() {
            let first = errors
                .first()
                .and_then(|e| e.get("message"))
                .and_then(|m| m.as_str())
                .unwrap_or("sync failed")
                .to_string();
            return Err(first);
        }
        Ok(summary)
    }

    pub fn sync_all(&self) -> Result<Value, String> {
        let summary = self.sync_all_phones(true, false)?;
        Ok(json!({ "state": self.snapshot(), "summary": summary }))
    }

    fn after_sync(&self, results: &[(String, SyncOutcome)]) {
        let state = &self.state;
        let added: u64 = results.iter().map(|(_, outcome)| outcome.added).sum();
        let summary = {
            let mut sync = state.sync.lock().unwrap();
            sync.last_at = now_ms();
            let errors = sync.errors.clone();
            let summary = json!({
                "at": sync.last_at,
                "added": added,
                "phones": results.len(),
                "errors": errors
            });
            sync.last_summary = Some(summary.clone());
            summary
        };
        state.store.lock().unwrap().prune();
        self.notify_new_messages(results);
        self.platform.refresh_tray();
        self.emit_event(
            "state:changed",
            json!({ "reason": "sync", "summary": summary }),
        );
        trim_working_set();
    }

    pub fn sync_running(&self) -> bool {
        self.state.sync.lock().unwrap().running
    }

    pub fn phone_count(&self) -> usize {
        self.state.store.lock().unwrap().list_phones().len()
    }

    pub fn last_sync_at(&self) -> i64 {
        self.state.sync.lock().unwrap().last_at
    }

    // ------------------------------------------------------------ toasts

    /// Turns fresh inbox rows into bottom-right toast cards. The toast host is
    /// platform-owned; here we only compute the cards and hand them over.
    pub fn notify_new_messages(&self, results: &[(String, SyncOutcome)]) {
        let mut fresh: Vec<(String, Value)> = Vec::new();
        for (phone_id, outcome) in results {
            for msg in &outcome.new_inbox {
                fresh.push((phone_id.clone(), msg.clone()));
            }
        }
        if fresh.is_empty() {
            return;
        }
        let enabled = self.state.store.lock().unwrap().setting_bool("notifyNew", true);
        if !enabled {
            return;
        }
        fresh.sort_by_key(|(_, msg)| msg.get("id").and_then(|v| v.as_i64()).unwrap_or(0));

        for (phone_id, msg) in fresh {
            let address = msg
                .get("address")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let body: String = msg
                .get("body")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .chars()
                .take(180)
                .collect();
            let body = if body.is_empty() {
                t("（空短信）", &[])
            } else {
                body
            };
            let shown_address = if address.trim().is_empty() {
                t("未知号码", &[])
            } else {
                address.clone()
            };
            let title = t("新短信 · {addr}", &[("addr", &shown_address)]);
            let date = msg.get("date").and_then(|v| v.as_i64()).unwrap_or(0);
            self.platform.push_toast(crate::core::toast::NewToast {
                phone_id,
                address,
                title,
                body,
                date,
            });
        }
    }

    // --------------------------------------------------------- tray actions

    pub fn sync_all_from_tray(&self) {
        let controller = self.clone();
        std::thread::spawn(move || {
            let _ = controller.sync_all_phones(true, false);
        });
    }

    pub fn sync_device_from_tray(&self, phone_id: String) {
        let controller = self.clone();
        std::thread::spawn(move || {
            let _ = controller.sync_one_phone(&phone_id, true, false);
        });
    }

    pub fn set_autostart_from_tray(&self, enabled: bool) {
        if let Err(err) = self.apply_autostart(enabled) {
            eprintln!("[autostart] {err}");
            return;
        }
        let settings = self.state.store.lock().unwrap().settings();
        self.emit_event("settings:update", json!(settings));
        self.platform.refresh_tray();
    }

    pub fn apply_autostart(&self, enabled: bool) -> Result<Map<String, Value>, String> {
        // Write the real per-user registration first. If HKCU cannot be
        // updated, leave the cached setting untouched so the UI never claims
        // an autostart state that Windows does not have.
        if !self.state.offline_demo {
            crate::core::autostart::apply(enabled)?;
        }
        let settings = {
            let mut store = self.state.store.lock().unwrap();
            let mut patch = Map::new();
            patch.insert("autoStart".into(), json!(enabled));
            store.update_settings(&patch)
        };
        self.platform.refresh_tray();
        Ok(settings)
    }

    // -------------------------------------------------------------- settings

    pub fn apply_settings_patch(
        &self,
        patch: &Map<String, Value>,
    ) -> Result<Map<String, Value>, String> {
        self.rejecting_work()?;
        if let Some(auto_start) = patch.get("autoStart") {
            let enabled = match auto_start {
                Value::Bool(b) => *b,
                Value::Number(n) => n.as_f64().map(|f| f != 0.0).unwrap_or(false),
                Value::String(s) => s == "true" || s == "1",
                _ => false,
            };
            // Propagate a registry failure: do not persist a false "enabled".
            self.apply_autostart(enabled)?;
        }

        let next = self.state.store.lock().unwrap().update_settings(patch);

        if patch.contains_key("syncIntervalMin") {
            self.bump_scheduler();
        }
        if let Some(scale) = next.get("uiScale") {
            self.apply_ui_scale(scale.as_f64().unwrap_or(1.1));
        }
        if patch.contains_key("lang") {
            self.apply_language();
        }

        self.emit_event("settings:update", json!(next));
        Ok(next)
    }

    pub fn settings_set(&self, patch: Map<String, Value>) -> Result<Value, String> {
        let next = self.apply_settings_patch(&patch)?;
        Ok(Value::Object(next))
    }

    // ----------------------------------------------------------- scheduler

    pub fn bump_scheduler(&self) {
        self.scheduler_gen.fetch_add(1, Ordering::SeqCst);
    }

    /// Replaces `setInterval(...)` from main.js: 250 ms tick + elapsed check.
    pub fn start_scheduler(self: &Arc<Self>) {
        let controller = Arc::clone(self);
        let _ = std::thread::Builder::new()
            .name("sync-scheduler".into())
            .stack_size(64 * 1024)
            .spawn(move || {
            let mut generation = controller.scheduler_gen.load(Ordering::SeqCst);
            let mut last_fire = std::time::Instant::now();
            loop {
                if controller.is_quitting() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(250));
                if controller.is_quitting() {
                    break;
                }
                let current = controller.scheduler_gen.load(Ordering::SeqCst);
                if current != generation {
                    generation = current;
                    last_fire = std::time::Instant::now();
                    continue;
                }
                let minutes = controller
                    .state
                    .store
                    .lock()
                    .unwrap()
                    .setting_num("syncIntervalMin", 0.0);
                let Some(interval) = sync_interval(minutes) else {
                    continue;
                };
                if last_fire.elapsed() < interval {
                    continue;
                }
                last_fire = std::time::Instant::now();
                if controller.state.sync.lock().unwrap().running {
                    continue;
                }
                let run = controller.clone();
                std::thread::spawn(move || {
                    let _ = run.sync_all_phones(false, false);
                });
            }
        });
    }

    // ------------------------------------------------------------- updater

    fn begin_update_check(&self) -> bool {
        let state = &self.state;
        if self.is_quitting() {
            return false;
        }
        {
            let mut update = state.update.lock().unwrap();
            if update.checking || update.applying || update.installing {
                return false;
            }
            update.checking = true;
            update.error.clear();
        }
        self.emit_state_changed("update");
        true
    }

    fn finish_update_check(&self, result: Result<Option<updater::FoundUpdate>, String>) {
        let state = &self.state;
        let found = match result {
            Ok(found) => found,
            Err(err) => {
                let mut update = state.update.lock().unwrap();
                *update = UpdateState {
                    error: err,
                    ..Default::default()
                };
                *state.update_asset.lock().unwrap() = None;
                drop(update);
                self.emit_state_changed("update");
                return;
            }
        };

        match found {
            Some(found) => {
                let verifiable = updater::asset_is_verifiable(&found.asset);
                let mut update = state.update.lock().unwrap();
                *update = if verifiable {
                    UpdateState {
                        available: true,
                        version: found.version.clone(),
                        notes: found.notes.clone(),
                        ..Default::default()
                    }
                } else {
                    UpdateState {
                        available: false,
                        error: updater::missing_digest_message(&found.version),
                        ..Default::default()
                    }
                };
                *state.update_asset.lock().unwrap() = if verifiable {
                    Some(found.asset)
                } else {
                    None
                };
                drop(update);
            }
            None => {
                let mut update = state.update.lock().unwrap();
                *update = UpdateState::default();
                *state.update_asset.lock().unwrap() = None;
                drop(update);
            }
        }
        self.emit_state_changed("update");
    }

    pub fn run_update_check(&self) -> Value {
        if self.state.offline_demo || self.is_quitting() {
            return self.update_snapshot();
        }
        if !self.begin_update_check() {
            return self.update_snapshot();
        }
        let result = updater::check(crate::core::APP_VERSION);
        self.finish_update_check(result);
        self.update_snapshot()
    }

    /// Non-blocking check for the native UI: marks `checking` before returning
    /// so the button can show immediate feedback, then finishes on a worker thread.
    pub fn start_update_check(&self) -> Value {
        if self.state.offline_demo {
            self.state.update.lock().unwrap().error = "演示模式：不检查更新".to_string();
            return self.update_snapshot();
        }
        if !self.begin_update_check() {
            return self.update_snapshot();
        }
        let controller = self.clone();
        let spawned = std::thread::Builder::new()
            .name("update-check".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                let result = updater::check(crate::core::APP_VERSION);
                controller.finish_update_check(result);
            });
        if let Err(err) = spawned {
            self.finish_update_check(Err(t(
                "无法开始检查更新：{msg}",
                &[("msg", &err.to_string())],
            )));
        }
        self.update_snapshot()
    }

    pub fn update_check(&self) -> Value {
        self.run_update_check()
    }

    pub fn update_available(&self) -> Value {
        self.update_snapshot()
    }

    fn begin_update_apply(&self) -> Result<Option<UpdateAsset>, String> {
        if self.state.offline_demo {
            return Err("演示模式：不下载或安装更新".to_string());
        }
        self.rejecting_work()?;
        let asset = self.state.update_asset.lock().unwrap().clone();
        let state = &self.state;
        let mut update = state.update.lock().unwrap();
        if update.applying || update.installing {
            return Ok(None);
        }
        if update.checking {
            return Err(t("正在检查更新，请稍候", &[]));
        }
        let asset = asset.ok_or_else(|| t("没有可用的更新", &[]))?;
        update.applying = true;
        update.installing = false;
        update.error.clear();
        update.progress = Some((0, asset.size));
        drop(update);
        self.emit_state_changed("update");
        Ok(Some(asset))
    }

    /// Download, verify and launch the installer. Shared by the blocking
    /// compatibility wrapper and the UI's worker thread.
    fn run_apply_update(&self, asset: UpdateAsset) -> Result<Value, String> {
        let state = &self.state;
        let dir = state.data_dir.join("updates");
        // Chunked, cancellable download: a graceful-exit request (installer
        // message, tray quit or a newer update handoff) stops between chunks
        // and the updater removes the `.part` file instead of publishing it.
        let downloaded = {
            let _io_guard = state.update_io.lock().unwrap();
            updater::download_with_cancel(
                &asset,
                &dir,
                |done, total| {
                    {
                        let mut update = state.update.lock().unwrap();
                        update.progress = Some((done, total));
                    }
                    self.emit_event("update:progress", json!({ "done": done, "total": total }));
                },
                || self.is_quitting(),
            )
        };

        let file = match downloaded {
            Ok(file) => file,
            Err(err) => {
                let mut update = state.update.lock().unwrap();
                update.applying = false;
                update.installing = false;
                update.progress = None;
                update.error = err.clone();
                drop(update);
                self.emit_state_changed("update");
                return Err(err);
            }
        };

        // Keep the update I/O gate held across the quit check and process
        // creation. quit() sets `quitting` first and then takes this same gate,
        // so either we observe it here and spawn nothing, or the installer is
        // already running before quit() is allowed to flush and close. A
        // spawn attempt re-reads and re-hashes the staged installer.
        let launch_result = {
            let _io_guard = state.update_io.lock().unwrap();
            if self.is_quitting() {
                Err(t("更新已取消", &[]))
            } else {
                {
                    let mut update = state.update.lock().unwrap();
                    update.applying = false;
                    update.installing = true;
                    update.progress = None;
                    update.error.clear();
                }
                self.emit_state_changed("update");
                // Only a successful process creation allows us to leave; a
                // failed spawn keeps the app running and surfaces the error.
                updater::install_and_restart(&file, &asset)
            }
        };
        if let Err(err) = launch_result {
            let mut update = state.update.lock().unwrap();
            update.applying = false;
            update.installing = false;
            update.progress = None;
            update.error = err.clone();
            drop(update);
            self.emit_state_changed("update");
            return Err(err);
        }

        // The installer is running with /WAITPID=<our pid> and will replace
        // files only after this process object is signaled. Leave through the
        // same normal exit as the tray Quit or installer exit message: mark
        // quitting, wait for in-flight store work, flush, remove the tray and
        // close the viewport. No timer, no forced exit, no skipped flush.
        self.quit();
        Ok(json!({ "ok": true }))
    }

    /// Non-blocking download for the native UI. The click returns as soon as
    /// the download worker is running; progress and failures arrive as events.
    pub fn start_update_apply(&self) -> Result<Value, String> {
        let Some(asset) = self.begin_update_apply()? else {
            return Ok(self.update_snapshot());
        };
        let controller = self.clone();
        let spawned = std::thread::Builder::new()
            .name("update-apply".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                let _ = controller.run_apply_update(asset);
            });
        if let Err(err) = spawned {
            let message = t(
                "无法开始下载更新：{msg}",
                &[("msg", &err.to_string())],
            );
            let mut update = self.state.update.lock().unwrap();
            update.applying = false;
            update.installing = false;
            update.progress = None;
            update.error = message.clone();
            drop(update);
            self.emit_state_changed("update");
            return Err(message);
        }
        Ok(self.update_snapshot())
    }

    pub fn apply_update(&self) -> Result<Value, String> {
        let Some(asset) = self.begin_update_apply()? else {
            return Ok(self.update_snapshot());
        };
        self.run_apply_update(asset)
    }

    pub fn update_apply(&self) -> Result<Value, String> {
        self.apply_update()
    }

    // ---------------------------------------------------------- pair/import

    pub fn phone_probe(&self, url: &str) -> Result<Value, String> {
        if self.state.offline_demo {
            return Err("演示模式：不连接手机".to_string());
        }
        self.rejecting_work()?;
        probe(url)
    }

    pub fn phone_pair(
        &self,
        name: Option<String>,
        url: String,
        code: String,
        phone_id: Option<String>,
    ) -> Result<Value, String> {
        if self.state.offline_demo {
            return Err("演示模式：不配对手机".to_string());
        }
        self.rejecting_work()?;
        let pin = smsbridge::pin_certificate(&url, 10000).map_err(|e| e.message)?;
        let info = smsbridge::health(&pin.base, Some(&pin.pem), false, 6000)
            .map_err(|e| e.message)?;
        let creds = smsbridge::pair(&pin.base, &code, &default_client_name(), Some(&pin.pem))
            .map_err(|e| e.message)?;

        let state = &self.state;
        let mut id = phone_id.filter(|id| !id.is_empty());
        {
            let mut store = state.store.lock().unwrap();
            let re_pair = match id.as_deref() {
                Some(existing) => store.get_phone(existing).is_some(),
                None => false,
            };
            if re_pair {
                let existing = id.clone().unwrap();
                let mut health = match info.clone() {
                    Value::Object(map) => map,
                    other => {
                        let mut map = Map::new();
                        map.insert("value".into(), other);
                        map
                    }
                };
                health.insert("fetchedAt".into(), json!(now_ms()));
                let mut patch = Map::new();
                patch.insert("url".into(), json!(creds.base_url));
                patch.insert("clientId".into(), json!(creds.client_id));
                patch.insert("clientName".into(), json!(creds.client_name));
                patch.insert("certPem".into(), json!(pin.pem));
                patch.insert("certFp".into(), json!(pin.fingerprint));
                patch.insert("health".into(), Value::Object(health));
                patch.insert("lastError".into(), json!(""));
                patch.insert("authError".into(), json!(false));
                for (k, v) in store.seal_token(&creds.token) {
                    patch.insert(k, v);
                }
                store.update_phone(&existing, &patch);
            } else {
                let model = info
                    .get("model")
                    .and_then(|v| v.as_str())
                    .map(str::to_string);
                let label = name
                    .clone()
                    .filter(|n| !n.is_empty())
                    .or(model)
                    .unwrap_or_else(|| "我的手机".to_string());
                let phone = store.add_phone(
                    &label,
                    &creds.base_url,
                    &creds.client_id,
                    &creds.token,
                    &creds.client_name,
                    &pin.pem,
                    &pin.fingerprint,
                );
                id = phone
                    .get("id")
                    .and_then(|v| v.as_str())
                    .map(str::to_string);
                if let Some(new_id) = id.clone() {
                    let mut health = match info.clone() {
                        Value::Object(map) => map,
                        other => {
                            let mut map = Map::new();
                            map.insert("value".into(), other);
                            map
                        }
                    };
                    health.insert("fetchedAt".into(), json!(now_ms()));
                    let mut patch = Map::new();
                    patch.insert("health".into(), Value::Object(health));
                    store.update_phone(&new_id, &patch);
                }
            }
        }
        self.platform.refresh_tray();

        if let Some(id) = id.clone() {
            let _ = self.run_sync_task(
                &id,
                SyncOptions {
                    full: true,
                    days: None,
                    since_id: None,
                },
            );
            self.refresh_health(&id);
        }
        self.emit_state_changed("paired");

        let mut phone = {
            let store = state.store.lock().unwrap();
            id.as_deref()
                .and_then(|id| store.get_phone_public(id))
                .unwrap_or(Value::Null)
        };
        if let Some(map) = phone.as_object_mut() {
            map.insert("fingerprint".into(), json!(pin.pretty));
            map.insert("fingerprintHex".into(), json!(pin.fingerprint));
        }
        Ok(phone)
    }

    pub fn phone_import(
        &self,
        name: Option<String>,
        url: String,
        client_id: String,
        token: String,
    ) -> Result<Value, String> {
        if self.state.offline_demo {
            return Err("演示模式：不导入手机凭据".to_string());
        }
        self.rejecting_work()?;
        let pin = smsbridge::pin_certificate(&url, 10000).map_err(|e| e.message)?;
        let who = smsbridge::BridgeClient::new(&pin.base, &client_id, &token, Some(&pin.pem))
            .map_err(|e| e.message)?
            .whoami()
            .map_err(|e| e.message)?;
        let client_name = who
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let phone = {
            let mut store = self.state.store.lock().unwrap();
            store.add_phone(
                name.as_deref().filter(|n| !n.is_empty()).unwrap_or("我的手机"),
                &pin.base,
                &client_id,
                &token,
                &client_name,
                &pin.pem,
                &pin.fingerprint,
            )
        };
        let id = phone
            .get("id")
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .unwrap_or_default();
        self.refresh_health(&id);
        self.platform.refresh_tray();
        let _ = self.run_sync_task(
            &id,
            SyncOptions {
                full: true,
                days: None,
                since_id: None,
            },
        );
        self.emit_state_changed("imported");

        let mut phone = {
            let store = self.state.store.lock().unwrap();
            store.get_phone_public(&id).unwrap_or(Value::Null)
        };
        if let Some(map) = phone.as_object_mut() {
            map.insert("fingerprint".into(), json!(pin.pretty));
        }
        Ok(phone)
    }

    // --------------------------------------------------------------- phones

    pub fn phone_remove(&self, id: &str) -> Result<Value, String> {
        self.rejecting_work()?;
        let phones = {
            let mut store = self.state.store.lock().unwrap();
            store.remove_phone(id);
            store.list_phones()
        };
        self.platform.refresh_tray();
        Ok(Value::Array(phones))
    }

    pub fn phone_rename(&self, id: &str, name: &str) -> Result<Value, String> {
        self.rejecting_work()?;
        let mut patch = Map::new();
        patch.insert("name".into(), Value::String(name.to_string()));
        let updated = self.state.store.lock().unwrap().update_phone(id, &patch);
        Ok(updated.unwrap_or(Value::Null))
    }

    pub fn phone_health(&self, id: &str) -> Result<Value, String> {
        self.rejecting_work()?;
        let health = self.refresh_health(id);
        self.emit_state_changed("health");
        Ok(health.unwrap_or(Value::Null))
    }

    // ------------------------------------------------------------- messages

    pub fn messages_seen(&self, address: &str) -> Result<u64, String> {
        Ok(self.state.store.lock().unwrap().mark_seen(address))
    }

    pub fn messages_clear(&self, phone_id: Option<String>) -> Result<Value, String> {
        self.rejecting_work()?;
        {
            let mut store = self.state.store.lock().unwrap();
            store.clear_messages(phone_id.as_deref());
        }
        Ok(self.snapshot())
    }

    pub fn messages_export(&self, phone_id: Option<String>) -> Result<Value, String> {
        self.rejecting_work()?;
        let (rows, lang) = {
            let store = self.state.store.lock().unwrap();
            export::collect_export(&store, phone_id.as_deref())
        };
        let name = export::default_export_file_name();
        let Some(path) = self.platform.choose_export_path(&name) else {
            return Ok(export::export_result(None, 0));
        };
        match export::write_export(&path, &rows, &lang) {
            Ok(count) => Ok(export::export_result(Some(&path), count)),
            Err(err) => Err(err),
        }
    }

    // ---------------------------------------------------------- shell / misc

    pub fn app_open_data_dir(&self) -> Result<bool, String> {
        Ok(self.platform.open_path(&self.state.data_dir.clone()))
    }

    pub fn app_open_external(&self, url: &str) -> Result<bool, String> {
        let lower = url.to_ascii_lowercase();
        if !(lower.starts_with("http://") || lower.starts_with("https://")) {
            return Ok(false);
        }
        Ok(self.platform.open_external(url))
    }

    pub fn app_reveal_config(&self) -> Result<bool, String> {
        let path = self.state.data_dir.join("config.json");
        Ok(self.platform.reveal_in_folder(&path))
    }
}

#[cfg(windows)]
pub(crate) fn trim_working_set() {
    use windows::Win32::System::ProcessStatus::EmptyWorkingSet;
    use windows::Win32::System::Threading::GetCurrentProcess;
    // A sync allocates several megabytes of short-lived JSON trees. Windows
    // keeps those pages in the private working set long after they are freed,
    // so return them to the standby list once the burst is over.
    unsafe {
        let _ = EmptyWorkingSet(GetCurrentProcess());
    }
}

#[cfg(not(windows))]
pub(crate) fn trim_working_set() {}

// ------------------------------------------------------------ free helpers

/// `%APPDATA%\Windows SMS Bridge`, or `SMSGLASS_DATA_DIR` when set.
pub fn resolve_data_dir(app_data: &Path) -> PathBuf {
    if let Ok(dir) = std::env::var("SMSGLASS_DATA_DIR") {
        let dir = dir.trim();
        if !dir.is_empty() {
            return PathBuf::from(dir);
        }
    }
    app_data.join(crate::core::APP_NAME)
}

pub fn default_client_name() -> String {
    std::env::var("COMPUTERNAME")
        .ok()
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| crate::core::APP_NAME.to_string())
}

/// main.js: Math.min(1.5, Math.max(0.85, Number(value) || 1)).
pub fn clamp_ui_scale(value: f64) -> f64 {
    value.clamp(0.85, 1.5)
}

/// How often the background scheduler should pull, derived from `syncIntervalMin`.
/// Fractional minutes are intentional: 5 s / 10 s / 30 s presets are stored as
/// 5/60, 10/60 and 30/60 minutes. `None` means auto-sync is off.
pub fn sync_interval(minutes: f64) -> Option<Duration> {
    if !minutes.is_finite() || minutes <= 0.0 {
        return None;
    }
    Some(Duration::from_millis(
        (minutes * 60_000.0).round().max(1.0) as u64,
    ))
}

/// TOFU probe: fetch the phone certificate and report its fingerprint.
pub fn probe(url: &str) -> Result<Value, String> {
    let pin = smsbridge::pin_certificate(url, 8000).map_err(|e| e.message)?;
    let health =
        smsbridge::health(&pin.base, Some(&pin.pem), false, 6000).map_err(|e| e.message)?;
    let mut out = match health {
        Value::Object(map) => map,
        other => {
            let mut map = Map::new();
            map.insert("value".into(), other);
            map
        }
    };
    out.insert("base".into(), json!(pin.base));
    out.insert("fingerprint".into(), json!(pin.pretty));
    out.insert("fingerprintHex".into(), json!(pin.fingerprint));
    Ok(Value::Object(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_dir_defaults_to_appdata_name() {
        let root = Path::new("C:/Users/x/AppData/Roaming");
        std::env::remove_var("SMSGLASS_DATA_DIR");
        assert_eq!(
            resolve_data_dir(root),
            root.join("Windows SMS Bridge"),
            "must match Electron's userData path"
        );
    }

    #[test]
    fn ui_scale_is_clamped_like_main_js() {
        assert_eq!(clamp_ui_scale(0.5), 0.85);
        assert_eq!(clamp_ui_scale(2.0), 1.5);
        assert_eq!(clamp_ui_scale(1.1), 1.1);
    }

    #[test]
    fn scheduled_sync_accepts_seconds_presets() {
        assert_eq!(sync_interval(5.0 / 60.0), Some(Duration::from_secs(5)));
        assert_eq!(sync_interval(10.0 / 60.0), Some(Duration::from_secs(10)));
        assert_eq!(sync_interval(30.0 / 60.0), Some(Duration::from_secs(30)));
        assert_eq!(sync_interval(1.0), Some(Duration::from_secs(60)));
        assert_eq!(sync_interval(15.0), Some(Duration::from_secs(15 * 60)));
        assert_eq!(sync_interval(60.0), Some(Duration::from_secs(3600)));
        assert_eq!(sync_interval(0.0), None);
        assert_eq!(sync_interval(-5.0), None);
        assert_eq!(sync_interval(f64::NAN), None);
        assert_eq!(sync_interval(f64::INFINITY), None);
    }

    #[test]
    fn update_apply_sets_progress_immediately_and_blocks_parallel_work() {
        let dir = std::env::temp_dir().join(format!(
            "windows-native-controller-update-{}-{}",
            std::process::id(),
            now_ms()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let store = Store::new(&dir);
        let (sink, log) = crate::events::recording_sink();
        let platform: Arc<dyn Platform> = Arc::new(NoPlatform);
        let controller = Controller::new(dir.clone(), store, sink, platform);

        assert!(controller.begin_update_check());
        assert_eq!(controller.update_snapshot()["checking"], true);
        assert!(!controller.begin_update_check(), "a second check is ignored");

        let found = updater::FoundUpdate {
            version: "2.2.5".to_string(),
            notes: "fixes".to_string(),
            asset: UpdateAsset {
                name: "Windows-SMSBridge-Client-Setup-v2.2.5-win-x64.exe".to_string(),
                size: 1_000_000,
                sha256: "a".repeat(64),
                url: "https://example.invalid/setup.exe".to_string(),
            },
        };
        controller.finish_update_check(Ok(Some(found)));
        let snap = controller.update_snapshot();
        assert_eq!(snap["checking"], false);
        assert_eq!(snap["available"], true);
        assert_eq!(snap["version"], "2.2.5");
        assert_eq!(snap["applying"], false);

        let Some(asset) = controller.begin_update_apply().unwrap() else {
            panic!("first apply should start");
        };
        assert_eq!(asset.size, 1_000_000);
        let snap = controller.update_snapshot();
        assert_eq!(snap["applying"], true);
        assert_eq!(snap["progress"]["done"], 0);
        assert_eq!(snap["progress"]["total"], 1_000_000);

        assert!(
            controller.begin_update_apply().unwrap().is_none(),
            "a second apply is ignored while one is running"
        );
        assert!(
            !controller.begin_update_check(),
            "checking cannot start while an update is being applied"
        );
        assert!(log
            .lock()
            .unwrap()
            .iter()
            .any(|e| e.name == "state:changed" && e.payload["reason"] == "update"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn update_without_asset_cannot_start_apply() {
        let dir = std::env::temp_dir().join(format!(
            "windows-native-controller-update-none-{}-{}",
            std::process::id(),
            now_ms()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let store = Store::new(&dir);
        let (sink, _) = crate::events::recording_sink();
        let platform: Arc<dyn Platform> = Arc::new(NoPlatform);
        let controller = Controller::new(dir.clone(), store, sink, platform);
        assert!(controller.begin_update_apply().is_err());
        assert_eq!(controller.update_snapshot()["applying"], false);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
