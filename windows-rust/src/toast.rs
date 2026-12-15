//! Bottom-right SMS toast cards, modelled after MiHomeHub's HotkeyToastWindow.
//!
//! One transparent, undecorated, always-on-top Tauri window (`toast`) hosts a
//! small HTML/CSS card stack. Rust owns the data: a bounded stack of cards
//! (newest on top), the window height that fits the stack, its bottom-right
//! anchor inside the Windows work area, and the lifetime commands the page
//! calls back into. The page only renders and animates what it is given.
//!
//! The window is created lazily on the first toast and is always
//! non-activatable, so a new SMS never steals focus from what the user is
//! doing. Clicking a card opens the main window on that conversation.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Mutex;

use serde::Serialize;
use serde_json::json;
use tauri::window::Color;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

use crate::app::{emit_event, show_window, AppState, APP_NAME};
use crate::i18n::t;

pub const WINDOW_LABEL: &str = "toast";
/// At most this many cards are kept; older ones drop off the bottom.
pub const MAX_CARDS: usize = 5;
/// Auto-dismiss time per card (animation pauses while hovered in the page).
pub const CARD_DURATION_MS: u64 = 9000;

/// Card geometry in logical pixels — keep in sync with `web/ui/toast.css`.
pub const CARD_W: f64 = 356.0;
pub const CARD_H: f64 = 92.0;
pub const CARD_GAP: f64 = 10.0;
/// Transparent padding around the stack inside the window, so the drop shadow
/// and the slide-in animation are not clipped.
pub const PAD_X: f64 = 20.0;
pub const PAD_TOP: f64 = 14.0;
pub const PAD_BOTTOM: f64 = 24.0;
pub const WINDOW_W: f64 = CARD_W + PAD_X * 2.0;
/// Gap between the window and the work area's right / bottom edges.
pub const EDGE_RIGHT: f64 = 4.0;
pub const EDGE_BOTTOM: f64 = 0.0;

/// Logical window height that fits `cards` cards.
pub fn window_height(cards: usize) -> f64 {
    if cards == 0 {
        return 0.0;
    }
    PAD_TOP
        + PAD_BOTTOM
        + cards as f64 * CARD_H
        + cards.saturating_sub(1) as f64 * CARD_GAP
}

/// Physical work area of the primary monitor (`SPI_GETWORKAREA`), excluding
/// the taskbar and any docked app bars.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkArea {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// Bottom-right anchor: the window's bottom-right corner sits `edge_right` /
/// `edge_bottom` physical pixels inside the work area's corner. Clamped so the
/// top-left corner never leaves the work area.
pub fn anchor_position(
    work: WorkArea,
    phys_w: u32,
    phys_h: u32,
    edge_right: i32,
    edge_bottom: i32,
) -> (i32, i32) {
    let x = work.right - phys_w as i32 - edge_right;
    let y = work.bottom - phys_h as i32 - edge_bottom;
    (x.max(work.left), y.max(work.top))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewToast {
    pub phone_id: String,
    pub address: String,
    pub title: String,
    pub body: String,
    pub date: i64,
}

/// A card as sent to the page (`camelCase` JSON).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToastCard {
    pub id: u64,
    pub phone_id: String,
    pub address: String,
    pub title: String,
    pub body: String,
    pub date: i64,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToastLabels {
    pub close: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToastPayload {
    /// Newest first — the page renders them top to bottom in this order.
    pub cards: Vec<ToastCard>,
    pub theme: String,
    pub labels: ToastLabels,
}

/// Pure card stack (no Tauri types) so the ordering / cap rules are unit-tested.
#[derive(Debug, Default)]
pub struct ToastStack {
    cards: VecDeque<ToastCard>,
    next_id: u64,
}

impl ToastStack {
    /// Adds a card on top, assigning it the next id. Excessive cards fall off
    /// the bottom. Returns the stored card.
    pub fn push(&mut self, toast: NewToast) -> ToastCard {
        self.push_with_duration(toast, CARD_DURATION_MS)
    }

    /// Like [`push`](Self::push) but with an explicit auto-dismiss time.
    pub fn push_with_duration(&mut self, toast: NewToast, duration_ms: u64) -> ToastCard {
        self.next_id += 1;
        let card = ToastCard {
            id: self.next_id,
            phone_id: toast.phone_id,
            address: toast.address,
            title: toast.title,
            body: toast.body,
            date: toast.date,
            duration_ms,
        };
        self.cards.push_front(card.clone());
        while self.cards.len() > MAX_CARDS {
            self.cards.pop_back();
        }
        card
    }

    pub fn remove(&mut self, id: u64) -> Option<ToastCard> {
        let index = self.cards.iter().position(|card| card.id == id)?;
        self.cards.remove(index)
    }

    pub fn len(&self) -> usize {
        self.cards.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }

    /// Snapshot, newest first.
    pub fn cards(&self) -> Vec<ToastCard> {
        self.cards.iter().cloned().collect()
    }
}

#[derive(Default)]
struct ToastInner {
    stack: ToastStack,
    /// Set once `toast.html` has subscribed to `toast:update`; events emitted
    /// before that would be lost, so nothing is sent until the page says hello.
    ready: bool,
}

/// Managed Tauri state for the toast window.
#[derive(Default)]
pub struct ToastState {
    inner: Mutex<ToastInner>,
}

/// Queue a toast. Safe to call from any thread (the sync worker calls it).
pub fn push(app: &AppHandle, toast: NewToast) {
    push_with_duration(app, toast, CARD_DURATION_MS);
}

/// Queue a toast with an explicit auto-dismiss time in milliseconds. The demo
/// uses a longer lifetime so the cards stay up long enough to inspect.
pub fn push_with_duration(app: &AppHandle, toast: NewToast, duration_ms: u64) {
    {
        let state = app.state::<ToastState>();
        let mut inner = state.inner.lock().unwrap();
        inner.stack.push_with_duration(toast, duration_ms);
    }
    schedule_render(app);
}

fn schedule_render(app: &AppHandle) {
    let handle = app.clone();
    if let Err(err) = app.run_on_main_thread(move || render(&handle)) {
        eprintln!("[toast] cannot schedule render: {err}");
    }
}

// ------------------------------------------------------------------- window

#[cfg(windows)]
fn work_area() -> Option<WorkArea> {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETWORKAREA, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };
    let mut rect = RECT::default();
    let result = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut rect as *mut RECT as *mut core::ffi::c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    result.ok().map(|_| WorkArea {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    })
}

#[cfg(not(windows))]
fn work_area() -> Option<WorkArea> {
    None
}

fn fallback_work_area(app: &AppHandle) -> WorkArea {
    app.primary_monitor()
        .ok()
        .flatten()
        .map(|monitor| {
            let position = monitor.position();
            let size = monitor.size();
            WorkArea {
                left: position.x,
                top: position.y,
                right: position.x + size.width as i32,
                bottom: position.y + size.height as i32,
            }
        })
        .unwrap_or(WorkArea {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        })
}

fn ensure_window(app: &AppHandle) -> Option<WebviewWindow> {
    if let Some(existing) = app.get_webview_window(WINDOW_LABEL) {
        return Some(existing);
    }
    let built = WebviewWindowBuilder::new(
        app,
        WINDOW_LABEL,
        WebviewUrl::App(PathBuf::from("ui/toast.html")),
    )
    .title(APP_NAME)
    .inner_size(WINDOW_W, window_height(1))
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .background_color(Color(0, 0, 0, 0))
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(false)
    .maximizable(false)
    .minimizable(false)
    .closable(false)
    // WS_EX_NOACTIVATE: showing the card never takes focus from the user.
    .focusable(false)
    .focused(false)
    .visible(false)
    .build();
    match built {
        Ok(window) => Some(window),
        Err(err) => {
            eprintln!("[toast] window creation failed: {err}");
            None
        }
    }
}

fn current_theme(app: &AppHandle) -> String {
    let state = app.state::<AppState>();
    let store = state.store.lock().unwrap();
    match store.setting_str("theme", "dark").as_str() {
        "light" => "light".to_string(),
        _ => "dark".to_string(),
    }
}

fn render(app: &AppHandle) {
    let (cards, ready) = {
        let state = app.state::<ToastState>();
        let inner = state.inner.lock().unwrap();
        (inner.stack.cards(), inner.ready)
    };
    // Nothing to show: clear the page (so no stale card lingers in the DOM)
    // and hide the window if it has already been created.
    if cards.is_empty() {
        if let Some(window) = app.get_webview_window(WINDOW_LABEL) {
            let payload = ToastPayload {
                cards: Vec::new(),
                theme: current_theme(app),
                labels: ToastLabels { close: t("关闭", &[]) },
            };
            let _ = window.emit("toast:update", payload);
            let _ = window.hide();
        }
        return;
    }
    // Create the window (hidden) on the first card, even before the page has
    // reported ready — otherwise `toast_ready` could never arrive because the
    // page would never be loaded. Once the page says hello, `toast_ready`
    // schedules another render that emits this already-queued card.
    let Some(window) = ensure_window(app) else {
        return;
    };
    if !ready {
        return;
    }
    let payload = ToastPayload {
        cards: cards.clone(),
        theme: current_theme(app),
        labels: ToastLabels { close: t("关闭", &[]) },
    };
    if let Err(err) = window.emit("toast:update", payload) {
        eprintln!("[toast] emit failed: {err}");
    }
    place_window(app, &window, window_height(cards.len()));
    if let Err(err) = show_without_activating(&window) {
        eprintln!("[toast] show failed: {err}");
    }
}

fn place_window(app: &AppHandle, window: &WebviewWindow, logical_height: f64) {
    let scale = window.scale_factor().unwrap_or(1.0);
    let phys_w = (WINDOW_W * scale).round().max(1.0) as u32;
    let phys_h = (logical_height * scale).round().max(1.0) as u32;
    let work = work_area().unwrap_or_else(|| fallback_work_area(app));
    let (x, y) = anchor_position(
        work,
        phys_w,
        phys_h,
        (EDGE_RIGHT * scale).round() as i32,
        (EDGE_BOTTOM * scale).round() as i32,
    );
    let _ = window.set_size(PhysicalSize::new(phys_w, phys_h));
    let _ = window.set_position(PhysicalPosition::new(x, y));
}

/// Show the toast window without giving it the foreground / focus. Tauri's
/// `WebviewWindow::show()` calls `ShowWindow(SW_SHOW)`, which activates the
/// window even with `WS_EX_NOACTIVATE`; `SW_SHOWNOACTIVATE` only makes it
/// visible. A new SMS must never pull focus away from what the user is doing.
#[cfg(windows)]
fn show_without_activating(window: &WebviewWindow) -> Result<(), String> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_SHOWNOACTIVATE};
    let raw = window.hwnd().map_err(|err| err.to_string())?.0;
    unsafe {
        let _ = ShowWindow(HWND(raw), SW_SHOWNOACTIVATE);
    }
    Ok(())
}

#[cfg(not(windows))]
fn show_without_activating(window: &WebviewWindow) -> Result<(), String> {
    window.show().map_err(|err| err.to_string())
}

// ------------------------------------------------------------------ commands

/// Called by `toast.html` once it has subscribed to `toast:update`.
#[tauri::command]
pub fn toast_ready(app: AppHandle) {
    {
        let state = app.state::<ToastState>();
        let mut inner = state.inner.lock().unwrap();
        inner.ready = true;
    }
    schedule_render(&app);
}

/// Called by the page when a card's dwell time is over or its × was clicked.
#[tauri::command]
pub fn toast_dismiss(app: AppHandle, id: u64) {
    {
        let state = app.state::<ToastState>();
        let mut inner = state.inner.lock().unwrap();
        inner.stack.remove(id);
    }
    schedule_render(&app);
}

/// Called when a card body is clicked: bring the main window forward and tell
/// it to open that conversation.
#[tauri::command]
pub fn toast_open(app: AppHandle, id: u64) {
    let card = {
        let state = app.state::<ToastState>();
        let mut inner = state.inner.lock().unwrap();
        inner.stack.remove(id)
    };
    schedule_render(&app);
    let Some(card) = card else {
        schedule_render(&app);
        return;
    };
    show_window(&app);
    emit_event(
        &app,
        "toast:open",
        json!({ "phoneId": card.phone_id, "address": card.address }),
    );
    // Render last: bringing the main window forward can pump queued messages,
    // so hide the toast only after the foreground switch is fully done.
    schedule_render(&app);
}

/// Development aid: `--toast-demo` in `boot` pushes a few sample cards through
/// the same path real new-SMS notifications use. Never runs without the flag.
pub fn demo(app: &AppHandle) {
    // Long-lived by default so the cards can be inspected; set
    // SMSGLASS_TOAST_DEMO_MS to exercise the real auto-dismiss timing.
    let duration_ms = std::env::var("SMSGLASS_TOAST_DEMO_MS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(120_000);
    let samples = [
        ("10086", "【中国移动】您本月套餐内流量已使用 80%，剩余 6.2GB，回复 CXLL 可随时查询。", 1),
        ("10010", "【中国联通】验证码 482913，您正在登录，5 分钟内有效，请勿泄露给他人。", 2),
        ("+8613800138000", "这是一条演示短信：新的短信到达时会在桌面右下角弹出这样的提醒卡片。", 3),
    ];
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    for (address, body, index) in samples {
        push_with_duration(
            app,
            NewToast {
                phone_id: "demo".to_string(),
                address: address.to_string(),
                title: t("新短信 · {addr}", &[("addr", address)]),
                body: body.to_string(),
                date: now - (3 - index) * 60_000,
            },
            duration_ms,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(address: &str) -> NewToast {
        NewToast {
            phone_id: "p1".to_string(),
            address: address.to_string(),
            title: format!("新短信 · {address}"),
            body: format!("body for {address}"),
            date: 1_700_000_000_000,
        }
    }

    #[test]
    fn stack_is_newest_first_with_incremental_ids() {
        let mut stack = ToastStack::default();
        let a = stack.push(sample("A"));
        let b = stack.push(sample("B"));
        assert_eq!(a.id, 1);
        assert_eq!(b.id, 2);
        let cards = stack.cards();
        assert_eq!(cards.iter().map(|c| c.address.as_str()).collect::<Vec<_>>(), vec!["B", "A"]);
        assert_eq!(cards[0].duration_ms, CARD_DURATION_MS);
    }

    #[test]
    fn stack_keeps_only_the_newest_five() {
        let mut stack = ToastStack::default();
        for i in 0..8 {
            stack.push(sample(&format!("n{i}")));
        }
        assert_eq!(stack.len(), MAX_CARDS);
        let addresses: Vec<String> = stack.cards().into_iter().map(|c| c.address).collect();
        assert_eq!(addresses, vec!["n7", "n6", "n5", "n4", "n3"]);
    }

    #[test]
    fn remove_dismisses_by_id_only() {
        let mut stack = ToastStack::default();
        let a = stack.push(sample("A"));
        let b = stack.push(sample("B"));
        assert!(stack.remove(999).is_none());
        assert_eq!(stack.remove(a.id), Some(a));
        assert_eq!(stack.len(), 1);
        assert_eq!(stack.remove(b.id).map(|c| c.address), Some("B".to_string()));
        assert!(stack.is_empty());
        // Ids keep increasing after removals, so stale page commands can't hit
        // a newer card that reused the id.
        let c = stack.push(sample("C"));
        assert_eq!(c.id, 3);
    }

    #[test]
    fn window_height_grows_with_the_stack() {
        assert_eq!(window_height(0), 0.0);
        assert_eq!(window_height(1), PAD_TOP + PAD_BOTTOM + CARD_H);
        assert_eq!(
            window_height(2),
            PAD_TOP + PAD_BOTTOM + 2.0 * CARD_H + CARD_GAP
        );
        assert_eq!(
            window_height(MAX_CARDS),
            PAD_TOP + PAD_BOTTOM + MAX_CARDS as f64 * CARD_H + (MAX_CARDS - 1) as f64 * CARD_GAP
        );
        // Each extra card adds exactly one card + one gap.
        assert_eq!(window_height(4) - window_height(3), CARD_H + CARD_GAP);
    }

    #[test]
    fn anchors_to_work_area_bottom_right() {
        // 1920x1080 screen with a 48px taskbar: work area ends at y=1032.
        let work = WorkArea { left: 0, top: 0, right: 1920, bottom: 1032 };
        let w = (WINDOW_W * 1.5) as u32; // 150% DPI
        let h = (window_height(2) * 1.5) as u32;
        let edge_r = (EDGE_RIGHT * 1.5) as i32;
        let edge_b = (EDGE_BOTTOM * 1.5) as i32;
        let (x, y) = anchor_position(work, w, h, edge_r, edge_b);
        assert_eq!(x + w as i32 + edge_r, work.right);
        assert_eq!(y + h as i32, work.bottom);
    }

    #[test]
    fn anchor_respects_work_area_origin_and_clamps() {
        // Secondary-style work area not starting at (0, 0).
        let work = WorkArea { left: -1920, top: 40, right: 0, bottom: 1120 };
        let (x, y) = anchor_position(work, 396, 200, 4, 0);
        assert_eq!((x, y), (-400, 920));
        // Window taller than the work area: never placed above the work area.
        let (x, y) = anchor_position(work, 396, 5000, 4, 0);
        assert_eq!((x, y), (-400, 40));
        // Wider than the work area: pinned to the left edge.
        let (x, _) = anchor_position(work, 9999, 200, 4, 0);
        assert_eq!(x, -1920);
    }
}
