//! UI-side glue for `--test-mode`: a bounded command queue drained inside
//! `NativeApp::logic`, plus the action whitelist mapping HTTP action names onto
//! the existing `UiAction` variants.
//!
//! Compiled only with the `test-control` Cargo feature.

use std::sync::mpsc::SyncSender;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};

use super::{NativeApp, Page, ThemeChoice, UiAction};
use crate::test_control::protocol::{ActionError, ActionOk, ErrorCode};
use crate::test_control::server::TestActions;

/// How long an HTTP worker waits for the UI thread before answering 504.
pub const ACTION_TIMEOUT: Duration = Duration::from_secs(5);

/// Commands travel from HTTP worker threads to the app's `logic()` loop.
pub enum TestCommand {
    State {
        reply: SyncSender<Result<Value, ActionError>>,
    },
    Act {
        action: String,
        args: Value,
        reply: SyncSender<Result<ActionOk, ActionError>>,
    },
    Shutdown {
        reply: SyncSender<Result<(), ActionError>>,
    },
}

/// `TestActions` implementation that forwards every control request to the app
/// thread and waits (bounded) for the reply. Never logs request content.
#[derive(Clone)]
pub struct TestBridge {
    tx: SyncSender<TestCommand>,
    repaint: Arc<Mutex<Option<eframe::egui::Context>>>,
}

impl TestBridge {
    pub fn new(tx: SyncSender<TestCommand>, repaint: Arc<Mutex<Option<eframe::egui::Context>>>) -> Self {
        Self { tx, repaint }
    }

    fn request_repaint(&self) {
        if let Ok(guard) = self.repaint.lock() {
            if let Some(ctx) = guard.as_ref() {
                ctx.request_repaint();
            }
        }
    }

    fn call<T>(
        &self,
        build: impl FnOnce(SyncSender<Result<T, ActionError>>) -> TestCommand,
    ) -> Result<T, ActionError> {
        let (reply_tx, reply_rx) = std::sync::mpsc::sync_channel(1);
        if self.tx.send(build(reply_tx)).is_err() {
            return Err(ActionError::from_code(ErrorCode::AppTimeout));
        }
        self.request_repaint();
        match reply_rx.recv_timeout(ACTION_TIMEOUT) {
            Ok(result) => result,
            Err(_) => Err(ActionError::from_code(ErrorCode::AppTimeout)),
        }
    }
}

impl TestActions for TestBridge {
    fn state(&self) -> Result<Value, ActionError> {
        self.call(|reply| TestCommand::State { reply })
    }

    fn act(&self, action: &str, args: &Value) -> Result<ActionOk, ActionError> {
        let action = action.to_string();
        let args = args.clone();
        self.call(move |reply| TestCommand::Act {
            action,
            args,
            reply,
        })
    }

    fn shutdown(&self) -> Result<(), ActionError> {
        self.call(|reply| TestCommand::Shutdown { reply })
    }
}

/// Whitelisted semantic UI action parsed from `(name, args)`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum UiTestAction {
    Ping,
    NavOpen(Page),
    SetQuery(String),
    SetTheme(ThemeChoice),
    SetScale(f64),
}

const MAX_QUERY_CHARS: usize = 200;
const UI_SCALE_MIN: f64 = 0.85;
const UI_SCALE_MAX: f64 = 1.5;

/// Parse and validate one action name + JSON args object. Anything outside the
/// whitelist is `400 unknown_action`; wrong argument shapes are `400 bad_request`.
pub(crate) fn parse_ui_action(name: &str, args: &Value) -> Result<UiTestAction, ActionError> {
    let map = args.as_object().ok_or_else(ActionError::bad_request)?;
    let only_keys = |allowed: &[&str]| -> Result<(), ActionError> {
        if map.keys().all(|key| allowed.contains(&key.as_str())) {
            Ok(())
        } else {
            Err(ActionError::bad_request())
        }
    };
    match name {
        "app.ping" => {
            only_keys(&[])?;
            Ok(UiTestAction::Ping)
        }
        "nav.open" => {
            only_keys(&["page"])?;
            let page = map
                .get("page")
                .and_then(Value::as_str)
                .ok_or_else(ActionError::bad_request)?;
            let page = match page {
                "main" => Page::Main,
                "settings" => Page::Settings,
                "devices" => Page::Devices,
                "add_phone" => Page::AddPhone,
                _ => return Err(ActionError::bad_request()),
            };
            Ok(UiTestAction::NavOpen(page))
        }
        "view.query" => {
            only_keys(&["text"])?;
            let text = map
                .get("text")
                .and_then(Value::as_str)
                .ok_or_else(ActionError::bad_request)?;
            if text.chars().count() > MAX_QUERY_CHARS {
                return Err(ActionError::bad_request());
            }
            if text.chars().any(char::is_control) {
                return Err(ActionError::bad_request());
            }
            Ok(UiTestAction::SetQuery(text.to_string()))
        }
        "settings.set" => {
            only_keys(&["key", "value"])?;
            let key = map
                .get("key")
                .and_then(Value::as_str)
                .ok_or_else(ActionError::bad_request)?;
            let value = map.get("value").ok_or_else(ActionError::bad_request)?;
            match key {
                "theme" => {
                    let theme = match value.as_str() {
                        Some("dark") => ThemeChoice::Dark,
                        Some("light") => ThemeChoice::Light,
                        Some("paper") => ThemeChoice::Paper,
                        _ => return Err(ActionError::bad_request()),
                    };
                    Ok(UiTestAction::SetTheme(theme))
                }
                "uiScale" => {
                    let scale = value
                        .as_f64()
                        .filter(|v| {
                            v.is_finite() && *v >= UI_SCALE_MIN && *v <= UI_SCALE_MAX
                        })
                        .ok_or_else(ActionError::bad_request)?;
                    Ok(UiTestAction::SetScale(scale))
                }
                _ => Err(ActionError::bad_request()),
            }
        }
        _ => Err(ActionError::unknown_action()),
    }
}

/// Parse first, then assign the sequence number: a rejected request (unknown
/// action or bad args) must never advance `action_seq`.
pub(crate) fn sequence_action(
    seq: &mut u64,
    name: &str,
    args: &Value,
) -> Result<(UiTestAction, u64), ActionError> {
    let parsed = parse_ui_action(name, args)?;
    *seq = seq.saturating_add(1);
    Ok((parsed, *seq))
}

impl NativeApp {
    /// Build the redacted `/test/v1/state` snapshot. Only whitelisted fields
    /// leave the app: no tokens, URLs, webhooks, SMS bodies or phone numbers.
    pub(crate) fn test_state_value(&self) -> Value {
        let snapshot = self.controller.ui_snapshot();
        let settings = &snapshot["settings"];
        let pick = |key: &str, default: Value| -> Value {
            settings.get(key).cloned().unwrap_or(default)
        };
        let phones: Vec<Value> = snapshot["phones"]
            .as_array()
            .map(|list| {
                list.iter()
                    .map(|phone| {
                        json!({
                            "id": phone.get("id").and_then(Value::as_str).unwrap_or(""),
                            "name": phone.get("name").and_then(Value::as_str).unwrap_or(""),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let messages = snapshot["stats"]["total"].as_u64().unwrap_or(0);
        let sync_running = snapshot["sync"]["running"].as_bool().unwrap_or(false);
        json!({
            "pid": std::process::id(),
            "action_seq": self.action_seq,
            "ui": {
                "page": self.page.name(),
                "query": self.filter.query,
                "theme": self.theme.name(),
                "ui_scale": self.ui_scale,
            },
            "settings": {
                "theme": pick("theme", json!("dark")),
                "lang": pick("lang", json!("auto")),
                "uiScale": pick("uiScale", json!(1.1)),
                "dateRange": pick("dateRange", json!("today")),
                "syncIntervalMin": pick("syncIntervalMin", json!(15)),
                "pullDays": pick("pullDays", json!(30)),
                "keepDays": pick("keepDays", json!(0)),
                "notifyNew": pick("notifyNew", json!(true)),
                "syncOnStart": pick("syncOnStart", json!(true)),
                "closeToTray": pick("closeToTray", json!(true)),
            },
            "phones": phones,
            "stats": {"phones": phones.len(), "messages": messages},
            "sync": {"running": sync_running},
        })
    }

    /// Execute one queued control command on the app thread. `action_seq`
    /// increments only when a POST /actions request parses successfully.
    pub(crate) fn handle_test_command(&mut self, ctx: &eframe::egui::Context, command: TestCommand) {
        match command {
            TestCommand::State { reply } => {
                let value = self.test_state_value();
                let _ = reply.send(Ok(value));
            }
            TestCommand::Act {
                action,
                args,
                reply,
            } => {
                let outcome = self.execute_test_action(ctx, &action, &args);
                let _ = reply.send(outcome);
            }
            TestCommand::Shutdown { reply } => {
                self.controller.quit();
                let _ = reply.send(Ok(()));
                // Close the hidden viewport so eframe::run_native returns and
                // run_test_mode can stop the listener.
                ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close);
            }
        }
    }

    fn execute_test_action(
        &mut self,
        ctx: &eframe::egui::Context,
        action: &str,
        args: &Value,
    ) -> Result<ActionOk, ActionError> {
        let (parsed, seq) = sequence_action(&mut self.action_seq, action, args)?;
        let result = match parsed {
            UiTestAction::Ping => json!({"pong": true}),
            UiTestAction::NavOpen(page) => {
                let ui_action = match page {
                    Page::Main => UiAction::BackToMain,
                    Page::Settings => UiAction::OpenSettings,
                    Page::Devices => UiAction::OpenDevices,
                    Page::AddPhone => UiAction::OpenAddPhone,
                };
                self.apply_action(ui_action, ctx);
                json!({"page": self.page.name()})
            }
            UiTestAction::SetQuery(text) => {
                self.apply_action(UiAction::SetQuery(text), ctx);
                json!({"query": self.filter.query})
            }
            UiTestAction::SetTheme(theme) => {
                self.apply_action(UiAction::SetTheme(theme), ctx);
                json!({"key": "theme", "value": self.theme.name()})
            }
            UiTestAction::SetScale(scale) => {
                self.apply_action(UiAction::SetScale(scale), ctx);
                json!({"key": "uiScale", "value": self.ui_scale})
            }
        };
        Ok(ActionOk {
            action_seq: seq,
            result,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn nav_maps_all_four_pages() {
        assert_eq!(
            parse_ui_action("nav.open", &json!({"page": "main"})).unwrap(),
            UiTestAction::NavOpen(Page::Main)
        );
        assert_eq!(
            parse_ui_action("nav.open", &json!({"page": "settings"})).unwrap(),
            UiTestAction::NavOpen(Page::Settings)
        );
        assert_eq!(
            parse_ui_action("nav.open", &json!({"page": "devices"})).unwrap(),
            UiTestAction::NavOpen(Page::Devices)
        );
        assert_eq!(
            parse_ui_action("nav.open", &json!({"page": "add_phone"})).unwrap(),
            UiTestAction::NavOpen(Page::AddPhone)
        );
        for bad in [
            json!({}),
            json!({"page": "Main"}),
            json!({"page": "pair"}),
            json!({"page": ""}),
            json!({"page": 1}),
            json!({"page": null}),
            json!({"page": "main", "extra": true}),
            json!(["main"]),
            json!("main"),
            json!(null),
        ] {
            assert_eq!(
                parse_ui_action("nav.open", &bad),
                Err(ActionError::bad_request()),
                "args {bad}"
            );
        }
    }

    #[test]
    fn query_accepts_unicode_within_200_chars_and_rejects_control() {
        assert_eq!(
            parse_ui_action("view.query", &json!({"text": ""})).unwrap(),
            UiTestAction::SetQuery(String::new())
        );
        let mixed = "验证码 836291 Mixed-Text ✓";
        assert_eq!(
            parse_ui_action("view.query", &json!({"text": mixed})).unwrap(),
            UiTestAction::SetQuery(mixed.to_string())
        );
        let two_hundred = "汉".repeat(200);
        assert_eq!(
            parse_ui_action("view.query", &json!({"text": two_hundred})).unwrap(),
            UiTestAction::SetQuery(two_hundred.clone())
        );
        // 200 astral-plane emoji are 200 Unicode chars (not 400 or 800 bytes).
        let emoji = "😀".repeat(200);
        assert_eq!(
            parse_ui_action("view.query", &json!({"text": emoji})).unwrap(),
            UiTestAction::SetQuery(emoji.clone())
        );
        for bad in [
            json!({"text": "汉".repeat(201)}),
            json!({"text": "😀".repeat(201)}),
            json!({"text": "line\nbreak"}),
            json!({"text": "tab\there"}),
            json!({"text": "cr\rhere"}),
            json!({"text": "nul\u{0000}here"}),
            json!({"text": "del\u{007f}here"}),
            json!({}),
            json!({"text": 42}),
            json!({"text": null}),
            json!({"text": "ok", "extra": 1}),
        ] {
            assert_eq!(
                parse_ui_action("view.query", &bad),
                Err(ActionError::bad_request()),
                "args {bad:?}"
            );
        }
    }

    #[test]
    fn theme_only_accepts_three_values() {
        for (name, theme) in [
            ("dark", ThemeChoice::Dark),
            ("light", ThemeChoice::Light),
            ("paper", ThemeChoice::Paper),
        ] {
            assert_eq!(
                parse_ui_action("settings.set", &json!({"key": "theme", "value": name})).unwrap(),
                UiTestAction::SetTheme(theme)
            );
        }
        for bad in [
            json!({"key": "theme", "value": "Dark"}),
            json!({"key": "theme", "value": "neon"}),
            json!({"key": "theme", "value": ""}),
            json!({"key": "theme", "value": 1}),
            json!({"key": "theme", "value": null}),
            json!({"key": "theme"}),
            json!({"value": "dark"}),
            json!({"key": "theme", "value": "dark", "extra": 1}),
            json!({"key": "lang", "value": "en"}),
            json!({"key": "autoStart", "value": true}),
            json!({"key": "", "value": "dark"}),
        ] {
            assert_eq!(
                parse_ui_action("settings.set", &bad),
                Err(ActionError::bad_request()),
                "args {bad}"
            );
        }
    }

    #[test]
    fn scale_rejects_nan_inf_and_out_of_range() {
        for (value, expected) in [
            (0.85_f64, 0.85_f64),
            (1.5, 1.5),
            (1.3, 1.3),
            (1.0, 1.0),
        ] {
            assert_eq!(
                parse_ui_action("settings.set", &json!({"key": "uiScale", "value": value})).unwrap(),
                UiTestAction::SetScale(expected)
            );
        }
        for bad in [
            json!({"key": "uiScale", "value": 0.849}),
            json!({"key": "uiScale", "value": 1.501}),
            json!({"key": "uiScale", "value": 0.0}),
            json!({"key": "uiScale", "value": -1.0}),
            json!({"key": "uiScale", "value": "1.3"}),
            json!({"key": "uiScale", "value": true}),
            json!({"key": "uiScale", "value": null}),
            json!({"key": "uiScale", "value": f64::NAN}),
            json!({"key": "uiScale", "value": f64::INFINITY}),
            json!({"key": "uiScale", "value": f64::NEG_INFINITY}),
            json!({"key": "uiScale"}),
            json!({"value": 1.2}),
            json!({"key": "uiScale", "value": 1.2, "extra": 1}),
        ] {
            assert_eq!(
                parse_ui_action("settings.set", &bad),
                Err(ActionError::bad_request()),
                "args {bad}"
            );
        }
        // The clamp helper still normalizes non-finite input defensively.
        assert_eq!(super::super::clamp_ui_scale(f64::NAN), 1.1);
        assert_eq!(super::super::clamp_ui_scale(f64::INFINITY), 1.1);
        assert_eq!(super::super::clamp_ui_scale(-1.0), 0.85);
    }

    #[test]
    fn unknown_action_never_increments_seq() {
        let mut seq = 41u64;
        for (name, args) in [
            ("sync.all", json!({})),
            ("pair", json!({})),
            ("update.check", json!({})),
            ("export.csv", json!({})),
            ("open.dir", json!({})),
            ("app.clear", json!({})),
            ("shutdown", json!({})),
            ("app.ping ", json!({})),
            ("", json!({})),
        ] {
            assert_eq!(
                sequence_action(&mut seq, name, &args),
                Err(ActionError::unknown_action()),
                "action {name:?}"
            );
            assert_eq!(seq, 41, "unknown action {name:?} must not advance action_seq");
        }
        // Known action with bad args is bad_request and also does not advance.
        for (name, args) in [
            ("app.ping", json!({"x": 1})),
            ("nav.open", json!({"page": "pair"})),
            ("view.query", json!({"text": "a\nb"})),
            ("settings.set", json!({"key": "theme", "value": "neon"})),
            ("settings.set", json!({"key": "uiScale", "value": 9.0})),
        ] {
            assert_eq!(
                sequence_action(&mut seq, name, &args),
                Err(ActionError::bad_request()),
                "action {name:?} {args}"
            );
            assert_eq!(seq, 41, "bad args for {name:?} must not advance action_seq");
        }
        let (parsed, next) = sequence_action(&mut seq, "app.ping", &json!({})).unwrap();
        assert_eq!(parsed, UiTestAction::Ping);
        assert_eq!(next, 42);
        assert_eq!(seq, 42);
        // Repeating an idempotent action keeps advancing the sequence.
        let (_, next) = sequence_action(&mut seq, "view.query", &json!({"text": "same"})).unwrap();
        assert_eq!(next, 43);
        let (_, next) = sequence_action(&mut seq, "view.query", &json!({"text": "same"})).unwrap();
        assert_eq!(next, 44);
    }

    #[test]
    fn parse_does_not_log_or_echo_rejected_content() {
        let err = parse_ui_action("settings.set", &json!({"key": "theme", "value": "SECRET-2731"}))
            .unwrap_err();
        let rendered = format!("{err:?} {} {}", err.code, err.message);
        assert!(!rendered.contains("SECRET-2731"), "{rendered}");
        let err = parse_ui_action("SECRET-ACTION", &json!({})).unwrap_err();
        let rendered = format!("{err:?} {} {}", err.code, err.message);
        assert!(!rendered.contains("SECRET-ACTION"), "{rendered}");
    }
}
