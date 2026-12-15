//! New-SMS desktop toasts.
//!
//! The sync engine decides *which* inbox rows are new (see `SyncOutcome::new_inbox`
//! and the `notifySmsId` watermark in `sync.rs`); this module only turns those
//! rows into cards for the bottom-right toast window (`toast.rs`).
//!
//! Unlike the old system notification, cards are shown whether or not the main
//! window is in the background, and the `notifyNew` setting still switches the
//! whole thing off.

use serde_json::Value;
use tauri::Manager;

use crate::app::AppState;
use crate::i18n::t;
use crate::sync::SyncOutcome;
use crate::toast::{self, NewToast};

/// Longer messages are cut in the card body (the full text stays in the store).
const MAX_BODY_CHARS: usize = 180;

pub fn notify_new_messages(app: &tauri::AppHandle, results: &[(String, SyncOutcome)]) {
    // Fresh inbox rows produced by this sync round. `new_inbox` is computed and
    // consumed once; it is never persisted, so re-rendering or restarting can't
    // replay an old toast.
    let mut fresh: Vec<(String, Value)> = Vec::new();
    for (phone_id, outcome) in results {
        for msg in &outcome.new_inbox {
            fresh.push((phone_id.clone(), msg.clone()));
        }
    }
    if fresh.is_empty() {
        return;
    }

    let enabled = {
        let state = app.state::<AppState>();
        let store = state.store.lock().unwrap();
        store.setting_bool("notifyNew", true)
    };
    if !enabled {
        return;
    }

    // Oldest first: ToastStack pushes on top, so the newest SMS ends up on top
    // and, when more than five arrive at once, the five newest are kept.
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
            .take(MAX_BODY_CHARS)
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
        toast::push(
            app,
            NewToast {
                phone_id,
                address,
                title,
                body,
                date,
            },
        );
    }
}
