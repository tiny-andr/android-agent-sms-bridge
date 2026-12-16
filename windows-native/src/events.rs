//! Application events crossing from the controller to whichever UI is driving
//! it. Names and payload shapes match the eight Tauri events of the old shell.

use std::sync::{Arc, Mutex};

use serde_json::Value;

pub const STATE_CHANGED: &str = "state:changed";
pub const SYNC_PROGRESS: &str = "sync:progress";
pub const SYNC_STARTED: &str = "sync:started";
pub const SYNC_ERROR: &str = "sync:error";
pub const UPDATE_PROGRESS: &str = "update:progress";
pub const SETTINGS_UPDATE: &str = "settings:update";
pub const WINDOW_MAXIMIZED: &str = "window:maximized";
pub const TOAST_OPEN: &str = "toast:open";

pub const ALL_EVENT_NAMES: [&str; 8] = [
    STATE_CHANGED,
    SYNC_PROGRESS,
    SYNC_STARTED,
    SYNC_ERROR,
    UPDATE_PROGRESS,
    SETTINGS_UPDATE,
    WINDOW_MAXIMIZED,
    TOAST_OPEN,
];

/// One event: its channel name and the JSON payload the old `app.emit` sent.
#[derive(Debug, Clone)]
pub struct AppEvent {
    pub name: &'static str,
    pub payload: Value,
}

impl AppEvent {
    pub fn new(name: &'static str, payload: Value) -> Self {
        Self { name, payload }
    }

    pub fn state_changed(reason: &str) -> Self {
        Self::new(STATE_CHANGED, serde_json::json!({ "reason": reason }))
    }

    pub fn state_changed_with_summary(reason: &str, summary: Value) -> Self {
        Self::new(
            STATE_CHANGED,
            serde_json::json!({ "reason": reason, "summary": summary }),
        )
    }

    pub fn sync_progress(payload: Value) -> Self {
        Self::new(SYNC_PROGRESS, payload)
    }

    pub fn sync_started(count: usize) -> Self {
        Self::new(SYNC_STARTED, serde_json::json!({ "count": count }))
    }

    pub fn sync_error(payload: Value) -> Self {
        Self::new(SYNC_ERROR, payload)
    }

    pub fn update_progress(done: u64, total: u64) -> Self {
        Self::new(UPDATE_PROGRESS, serde_json::json!({ "done": done, "total": total }))
    }

    pub fn settings_update(settings: &Value) -> Self {
        Self::new(SETTINGS_UPDATE, settings.clone())
    }

    pub fn window_maximized(maximized: bool) -> Self {
        Self::new(WINDOW_MAXIMIZED, Value::Bool(maximized))
    }
}

/// The UI supplies one of these; the controller never knows about windows.
pub type EventSink = Arc<dyn Fn(AppEvent) + Send + Sync>;

pub fn no_sink() -> EventSink {
    Arc::new(|_| {})
}

/// Test/inspection sink that keeps every emitted event in order.
pub fn recording_sink() -> (EventSink, Arc<Mutex<Vec<AppEvent>>>) {
    let log = Arc::new(Mutex::new(Vec::new()));
    let target = log.clone();
    let sink: EventSink = Arc::new(move |event| {
        target.lock().unwrap().push(event);
    });
    (sink, log)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_names_match_the_old_shell() {
        assert_eq!(ALL_EVENT_NAMES.len(), 8);
        assert_eq!(AppEvent::state_changed("sync").name, "state:changed");
        assert_eq!(AppEvent::window_maximized(true).payload, serde_json::json!(true));
        assert_eq!(
            AppEvent::sync_started(3).payload,
            serde_json::json!({ "count": 3 })
        );
    }
}
