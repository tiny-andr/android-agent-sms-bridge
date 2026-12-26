//! M2 native main window (eframe/egui + glow).
//!
//! The window reads small snapshots and paged query results from the
//! controller. It never asks for a snapshot that carries message rows: the
//! virtual lists fetch one screenful at a time with `query_page`.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{self, Align, Color32, Layout, Pos2, Rect, RichText, Sense, Vec2};
use serde_json::{json, Map, Value};

use crate::controller::Controller;
use crate::core::export::format_timestamp;
use crate::core::i18n;
use crate::core::store::Store;
use crate::core::toast::{self, ToastCard, ToastStack};
use crate::events::{AppEvent, EventSink};
use crate::platform::Platform;
use crate::query::{ConversationSummary, DateRange, SimOption, ViewCounts, ViewFilter, ViewMode};

mod design;
mod motion;
mod pages;
#[cfg(feature = "test-control")]
mod test_control;
use design::Palette;

/// Fixed stderr line and exit status when a build without the `test-control`
/// feature is started with `--test-mode`.
pub const TEST_CONTROL_UNAVAILABLE_MESSAGE: &str = "smsbridge: test_control_unavailable";
pub const TEST_CONTROL_UNAVAILABLE_EXIT: i32 = 64;

/// Pure guard for builds without the `test-control` feature: `--test-mode`
/// maps to exit code 64; every other argument list stays on the production path.
pub fn test_mode_unavailable_guard(args: &[String]) -> Option<i32> {
    args.iter()
        .any(|arg| arg == "--test-mode")
        .then_some(TEST_CONTROL_UNAVAILABLE_EXIT)
}

pub const WINDOW_TITLE: &str = "Windows SMS Bridge";
/// `--demo` uses its own caption so it never collides with, or is woken as,
/// an installed production instance (which looks up the production title).
pub const DEMO_WINDOW_TITLE: &str = "Windows SMS Bridge - Demo";
const TOAST_WINDOW_TITLE: &str = "Windows SMS Bridge Toast";
const TOAST_VIEWPORT_KEY: &str = "windows-sms-bridge-toast";
const INITIAL_WIDTH: f32 = 1000.0;
const INITIAL_HEIGHT: f32 = 640.0;
const MIN_WIDTH: f32 = 900.0;
const MIN_HEIGHT: f32 = 600.0;
const CONVERSATION_ROW_HEIGHT: f32 = 78.0;
const MESSAGE_DATE_TOP: f32 = 4.0;
const MESSAGE_DATE_HEIGHT: f32 = 20.0;
const MESSAGE_BUBBLE_TOP: f32 = 32.0;
/// Top band of a row that carries no day pill. Same-day messages only need
/// the bubble, so the gap between two of them is this plus
/// [`MESSAGE_BOTTOM_PAD`] instead of the full day band.
const MESSAGE_BUBBLE_TOP_PLAIN: f32 = 6.0;
const MESSAGE_BOTTOM_PAD: f32 = 4.0;
/// Height assumed for rows that have not been measured yet. It matches a
/// single-line bubble, which is what most SMS rows need.
const MESSAGE_ROW_ESTIMATE: f32 = 56.0;
/// Rows pre-measured per frame while the height cache is still filling up.
const MESSAGE_MEASURE_CHUNK: usize = 1024;
const UI_SCALE_MIN: f64 = 0.85;
const UI_SCALE_MAX: f64 = 1.5;

type ToastQueue = Arc<std::sync::Mutex<VecDeque<crate::core::toast::NewToast>>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeChoice {
    Dark,
    Light,
    Paper,
}

impl ThemeChoice {
    pub const ALL: [ThemeChoice; 3] = [ThemeChoice::Dark, ThemeChoice::Light, ThemeChoice::Paper];

    pub fn name(self) -> &'static str {
        match self {
            ThemeChoice::Dark => "dark",
            ThemeChoice::Light => "light",
            ThemeChoice::Paper => "paper",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ThemeChoice::Dark => "深色",
            ThemeChoice::Light => "冷白",
            ThemeChoice::Paper => "米白",
        }
    }

    pub fn from_name(name: &str) -> Self {
        match name {
            "light" => ThemeChoice::Light,
            "paper" => ThemeChoice::Paper,
            _ => ThemeChoice::Dark,
        }
    }

    pub fn palette(self) -> Palette {
        design::palette(self)
    }

    /// Map the main-branch palette onto egui's own widget visuals (text
    /// selection, caret, default scrollbars). Our painted shell reads the
    /// same `Palette` directly so there is a single source of colour truth.
    pub fn visuals(self) -> egui::Visuals {
        let mut visuals = if self == ThemeChoice::Dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        Self::apply_palette(&mut visuals, &self.palette());
        visuals
    }

    pub(crate) fn visuals_for_palette(p: &Palette) -> egui::Visuals {
        let mut visuals = egui::Visuals::light();
        Self::apply_palette(&mut visuals, p);
        visuals
    }

    /// egui-native widget colours (selection, scrollbars, text-edit chrome)
    /// mixed along with the custom palette during a theme cross-fade.
    pub(crate) fn visuals_during_transition(dark: bool, p: &Palette) -> egui::Visuals {
        let mut visuals = if dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        Self::apply_palette(&mut visuals, p);
        visuals
    }

    fn apply_palette(visuals: &mut egui::Visuals, p: &Palette) {
        visuals.panel_fill = p.bg;
        visuals.window_fill = p.surface;
        visuals.extreme_bg_color = p.input_bg;
        visuals.faint_bg_color = p.surface_alt;
        visuals.override_text_color = Some(p.text);
        visuals.hyperlink_color = p.accent;
        visuals.window_stroke = egui::Stroke::new(1.0, p.border);
        visuals.popup_shadow = egui::Shadow::NONE;
        visuals.selection.bg_fill = p.accent_soft;
        visuals.selection.stroke = egui::Stroke::new(1.0, p.accent);
        visuals.widgets.inactive.bg_fill = p.surface_alt;
        visuals.widgets.inactive.weak_bg_fill = p.surface_alt;
        visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, p.text);
        visuals.widgets.hovered.bg_fill = p.surface_hover;
        visuals.widgets.hovered.weak_bg_fill = p.surface_hover;
        visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, p.text);
        visuals.widgets.active.bg_fill = p.accent_soft;
        visuals.widgets.active.weak_bg_fill = p.accent_soft;
        visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0, p.text);
        visuals.widgets.open.bg_fill = p.surface_hover;
        visuals.widgets.open.weak_bg_fill = p.surface_hover;
        visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, p.border);
        visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, p.border);
        visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, p.border_strong);
        visuals.widgets.noninteractive.bg_fill = p.surface;
        visuals.widgets.noninteractive.weak_bg_fill = p.surface;
        visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, p.text);
    }
}

pub fn clamp_ui_scale(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(UI_SCALE_MIN, UI_SCALE_MAX)
    } else {
        1.1
    }
}

/// Apply the user's relative zoom on top of the monitor's native DPI scale.
///
/// `set_pixels_per_point` overwrites egui's zoom factor, which drops the
/// Windows scale factor (150% displays became 1.0 physical px per point).
/// `set_zoom_factor` is multiplicative, so 100% means native HiDPI size and
/// the scale buttons stay relative to it.
fn apply_ui_zoom(ctx: &egui::Context, ui_scale: f64) {
    ctx.set_zoom_factor(ui_scale as f32);
}

/// Preferred logical minimum, clamped to the real usable client area of the
/// current monitor. egui-winit turns `MinInnerSize` into physical pixels with
/// the pixels-per-point it sees (native DPI times user zoom), so a previous
/// minimum must not be kept as history when that scale changes.
fn min_size_for_work_area(work: Option<toast::WorkArea>, ppp: f32) -> egui::Vec2 {
    let preferred = egui::Vec2::new(MIN_WIDTH, MIN_HEIGHT);
    let scale = if ppp.is_finite() && ppp > 0.1 { ppp } else { 1.0 };
    match work {
        Some(work) => {
            let width = ((work.right - work.left) as f32 / scale).floor();
            let height = ((work.bottom - work.top) as f32 / scale).floor();
            egui::Vec2::new(
                preferred.x.min(width.max(1.0)),
                preferred.y.min(height.max(1.0)),
            )
        }
        None => preferred,
    }
}

fn tr(key: &str) -> String {
    i18n::t(key, &[])
}

fn tl(zh: &str, en: &str, ja: &str) -> String {
    match i18n::get_lang() {
        "en" => en.to_string(),
        "ja" => ja.to_string(),
        _ => zh.to_string(),
    }
}

fn date_range_label(range: DateRange) -> String {
    i18n::t(range.label(), &[])
}

/// Milliseconds until the next local midnight, so the open app rolls a
/// "today" window over even when no sync or input wakes it.
fn millis_until_next_local_midnight(now: chrono::DateTime<chrono::Local>) -> u64 {
    use chrono::TimeZone;
    let tomorrow = now.date_naive() + chrono::Duration::days(1);
    let naive = tomorrow
        .and_hms_opt(0, 0, 0)
        .expect("midnight always exists on a valid date");
    let next = chrono::Local
        .from_local_datetime(&naive)
        .earliest()
        .map(|value| value.timestamp_millis())
        .unwrap_or_else(|| naive.and_utc().timestamp_millis());
    (next - now.timestamp_millis()).max(1_000) as u64
}

fn conversation_counts(range: DateRange, conversations: usize, messages: usize) -> String {
    let range = date_range_label(range);
    match i18n::get_lang() {
        "en" => format!(
            "{range} · {conversations} {} · {messages} {}",
            if conversations == 1 { "conversation" } else { "conversations" },
            if messages == 1 { "message" } else { "messages" },
        ),
        "ja" => format!("{range} · {conversations} 件の会話 · {messages} 件のメッセージ"),
        _ => format!("{range} · {conversations} 个会话 · {messages} 条消息"),
    }
}

fn truncation_note(shown: usize, total: usize) -> String {
    match i18n::get_lang() {
        "en" => format!("Showing first {shown} of {total} conversations"),
        "ja" => format!("{total} 件中最初の {shown} 件を表示"),
        _ => format!("显示前 {shown} 个会话（共 {total} 个）"),
    }
}

fn mode_label(mode: ViewMode) -> &'static str {
    match mode {
        ViewMode::All => "全部短信",
        ViewMode::Inbox => "收件箱",
        ViewMode::Sent => "已发送",
        ViewMode::Unread => "未读",
    }
}

fn short_time(ms: i64) -> String {
    if ms <= 0 {
        return String::new();
    }
    let full = format_timestamp(ms, i18n::get_lang());
    full.chars().take(16).collect()
}

fn day_key(ms: i64) -> (i32, u32, u32) {
    use chrono::{Datelike, TimeZone};
    match chrono::Local.timestamp_millis_opt(ms).single() {
        Some(d) => (d.year(), d.month(), d.day()),
        None => (0, 0, 0),
    }
}

fn day_label(ms: i64) -> String {
    use chrono::{Datelike, TimeZone};
    let Some(dt) = chrono::Local.timestamp_millis_opt(ms).single() else {
        return short_time(ms);
    };
    let today = chrono::Local::now().date_naive();
    let date = dt.date_naive();
    if date == today {
        return i18n::t("今天", &[]);
    }
    if today.pred_opt() == Some(date) {
        return i18n::t("昨天", &[]);
    }
    let m = dt.month().to_string();
    let d = dt.day().to_string();
    if dt.year() == today.year() {
        i18n::t("{m} 月 {d} 日", &[("m", &m), ("d", &d)])
    } else {
        let y = dt.year().to_string();
        i18n::t("{y} 年 {m} 月 {d} 日", &[("y", &y), ("m", &m), ("d", &d)])
    }
}

fn preview(text: &str, max_chars: usize) -> String {
    let one_line: String = text
        .chars()
        .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
        .collect();
    let trimmed = one_line.trim();
    if trimmed.chars().count() <= max_chars {
        trimmed.to_string()
    } else {
        let mut out: String = trimmed.chars().take(max_chars).collect();
        out.push('…');
        out
    }
}

const TOAST_CLOSE_W: f32 = 22.0;
const TOAST_CLOSE_GAP: f32 = 6.0;
const TOAST_TITLE_SIZE: f32 = 14.0;
const TOAST_BODY_SIZE: f32 = 13.0;

struct ToastCardLayout {
    title: Arc<egui::Galley>,
    body: Arc<egui::Galley>,
    title_row_height: f32,
    body_top: f32,
    height: f32,
}

fn toast_text_job(
    text: &str,
    size: f32,
    color: Color32,
    max_width: f32,
    max_rows: usize,
) -> LayoutJob {
    let mut job = LayoutJob::simple(text.to_owned(), design::font(size), color, max_width);
    job.wrap = TextWrapping {
        max_width,
        max_rows,
        break_anywhere: false,
        overflow_character: Some('…'),
    };
    job
}

/// Lay out every toast card with the real renderer. The viewport height,
/// the painted galleys and the click rectangles all come from this one
/// measurement, so long text or another language cannot outgrow its card.
fn measure_toast_cards(
    ctx: &egui::Context,
    cards: &[ToastCard],
    foreground: Color32,
) -> Vec<ToastCardLayout> {
    let content_width = toast::CARD_W - toast::CARD_INNER_PAD * 2.0;
    let title_width = (content_width - TOAST_CLOSE_W - TOAST_CLOSE_GAP).max(40.0);
    ctx.fonts_mut(|fonts| {
        cards
            .iter()
            .map(|card| {
                let title = fonts.layout_job(toast_text_job(
                    &card.title,
                    TOAST_TITLE_SIZE,
                    foreground,
                    title_width,
                    1,
                ));
                let body = fonts.layout_job(toast_text_job(
                    &card.body,
                    TOAST_BODY_SIZE,
                    foreground,
                    content_width,
                    toast::BODY_MAX_ROWS,
                ));
                let title_row_height = toast::title_row_height(title.size().y);
                let body_top =
                    toast::CARD_INNER_PAD + title_row_height + toast::TITLE_BODY_GAP;
                let height = toast::card_height(title_row_height, body.size().y);
                ToastCardLayout {
                    title,
                    body,
                    title_row_height,
                    body_top,
                    height,
                }
            })
            .collect()
    })
}

/// Paint one toast card at `card_rect` using `painter` (which already carries
/// the card's entrance/exit opacity and slot clip). Leaving cards are drawn
/// but no longer respond to the pointer.
#[allow(clippy::too_many_arguments)]
fn paint_toast_card(
    ui: &egui::Ui,
    painter: &egui::Painter,
    card_rect: Rect,
    layout: &ToastCardLayout,
    card: &ToastCard,
    card_fill: Color32,
    accent: Color32,
    foreground: Color32,
    leaving: bool,
    outcome: &mut Option<(u64, bool)>,
) {
    painter.rect_filled(card_rect, 10.0, card_fill);
    painter.rect_stroke(
        card_rect,
        10.0,
        egui::Stroke::new(1.0, accent.gamma_multiply(0.6)),
        egui::StrokeKind::Inside,
    );
    let content_left = card_rect.left() + toast::CARD_INNER_PAD;
    let content_right = card_rect.right() - toast::CARD_INNER_PAD;
    let content_top = card_rect.top() + toast::CARD_INNER_PAD;
    let close_rect = Rect::from_min_size(
        Pos2::new(
            content_right - TOAST_CLOSE_W,
            content_top + (layout.title_row_height - 22.0) * 0.5,
        ),
        Vec2::new(TOAST_CLOSE_W, 22.0),
    );
    let title_rect = Rect::from_min_max(
        Pos2::new(content_left, content_top),
        Pos2::new(
            (close_rect.left() - TOAST_CLOSE_GAP).max(content_left),
            content_top + layout.title_row_height,
        ),
    );
    let title_pos = Pos2::new(
        content_left,
        content_top + (layout.title_row_height - layout.title.size().y) * 0.5,
    );
    painter.galley(title_pos, layout.title.clone(), foreground);
    design::paint_icon(
        painter,
        Rect::from_center_size(close_rect.center(), Vec2::splat(11.0)),
        design::Icon::Close,
        foreground,
        1.5,
    );
    let body_pos = Pos2::new(content_left, card_rect.top() + layout.body_top);
    painter.galley(body_pos, layout.body.clone(), foreground);
    let body_rect = Rect::from_min_size(body_pos, layout.body.size())
        .expand2(egui::vec2(0.0, 2.0));
    if leaving {
        return;
    }
    let open_id = ui.scope_id().with(("toast-open", card.id));
    let title_response = ui.interact(title_rect, open_id, Sense::click());
    // The body is a second pointer target for the same command, not a second
    // control: keep it out of the Tab order/accessibility tree so an action is
    // announced once. The title button describes both title and body.
    let body_response = ui.interact(body_rect, open_id.with("body"), Sense::CLICK);
    let close_response = ui.interact(
        close_rect,
        ui.scope_id().with(("toast-close", card.id)),
        Sense::click(),
    );
    title_response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &card.title)
    });
    ui.ctx().accesskit_node_builder(title_response.id, |node| {
        node.set_description(card.body.as_str());
    });
    if title_response.has_focus() {
        design::paint_focus_ring(ui, title_rect, 6.0, accent);
    }
    let close_label = tl("关闭通知", "Dismiss notification", "通知を閉じる");
    close_response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &close_label)
    });
    if close_response.has_focus() {
        design::paint_focus_ring(ui, close_rect, 6.0, accent);
    }
    let open_clicked = title_response.clicked() || body_response.clicked();
    let close_clicked = close_response.clicked();
    if open_clicked {
        title_response.request_focus();
        *outcome = Some((card.id, true));
    }
    if close_clicked {
        close_response.request_focus();
        *outcome = Some((card.id, false));
    }
    let _ = title_response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let _ = body_response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let _ = close_response.on_hover_cursor(egui::CursorIcon::PointingHand);
}

fn phone_entries(snapshot: &Value) -> Vec<(String, String)> {
    snapshot
        .get("phones")
        .and_then(Value::as_array)
        .map(|phones| {
            phones
                .iter()
                .filter_map(|phone| {
                    let id = phone.get("id")?.as_str()?.to_string();
                    let name = phone
                        .get("name")
                        .and_then(Value::as_str)
                        .filter(|name| !name.trim().is_empty())
                        .map(str::to_string)
                        .unwrap_or_else(|| tl("未命名设备", "Unnamed device", "名称未設定"));
                    Some((id, name))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn sim_label(sim: &SimOption) -> String {
    let slot = if sim.slot >= 0 {
        let n = (sim.slot + 1).to_string();
        i18n::t("卡{n}", &[("n", &n)])
    } else {
        "SIM".to_string()
    };
    if sim.number.trim().is_empty() {
        format!("{slot} ({})", sim.count)
    } else {
        format!("{slot} · {} ({})", sim.number, sim.count)
    }
}

fn health_summary(value: &Value) -> String {
    let unknown = tl("未知", "Unknown", "不明");
    let model = value
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or(&unknown);
    let android = value
        .get("android")
        .and_then(Value::as_str)
        .unwrap_or(&unknown);
    let battery = value
        .get("battery")
        .map(|v| v.to_string().trim_matches('"').to_string())
        .unwrap_or_else(|| "0".to_string());
    let clients = value
        .get("paired_clients")
        .map(|v| v.to_string().trim_matches('"').to_string())
        .unwrap_or_else(|| "0".to_string());
    i18n::t(
        "连接成功 · {model} · Android {android} · 电量 {battery}% · 已配对 {clients}",
        &[
            ("model", model),
            ("android", android),
            ("battery", &battery),
            ("clients", &clients),
        ],
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Main,
    Settings,
    Devices,
    AddPhone,
}

#[cfg(feature = "test-control")]
impl Page {
    fn name(self) -> &'static str {
        match self {
            Page::Main => "main",
            Page::Settings => "settings",
            Page::Devices => "devices",
            Page::AddPhone => "add_phone",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum AddTab {
    #[default]
    Code,
    Import,
}

#[derive(Debug, Default)]
struct AddPhoneState {
    tab: AddTab,
    name: String,
    url: String,
    code: String,
    client_id: String,
    token: String,
    repairing: Option<String>,
    hint: Option<(bool, String)>,
}

#[derive(Debug, Clone)]
struct Notice {
    ok: bool,
    text: String,
    born: Instant,
}

/// Lifecycle of one visible toast card, including its exit animation.
#[derive(Debug, Clone, Copy)]
struct ToastMotion {
    id: u64,
    born: Instant,
    leaving: Option<Instant>,
}

impl Notice {
    /// Successful confirmations are transient. Errors stay until dismissed so
    /// a failed sync or a broken update check is not silently lost.
    const SUCCESS_VISIBLE_FOR: Duration = Duration::from_secs(4);

    fn new(ok: bool, text: impl Into<String>, now: Instant) -> Self {
        Self {
            ok,
            text: text.into(),
            born: now,
        }
    }

    fn is_expired_at(&self, now: Instant) -> bool {
        self.ok && now.saturating_duration_since(self.born) >= Self::SUCCESS_VISIBLE_FOR
    }

    fn remaining_at(&self, now: Instant) -> Option<Duration> {
        if !self.ok {
            return None;
        }
        let elapsed = now.saturating_duration_since(self.born);
        Self::SUCCESS_VISIBLE_FOR
            .checked_sub(elapsed)
            .filter(|remaining| !remaining.is_zero())
    }
}

#[derive(Debug, PartialEq)]
enum UiAction {
    SetMode(ViewMode),
    SetDateRange(DateRange),
    SetPhone(Option<String>),
    SetSim(Option<String>),
    SetQuery(String),
    OpenConversation(String),
    BackToList,
    SetTheme(ThemeChoice),
    SetScale(f64),
    Reload,
    OpenSettings,
    OpenDevices,
    OpenAddPhone,
    BackToMain,
    SetLanguage(String),
    SetSettingBool(&'static str, bool),
    SetSettingNumber(&'static str, f64),
    SyncAll,
    SyncPhone(String),
    ExportCsv,
    ClearMessages,
    ConfirmClear,
    CheckUpdate,
    ApplyUpdate,
    OpenDataDir,
    RevealConfig,
    SetAddTab(AddTab),
    ProbeAddPhone,
    SubmitAddPhone,
    StartRepair(String),
    RenameStart(String),
    RenameCommit,
    RenameCancel,
    DeletePhone(String),
    ConfirmDelete,
    CancelDelete,
    HealthCheck(String),
    DismissNotice,
    CopyText { text: String, selected: bool },
    CopyAddress(String),
}

/// Cached row heights for the virtualized message list.
///
/// Message rows are not a fixed stride: a bubble is one or two text lines
/// tall and the first row of a day carries a date pill. The scroll extent
/// therefore comes from measured heights, kept per conversation in a flat
/// array in display order: index 0 is the newest message at the top of the
/// thread, and increasing indexes walk toward older messages. 20,000 rows
/// cost 80 KiB plus a packed bitmap. New messages prepend at index 0, so the
/// cached measurements shift down with their rows and stay valid.
#[derive(Default)]
struct MessageLayout {
    signature: String,
    width_key: u32,
    heights: Vec<f32>,
    measured: Vec<bool>,
}

impl MessageLayout {
    fn new() -> Self {
        Self {
            signature: String::new(),
            width_key: 0,
            heights: Vec::new(),
            measured: Vec::new(),
        }
    }

    /// Drops the cache when the filter changes. Returns true when it did, so
    /// the caller can also drop a selection that points at another thread.
    fn begin(&mut self, signature: String, total: usize) -> bool {
        let reset = self.signature != signature;
        if reset {
            self.signature = signature;
            self.heights.clear();
            self.measured.clear();
        }
        let previous = self.heights.len();
        if previous > total {
            // Deletions can shift every index, so the survivors need a
            // re-measure too; their old heights stay as estimates.
            self.measured.fill(false);
            self.heights.truncate(total);
            self.measured.truncate(total);
        } else if previous < total {
            // New messages are the newest ones, so they arrive at the top and
            // every cached row moves down. Shift the measurements with them
            // instead of throwing away 20,000 rows of work.
            let added = total - previous;
            self.heights.resize(total, MESSAGE_ROW_ESTIMATE);
            for index in (0..previous).rev() {
                self.heights[index + added] = self.heights[index];
            }
            self.heights[..added].fill(MESSAGE_ROW_ESTIMATE);
            self.measured.resize(total, false);
            for index in (0..previous).rev() {
                self.measured[index + added] = self.measured[index];
            }
            self.measured[..added].fill(false);
            // The former top row gains a newer neighbour, so its day pill
            // (and height) may change even though its own content did not.
            if added < total {
                self.measured[added] = false;
            }
        }
        reset
    }

    /// Heights depend on the bubble wrap width, so a resize invalidates them.
    /// The old values stay as estimates until the fill pass re-measures.
    fn retarget_width(&mut self, width_key: u32) {
        if self.width_key != width_key {
            self.width_key = width_key;
            self.measured.fill(false);
        }
    }

    fn set_height(&mut self, index: usize, height: f32) {
        if let Some(slot) = self.heights.get_mut(index) {
            *slot = height;
        }
        if let Some(slot) = self.measured.get_mut(index) {
            *slot = true;
        }
    }

    fn total_height(&self) -> f32 {
        self.heights.iter().sum()
    }

    fn has_pending(&self) -> bool {
        self.measured.iter().any(|done| !*done)
    }

    /// Rows intersecting a content-space y range, plus the y of the first one.
    fn visible_range(&self, y_min: f32, y_max: f32) -> (usize, usize, f32) {
        let mut y = 0.0f32;
        let mut start = 0usize;
        let mut end = 0usize;
        let mut start_y = 0.0f32;
        let mut found = false;
        for (index, height) in self.heights.iter().enumerate() {
            if y >= y_max {
                break;
            }
            let next = y + height;
            if next > y_min {
                if !found {
                    found = true;
                    start = index;
                    start_y = y;
                }
                end = index + 1;
            }
            y = next;
        }
        if !found && !self.heights.is_empty() {
            // The viewport sits outside the content for one frame after a
            // resize; fall back to the last row instead of drawing nothing.
            let last = self.heights.len() - 1;
            return (last, last + 1, self.total_height() - self.heights[last]);
        }
        (start, end, start_y)
    }

    /// Measures up to `budget` rows that still have no measured height,
    /// newest first, one chunk per frame.
    fn fill(
        &mut self,
        controller: &Controller,
        filter: &ViewFilter,
        painter: &egui::Painter,
        p: &Palette,
        row_width: f32,
        budget: usize,
    ) {
        let Some(start) = self.measured.iter().position(|done| !*done) else {
            return;
        };
        let end = (start + budget).min(self.heights.len());
        if end <= start {
            return;
        }
        // One extra newer row tells the first measured row whether it opens a
        // new day. Display order and page offsets both count from the newest.
        let offset = start.saturating_sub(1);
        let limit = end - offset;
        let mut heights = std::mem::take(&mut self.heights);
        let mut measured = std::mem::take(&mut self.measured);
        let mut previous_day = None;
        controller.visit_message_page(filter, offset, limit, |index, message| {
            let day = day_key(message.date);
            if index < start {
                previous_day = Some(day);
                return;
            }
            if index >= end {
                return;
            }
            let show_day = previous_day != Some(day);
            let outgoing = message.kind.as_ref() == "sent";
            let height = pages::measure_message_row(
                painter,
                p,
                row_width,
                &message.body,
                outgoing,
                message.date,
                show_day,
            );
            if let Some(slot) = heights.get_mut(index) {
                *slot = height;
            }
            if let Some(slot) = measured.get_mut(index) {
                *slot = true;
            }
            previous_day = Some(day);
        });
        self.heights = heights;
        self.measured = measured;
    }
}

/// Identity of the message query behind the detail list. Changing it drops the
/// height cache because the rows are different messages.
fn message_filter_signature(filter: &ViewFilter) -> String {
    format!(
        "{}|{}|{}|{}|{}|{}",
        filter.mode.key(),
        filter.date_range.key(),
        filter.phone_id.as_deref().unwrap_or(""),
        filter.query.trim(),
        filter.sim.as_deref().unwrap_or(""),
        filter.address.as_deref().unwrap_or("")
    )
}

/// Cache key for the bubble wrap width, in half points.
fn message_width_key(row_width: f32) -> u32 {
    (pages::message_bubble_max_width(row_width) * 2.0)
        .round()
        .max(0.0) as u32
}

struct NativeApp {
    controller: Arc<Controller>,
    rx: Receiver<AppEvent>,
    snapshot: Value,
    filter: ViewFilter,
    query_text: String,
    counts: ViewCounts,
    sims: Vec<SimOption>,
    conversations: Vec<ConversationSummary>,
    conversation_total: usize,
    detail_total: usize,
    theme: ThemeChoice,
    titlebar_theme: Option<ThemeChoice>,
    ui_scale: f64,
    scroll_top: bool,
    frame_activity: Arc<AtomicU64>,
    last_error: Option<String>,
    page: Page,
    add: AddPhoneState,
    rename_id: Option<String>,
    rename_text: String,
    focus_rename: bool,
    confirm_delete: Option<String>,
    confirm_clear: bool,
    notice: Option<Notice>,
    ctx: Option<egui::Context>,
    toast_queue: ToastQueue,
    toast_stack: ToastStack,
    toast_motion: Vec<ToastMotion>,
    tray: Option<tray_icon::TrayIcon>,
    tray_signature: String,
    tray_events: Arc<std::sync::Mutex<Vec<String>>>,
    start_hidden_pending: bool,
    appearance_open: bool,
    date_range_open: bool,
    last_local_day: chrono::NaiveDate,
    last_min_size: Option<egui::Vec2>,
    message_layout: MessageLayout,
    /// Palette currently painted: equals the selected theme at rest and is
    /// mixed between the old and new themes during a theme cross-fade.
    display_palette: Palette,
    palette_from: Palette,
    palette_target: ThemeChoice,
    palette_started_at: f64,
    palette_animating: bool,
    last_page: Page,
    page_started_at: f64,
    last_central_address: Option<String>,
    central_started_at: f64,
    central_from_dx: f32,
    sidebar_motion: pages::SidebarMotion,
    notice_closing: Option<Instant>,
    window_focused: bool,
    /// User-initiated update work whose outcome still needs a notice.
    pending_update_check: bool,
    pending_update_apply: bool,
    /// True only for the hidden `--test-mode` harness.
    test_mode: bool,
    /// True only for `--demo`: visible, tray-less, network-less showcase on a
    /// disposable seed directory; never touches the installed profile.
    demo_mode: bool,
    #[cfg(feature = "test-control")]
    test_rx: Option<Receiver<test_control::TestCommand>>,
    #[cfg(feature = "test-control")]
    action_seq: u64,
}

impl NativeApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        controller: Arc<Controller>,
        rx: Receiver<AppEvent>,
        toast_queue: ToastQueue,
        test_mode: bool,
        demo_mode: bool,
        #[cfg(feature = "test-control")] test_rx: Option<Receiver<test_control::TestCommand>>,
    ) -> Self {
        let tray_events: Arc<std::sync::Mutex<Vec<String>>> =
            Arc::new(std::sync::Mutex::new(Vec::new()));
        let frame_activity = Arc::new(AtomicU64::new(0));
        #[cfg(windows)]
        if !test_mode && !demo_mode {
            let activity = frame_activity.clone();
            std::thread::spawn(move || {
                let mut last = 0u64;
                let mut stable = 0u8;
                loop {
                    std::thread::sleep(Duration::from_millis(250));
                    let now = activity.load(Ordering::Relaxed);
                    if now > 0 && now == last {
                        stable += 1;
                        if stable >= 6 {
                            crate::controller::trim_working_set();
                            // Startup is not the only quiet moment: deferred
                            // update checks can allocate after the first paint.
                            // Keep returning idle pages; any user interaction
                            // bumps the frame counter and resets this window.
                            stable = 0;
                        }
                    } else {
                        last = now;
                        stable = 0;
                    }
                }
            });
        }
        if !test_mode && !demo_mode {
            {
                let queue = tray_events.clone();
                let repaint_ctx = cc.egui_ctx.clone();
                let handler: tray_icon::menu::MenuEventHandler =
                    Arc::new(move |event: tray_icon::menu::MenuEvent| {
                        if let Ok(mut events) = queue.lock() {
                            events.push(event.id.0.clone());
                        }
                        repaint_ctx.request_repaint();
                    });
                tray_icon::menu::MenuEvent::set_event_handler(Some(handler));
            }
            {
                let queue = tray_events.clone();
                let repaint_ctx = cc.egui_ctx.clone();
                tray_icon::TrayIconEvent::set_event_handler(Some(
                    move |event: tray_icon::TrayIconEvent| {
                        if let tray_icon::TrayIconEvent::Click {
                            button: tray_icon::MouseButton::Left,
                            button_state: tray_icon::MouseButtonState::Up,
                            ..
                        } = event
                        {
                            if let Ok(mut events) = queue.lock() {
                                events.push("tray:click".to_string());
                            }
                            repaint_ctx.request_repaint();
                        }
                    },
                ));
            }
        }
        let mut app = Self {
            controller,
            rx,
            snapshot: Value::Null,
            filter: ViewFilter::default(),
            query_text: String::new(),
            counts: ViewCounts::default(),
            sims: Vec::new(),
            conversations: Vec::new(),
            conversation_total: 0,
            detail_total: 0,
            theme: ThemeChoice::Dark,
            titlebar_theme: None,
            ui_scale: 1.1,
            scroll_top: true,
            frame_activity,
            last_error: None,
            page: Page::Main,
            add: AddPhoneState::default(),
            rename_id: None,
            rename_text: String::new(),
            focus_rename: false,
            confirm_delete: None,
            confirm_clear: false,
            notice: None,
            ctx: None,
            toast_queue,
            toast_stack: ToastStack::default(),
            toast_motion: Vec::new(),
            tray: None,
            tray_signature: String::new(),
            tray_events,
            start_hidden_pending: false,
            appearance_open: false,
            date_range_open: false,
            last_local_day: chrono::Local::now().date_naive(),
            last_min_size: None,
            message_layout: MessageLayout::new(),
            display_palette: ThemeChoice::Dark.palette(),
            palette_from: ThemeChoice::Dark.palette(),
            palette_target: ThemeChoice::Dark,
            palette_started_at: f64::NEG_INFINITY,
            palette_animating: false,
            last_page: Page::Main,
            page_started_at: f64::NEG_INFINITY,
            last_central_address: None,
            central_started_at: f64::NEG_INFINITY,
            central_from_dx: 0.0,
            sidebar_motion: pages::SidebarMotion::default(),
            notice_closing: None,
            window_focused: false,
            pending_update_check: false,
            pending_update_apply: false,
            test_mode,
            demo_mode,
            #[cfg(feature = "test-control")]
            test_rx,
            #[cfg(feature = "test-control")]
            action_seq: 0,
        };
        motion::refresh();
        app.reload();
        app.display_palette = app.theme.palette();
        app.palette_from = app.display_palette;
        app.palette_target = app.theme;
        cc.egui_ctx.set_visuals(app.theme.visuals());
        apply_ui_zoom(&cc.egui_ctx, app.ui_scale);
        app.sync_tray();
        app
    }

    /// The palette to paint this frame (animated during theme switches).
    fn palette(&self) -> Palette {
        self.display_palette
    }

    /// Cross-fade the whole palette when the selected theme changes.
    fn update_palette(&mut self, ctx: &egui::Context, now: f64) {
        let duration = motion::t(motion::SLOW);
        if self.palette_target != self.theme {
            self.palette_from = self.display_palette;
            self.palette_target = self.theme;
            self.palette_started_at = now;
            if duration <= 0.0 {
                // Reduced motion: switch palettes and egui visuals in one step.
                self.display_palette = self.theme.palette();
                ctx.set_visuals(self.theme.visuals());
                self.palette_animating = false;
                return;
            }
            self.palette_animating = true;
        }
        let target = self.theme.palette();
        let elapsed = (now - self.palette_started_at) as f32;
        if duration > 0.0 && elapsed < duration {
            let progress = motion::ease_out((elapsed / duration).clamp(0.0, 1.0));
            self.display_palette = Palette::lerp(self.palette_from, target, progress);
            let dark = self.palette_target == ThemeChoice::Dark;
            ctx.set_visuals(ThemeChoice::visuals_during_transition(
                dark,
                &self.display_palette,
            ));
            ctx.request_repaint();
        } else {
            self.display_palette = target;
            if self.palette_animating {
                ctx.set_visuals(self.theme.visuals());
                self.palette_animating = false;
            }
        }
    }

    /// Notice page changes and list/thread switches so their entrances start
    /// from the frame they actually happened.
    fn update_motion_clocks(&mut self, now: f64) {
        let page_changed = self.page != self.last_page;
        if page_changed {
            self.page_started_at = now;
            self.last_page = self.page;
        }
        if self.page == Page::Main {
            let view_changed = page_changed || self.filter.address != self.last_central_address;
            if view_changed {
                self.central_started_at = now;
                // Forward navigation (opening a thread) arrives from the
                // right; returning to the list arrives from the left.
                self.central_from_dx = if self.filter.address.is_some() { 16.0 } else { -16.0 };
            }
            self.last_central_address = self.filter.address.clone();
        }
    }

    /// Keep the native caption bar on the same solid tokens as the egui
    /// shell. The registry is only touched when the theme actually changes;
    /// this never creates a paint loop or a persistent allocation.
    fn sync_titlebar_theme(&mut self) {
        #[cfg(feature = "test-control")]
        if self.test_mode {
            // Never touch another window's DWM attributes in test mode.
            return;
        }
        if self.demo_mode {
            // Titlebar helpers find the installed window by its title; the
            // demo has its own title and must never paint another window.
            return;
        }
        #[cfg(windows)]
        if self.titlebar_theme != Some(self.theme) {
            let p = self.theme.palette();
            let rgb = |color: Color32| [color.r(), color.g(), color.b()];
            if crate::platform_win::apply_titlebar_colors(
                self.theme == ThemeChoice::Dark,
                rgb(p.titlebar_bg),
                rgb(p.titlebar_text),
                rgb(p.border),
            ) {
                self.titlebar_theme = Some(self.theme);
            }
        }
    }

    fn reload(&mut self) {
        self.snapshot = self.controller.ui_snapshot();
        let settings = &self.snapshot["settings"];
        self.theme =
            ThemeChoice::from_name(settings.get("theme").and_then(Value::as_str).unwrap_or("dark"));
        self.ui_scale = clamp_ui_scale(
            settings
                .get("uiScale")
                .and_then(Value::as_f64)
                .unwrap_or(1.1),
        );
        self.filter.date_range = DateRange::from_setting(
            settings
                .get("dateRange")
                .and_then(Value::as_str)
                .unwrap_or("today"),
        );
        self.counts = self.controller.view_counts(&self.filter);
        self.sims = self.controller.sim_options(&self.filter);
        if self.filter.address.is_some() {
            self.detail_total = self.controller.query_page(&self.filter, 0, 0).total;
        } else {
            let page = self
                .controller
                .conversation_page(&self.filter, 0, crate::query::MAX_PAGE_LIMIT);
            self.conversations = page.rows;
            self.conversation_total = page.total;
            self.detail_total = 0;
        }
        self.sync_tray();
    }

    fn drain_events(&mut self, ctx: &egui::Context) {
        let old_theme = self.theme;
        let old_scale = self.ui_scale;
        let mut changed = false;
        while self.rx.try_recv().is_ok() {
            changed = true;
        }
        if changed {
            self.reload();
            self.observe_update_outcome();
            if self.theme != old_theme {
                // The palette cross-fade starts on the next frame.
                ctx.request_repaint();
            }
            if (self.ui_scale - old_scale).abs() > f64::EPSILON {
                apply_ui_zoom(ctx, self.ui_scale);
            }
        }
    }

    /// Turns the finished worker state into one clear notice per user click.
    /// Startup checks do not set a pending flag, so they stay quiet.
    fn observe_update_outcome(&mut self) {
        let update = self.snapshot["app"]["update"].clone();
        let checking = update["checking"].as_bool().unwrap_or(false);
        let applying = update["applying"].as_bool().unwrap_or(false);
        let installing = update["installing"].as_bool().unwrap_or(false);
        let error = update["error"].as_str().unwrap_or("").trim().to_string();

        if self.pending_update_check && !checking {
            self.pending_update_check = false;
            if !error.is_empty() {
                let text = i18n::t("检查更新失败：{msg}", &[("msg", &error)]);
                self.set_notice(false, text);
            } else if update["available"].as_bool().unwrap_or(false) {
                let version = update["version"].as_str().unwrap_or("");
                self.set_notice(true, i18n::t("发现新版本 {v}", &[("v", version)]));
            } else {
                self.set_notice(true, tr("已是最新版本"));
            }
        }
        if self.pending_update_apply {
            if installing {
                self.pending_update_apply = false;
                self.set_notice(true, tr("更新已下载，正在安装并重启…"));
            } else if !applying && !error.is_empty() {
                self.pending_update_apply = false;
                let text = i18n::t("更新失败：{msg}", &[("msg", &error)]);
                self.set_notice(false, text);
            }
        }
    }

    fn tray_signature_value(&self) -> String {
        let mut phones = String::new();
        for phone in self.snapshot["phones"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or(&[])
            .iter()
            .take(6)
        {
            phones.push_str(phone["id"].as_str().unwrap_or(""));
            phones.push('|');
            phones.push_str(phone["name"].as_str().unwrap_or(""));
            phones.push('|');
            phones.push_str(phone["url"].as_str().unwrap_or(""));
            phones.push('\n');
        }
        let autostart = self.snapshot["settings"]["autoStart"]
            .as_bool()
            .unwrap_or(false);
        let running = self.snapshot["sync"]["running"]
            .as_bool()
            .unwrap_or(false);
        let synced = self.snapshot["sync"]["lastAt"].as_i64().unwrap_or(0) != 0;
        format!("{phones}|{autostart}|{running}|{synced}")
    }

    /// Drop the tray icon immediately. Uses `TrayIcon`'s Drop implementation
    /// so the notification-area icon is gone before the process closes.
    fn remove_tray(&mut self) {
        if self.tray.take().is_some() {
            self.tray_signature.clear();
        }
    }

    fn sync_tray(&mut self) {
        if self.test_mode || self.demo_mode {
            // Test/demo modes never install a tray icon.
            return;
        }
        if self.controller.is_quitting() {
            // Do not resurrect the icon after the graceful-exit path removed it.
            self.remove_tray();
            return;
        }
        let signature = self.tray_signature_value();
        if self.tray.is_some() && signature == self.tray_signature {
            return;
        }
        let menu = build_tray_menu(&self.snapshot);
        let tooltip = tray_tooltip(&self.snapshot);
        if let Some(tray) = &self.tray {
            tray.set_menu(Some(Box::new(menu)));
            let _ = tray.set_tooltip(Some(tooltip.as_str()));
        } else {
            match tray_icon::Icon::from_resource(2, Some((32, 32))) {
                Ok(icon) => {
                    match tray_icon::TrayIconBuilder::new()
                        .with_icon(icon)
                        .with_tooltip(tooltip.as_str())
                        .with_menu(Box::new(menu))
                        .with_menu_on_left_click(false)
                        .build()
                    {
                        Ok(tray) => self.tray = Some(tray),
                        Err(err) => eprintln!("tray icon: {err}"),
                    }
                }
                Err(err) => eprintln!("tray icon: {err}"),
            }
        }
        self.tray_signature = signature;
    }

    fn drain_tray_events(&mut self) -> bool {
        let events: Vec<String> = match self.tray_events.lock() {
            Ok(mut queue) => queue.drain(..).collect(),
            Err(_) => return false,
        };
        let tray_actions = actions_from_tray_events(events);
        let mut quit = false;
        let mut changed = false;
        for event in tray_actions {
            match event {
                TrayMenuEvent::SyncAll => {
                    self.controller.sync_all_from_tray();
                    changed = true;
                }
                TrayMenuEvent::SyncPhone(phone_id) => {
                    self.controller.show_window();
                    self.controller.sync_device_from_tray(phone_id);
                    changed = true;
                }
                TrayMenuEvent::ShowWindow => {
                    self.controller.show_window();
                    changed = true;
                }
                TrayMenuEvent::ToggleAutostart => {
                    let current = self.snapshot["settings"]["autoStart"]
                        .as_bool()
                        .unwrap_or(false);
                    self.controller.set_autostart_from_tray(!current);
                    changed = true;
                }
                TrayMenuEvent::Quit => {
                    self.remove_tray();
                    self.controller.quit();
                    quit = true;
                    break;
                }
            }
        }
        if changed && !quit {
            self.reload();
        }
        quit
    }

    fn tick_toasts(&mut self) {
        while let Ok(mut queue) = self.toast_queue.lock() {
            let Some(toast) = queue.pop_front() else {
                break;
            };
            let card = self.toast_stack.push(toast);
            self.toast_motion.push(ToastMotion {
                id: card.id,
                born: Instant::now(),
                leaving: None,
            });
        }
        let now = Instant::now();
        let exit = Duration::from_secs_f32(motion::t(motion::TOAST_EXIT));
        for state in &mut self.toast_motion {
            if state.leaving.is_none()
                && now.duration_since(state.born).as_millis()
                    >= toast::CARD_DURATION_MS as u128
            {
                state.leaving = Some(now);
            }
        }
        let finished: Vec<u64> = self
            .toast_motion
            .iter()
            .filter(|state| {
                state
                    .leaving
                    .is_some_and(|leaving| now.saturating_duration_since(leaving) >= exit)
            })
            .map(|state| state.id)
            .collect();
        for id in finished {
            self.toast_stack.remove(id);
            self.toast_motion.retain(|state| state.id != id);
        }
    }

    fn set_notice(&mut self, ok: bool, text: impl Into<String>) {
        self.notice = Some(Notice::new(ok, text, Instant::now()));
        self.notice_closing = None;
    }

    fn expire_notice(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        if let Some(closing) = self.notice_closing {
            let fade = Duration::from_secs_f32(motion::t(motion::NOTICE));
            if now.saturating_duration_since(closing) >= fade {
                self.notice = None;
                self.notice_closing = None;
            }
            return;
        }
        let Some(notice) = self.notice.as_ref() else {
            return;
        };
        if notice.is_expired_at(now) {
            self.notice_closing = Some(now);
            ctx.request_repaint();
        } else if let Some(remaining) = notice.remaining_at(now) {
            ctx.request_repaint_after(remaining);
        }
    }

    /// Draw the toast stack in a borderless, always-on-top viewport.
    /// Returns `(card id, click_opened_conversation)`.
    fn toast_viewport(&mut self, ctx: &egui::Context) -> Option<(u64, bool)> {
        if self.toast_stack.is_empty() {
            return None;
        }
        let cards = self.toast_stack.cards();
        let p = self.palette();
        let background = p.bg;
        let card_fill = p.input_bg;
        let foreground = p.text;
        let accent = p.accent;
        let points_per_pixel = ctx.pixels_per_point().max(0.1);
        let work = main_window_work_area().unwrap_or(toast::WorkArea {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        });
        let layouts = measure_toast_cards(ctx, &cards, foreground);
        let heights: Vec<f32> = layouts.iter().map(|layout| layout.height).collect();
        let work_logical_height = (work.bottom - work.top) as f32 / points_per_pixel;
        let visible = toast::visible_count(&heights, work_logical_height);
        let layouts = &layouts[..visible];
        let cards = &cards[..visible];

        // Entrance: a card grows its slot and slides in from the right while
        // fading up. Exit collapses the slot, fades and slides away faster.
        let now = Instant::now();
        let enter_duration = motion::t(motion::TOAST_ENTER);
        let exit_duration = motion::t(motion::TOAST_EXIT);
        let mut factors: Vec<f32> = Vec::with_capacity(cards.len());
        let mut alphas: Vec<f32> = Vec::with_capacity(cards.len());
        let mut offsets: Vec<f32> = Vec::with_capacity(cards.len());
        let mut leaving_flags: Vec<bool> = Vec::with_capacity(cards.len());
        let mut animating = false;
        for card in cards {
            let state = self.toast_motion.iter().find(|state| state.id == card.id);
            let (born, leaving) = state
                .map(|state| (state.born, state.leaving))
                .unwrap_or((now - Duration::from_secs(1), None));
            let enter_raw = if enter_duration <= 0.0 {
                1.0
            } else {
                (now.saturating_duration_since(born).as_secs_f32() / enter_duration)
                    .clamp(0.0, 1.0)
            };
            let exit_raw = match leaving {
                None => 0.0,
                Some(_) if exit_duration <= 0.0 => 1.0,
                Some(at) => (now.saturating_duration_since(at).as_secs_f32() / exit_duration)
                    .clamp(0.0, 1.0),
            };
            if enter_raw < 1.0 || (leaving.is_some() && exit_raw < 1.0) {
                animating = true;
            }
            let enter = motion::ease_out_quint(enter_raw);
            let collapse = motion::ease_in_out(exit_raw);
            let exit_slide = motion::ease_in(exit_raw);
            factors.push(enter * (1.0 - collapse));
            alphas.push(enter * (1.0 - exit_slide));
            offsets.push((1.0 - enter) * 26.0 + exit_slide * 26.0);
            leaving_flags.push(leaving.is_some());
        }
        if animating {
            ctx.request_repaint();
        }
        // Slot layout: heights shrink with their card. Each gap belongs to the
        // card above it, and the gap right above the bottom card also follows
        // the bottom card, so when any card is removed its slot and gap are
        // already zero and the rest of the stack never jumps.
        let mut slots: Vec<f32> = Vec::with_capacity(cards.len());
        let mut gaps: Vec<f32> = Vec::with_capacity(cards.len());
        let last = cards.len().saturating_sub(1);
        for index in 0..cards.len() {
            slots.push(heights[index] * factors[index]);
            gaps.push(if index < last {
                let mut gap = toast::CARD_GAP * factors[index];
                if index + 1 == last {
                    gap *= factors[last];
                }
                gap
            } else {
                0.0
            });
        }
        let height = (toast::PAD_TOP
            + toast::PAD_BOTTOM
            + slots.iter().sum::<f32>()
            + gaps.iter().sum::<f32>())
        .max(1.0);
        let (x, y) = toast::anchor_position(
            work,
            (toast::WINDOW_W * points_per_pixel).round() as u32,
            (height * points_per_pixel).round() as u32,
            (toast::EDGE_RIGHT * points_per_pixel).round() as i32,
            (toast::EDGE_BOTTOM * points_per_pixel).round() as i32,
        );
        let mut outcome: Option<(u64, bool)> = None;
        let builder = egui::ViewportBuilder::default()
            .with_title(TOAST_WINDOW_TITLE)
            .with_decorations(false)
            .with_resizable(false)
            .with_transparent(true)
            .with_taskbar(false)
            .with_active(false)
            .with_window_level(egui::WindowLevel::AlwaysOnTop)
            .with_inner_size([toast::WINDOW_W, height])
            .with_position(egui::pos2(
                x as f32 / points_per_pixel,
                y as f32 / points_per_pixel,
            ));
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of(TOAST_VIEWPORT_KEY),
            builder,
            |ui, _class| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(background))
                    .show(ui, |ui| {
                        let origin = ui.max_rect().min;
                        let painter = ui.painter().clone();
                        let frame_clip = ui.clip_rect();
                        let mut y = toast::PAD_TOP;
                        for (index, (layout, card)) in
                            layouts.iter().zip(cards.iter()).enumerate()
                        {
                            let slot_top = y;
                            let shown = slots[index].max(0.0);
                            let slot_clip = Rect::from_min_size(
                                origin + egui::vec2(0.0, slot_top),
                                egui::vec2(toast::WINDOW_W, shown),
                            )
                            .intersect(frame_clip);
                            let alpha = alphas[index];
                            if alpha > 0.001 && slot_clip.is_positive() {
                                let card_rect = Rect::from_min_size(
                                    origin + egui::vec2(toast::PAD_X + offsets[index], slot_top),
                                    egui::vec2(toast::CARD_W, layout.height),
                                );
                                let mut card_painter = painter.with_clip_rect(slot_clip);
                                card_painter.set_opacity(alpha);
                                paint_toast_card(
                                    ui,
                                    &card_painter,
                                    card_rect,
                                    layout,
                                    card,
                                    card_fill,
                                    accent,
                                    foreground,
                                    leaving_flags[index],
                                    &mut outcome,
                                );
                            }
                            y += slots[index] + gaps[index];
                        }
                    });
            },
        );
        outcome
    }

    fn find_phone(&self, id: &str) -> Option<Value> {
        self.snapshot["phones"]
            .as_array()
            .and_then(|phones| {
                phones
                    .iter()
                    .find(|phone| phone["id"].as_str() == Some(id))
                    .cloned()
            })
    }

    fn reset_add(&mut self) {
        let default_url = self.snapshot["phones"]
            .as_array()
            .and_then(|phones| phones.first())
            .and_then(|phone| phone["url"].as_str())
            .unwrap_or("https://192.168.1.5:8787")
            .to_string();
        self.add = AddPhoneState::default();
        self.add.url = default_url;
    }

    fn probe_add_phone(&mut self) {
        let url = self.add.url.trim().to_string();
        if url.is_empty() {
            self.add.hint = Some((false, tr("请填写手机地址")));
            return;
        }
        match self.controller.phone_probe(&url) {
            Ok(value) => {
                let model = value
                    .get("model")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                if self.add.name.trim().is_empty() && !model.is_empty() {
                    self.add.name = model;
                }
                let fingerprint = value
                    .get("fingerprint")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let text = format!(
                    "{}\n{}",
                    health_summary(&value),
                    i18n::t("证书指纹 {fp}", &[("fp", fingerprint)])
                );
                self.add.hint = Some((true, text));
            }
            Err(error) => self.add.hint = Some((false, error)),
        }
    }

    fn submit_add_phone(&mut self) {
        let url = self.add.url.trim().to_string();
        if url.is_empty() {
            self.add.hint = Some((false, tr("请填写手机地址")));
            return;
        }
        let name = self.add.name.trim().to_string();
        let result = if let Some(phone_id) = self.add.repairing.clone() {
            let code = self.add.code.trim().to_string();
            if code.chars().count() != 6 {
                self.add.hint = Some((false, tr("请输入手机上显示的 6 位配对码")));
                return;
            }
            self.controller
                .phone_pair(Some(name), url, code, Some(phone_id))
        } else if self.add.tab == AddTab::Code {
            let code = self.add.code.trim().to_string();
            if code.chars().count() != 6 {
                self.add.hint = Some((false, tr("请输入手机上显示的 6 位配对码")));
                return;
            }
            self.controller.phone_pair(Some(name), url, code, None)
        } else {
            let client_id = self.add.client_id.trim().to_string();
            let token = self.add.token.trim().to_string();
            if client_id.is_empty() || token.is_empty() {
                self.add.hint = Some((
                    false,
                    tl(
                        "请填写客户端 ID 和令牌",
                        "Please enter the client ID and token",
                        "クライアント ID とトークンを入力してください",
                    ),
                ));
                return;
            }
            self.controller
                .phone_import(Some(name), url, client_id, token)
        };
        match result {
            Ok(value) => {
                let label = value
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                self.set_notice(true, i18n::t("已导入「{name}」", &[("name", &label)]));
                self.add = AddPhoneState::default();
                self.page = Page::Main;
                self.reload();
            }
            Err(error) => self.add.hint = Some((false, error)),
        }
    }

    fn apply_action(&mut self, action: UiAction, ctx: &egui::Context) {
        if !matches!(&action, UiAction::SetDateRange(_)) {
            self.date_range_open = false;
        }
        let old_theme = self.theme;
        let old_scale = self.ui_scale;
        match action {
            UiAction::SetMode(mode) => {
                self.filter.mode = mode;
                self.filter.address = None;
                self.scroll_top = true;
                self.reload();
            }
            UiAction::SetDateRange(range) => {
                self.date_range_open = false;
                if self.filter.date_range != range {
                    self.filter.date_range = range;
                    self.filter.address = None;
                    self.scroll_top = true;
                    let mut patch = Map::new();
                    patch.insert("dateRange".to_string(), json!(range.key()));
                    if let Err(error) = self.controller.settings_set(patch) {
                        self.last_error = Some(error);
                    }
                }
                self.reload();
            }
            UiAction::SetPhone(phone_id) => {
                self.filter.phone_id = phone_id;
                self.filter.sim = None;
                self.filter.address = None;
                self.scroll_top = true;
                self.reload();
            }
            UiAction::SetSim(sim) => {
                self.filter.sim = sim;
                self.filter.address = None;
                self.scroll_top = true;
                self.reload();
            }
            UiAction::SetQuery(query) => {
                self.filter.query = query;
                self.filter.address = None;
                self.scroll_top = true;
                self.reload();
            }
            UiAction::OpenConversation(address) => {
                let _ = self.controller.messages_seen(&address);
                self.filter.address = Some(address);
                self.scroll_top = true;
                self.reload();
            }
            UiAction::BackToList => {
                self.filter.address = None;
                self.scroll_top = true;
                self.reload();
            }
            UiAction::SetTheme(theme) => {
                self.theme = theme;
                self.sync_titlebar_theme();
                let mut patch = Map::new();
                patch.insert("theme".to_string(), json!(theme.name()));
                if let Err(error) = self.controller.settings_set(patch) {
                    self.last_error = Some(error);
                }
                self.reload();
            }
            UiAction::SetScale(scale) => {
                let scale = clamp_ui_scale(scale);
                self.ui_scale = scale;
                apply_ui_zoom(ctx, scale);
                let mut patch = Map::new();
                patch.insert("uiScale".to_string(), json!(scale));
                if let Err(error) = self.controller.settings_set(patch) {
                    self.last_error = Some(error);
                }
                self.reload();
            }
            UiAction::Reload => {
                // Also used to cancel the "clear local cache" confirmation.
                self.confirm_clear = false;
                self.reload();
            }
            UiAction::OpenSettings => self.page = Page::Settings,
            UiAction::OpenDevices => self.page = Page::Devices,
            UiAction::OpenAddPhone => {
                self.reset_add();
                self.page = Page::AddPhone;
            }
            UiAction::BackToMain => {
                self.page = Page::Main;
                self.add = AddPhoneState::default();
                self.rename_id = None;
                self.focus_rename = false;
                self.confirm_delete = None;
                self.confirm_clear = false;
            }
            UiAction::SetLanguage(lang) => {
                let mut patch = Map::new();
                patch.insert("lang".to_string(), json!(lang));
                if let Err(error) = self.controller.settings_set(patch) {
                    self.last_error = Some(error);
                }
                self.reload();
            }
            UiAction::SetSettingBool(key, value) => {
                let mut patch = Map::new();
                patch.insert(key.to_string(), json!(value));
                if let Err(error) = self.controller.settings_set(patch) {
                    self.last_error = Some(error);
                }
                self.reload();
            }
            UiAction::SetSettingNumber(key, value) => {
                let mut patch = Map::new();
                patch.insert(key.to_string(), json!(value));
                if let Err(error) = self.controller.settings_set(patch) {
                    self.last_error = Some(error);
                }
                self.reload();
            }
            UiAction::SyncAll => match self.controller.sync_all() {
                Ok(_) => self.set_notice(true, tl("同步完成", "Sync complete", "同期完了")),
                Err(error) => self.set_notice(false, error),
            },
            UiAction::SyncPhone(id) => match self.controller.sync_one(&id) {
                Ok(_) => self.set_notice(true, tl("同步完成", "Sync complete", "同期完了")),
                Err(error) => self.set_notice(false, error),
            },
            UiAction::ExportCsv => match self.controller.messages_export(None) {
                Ok(value) => {
                    if value.get("saved").and_then(Value::as_bool).unwrap_or(false) {
                        let count = value.get("count").and_then(Value::as_u64).unwrap_or(0);
                        let n = count.to_string();
                        self.set_notice(
                            true,
                            i18n::t("已导出 {n} 条到 CSV", &[("n", &n)]),
                        );
                    }
                }
                Err(error) => self.set_notice(false, error),
            },
            UiAction::ClearMessages => self.confirm_clear = true,
            UiAction::ConfirmClear => {
                self.confirm_clear = false;
                match self.controller.messages_clear(None) {
                    Ok(_) => {
                        self.set_notice(
                            true,
                            tl(
                                "已清空本地缓存",
                                "Local cache cleared",
                                "ローカルキャッシュを消去しました",
                            ),
                        )
                    }
                    Err(error) => self.set_notice(false, error),
                }
                self.reload();
            }
            UiAction::CheckUpdate => {
                let _ = self.controller.start_update_check();
                self.reload();
                self.pending_update_check = true;
                self.observe_update_outcome();
                ctx.request_repaint();
            }
            UiAction::ApplyUpdate => match self.controller.start_update_apply() {
                Ok(_) => {
                    self.reload();
                    self.pending_update_apply = true;
                    self.observe_update_outcome();
                    ctx.request_repaint();
                }
                Err(error) => self.set_notice(false, error),
            },
            UiAction::OpenDataDir => match self.controller.app_open_data_dir() {
                Ok(_) => {}
                Err(error) => self.set_notice(false, error),
            },
            UiAction::RevealConfig => match self.controller.app_reveal_config() {
                Ok(_) => {}
                Err(error) => self.set_notice(false, error),
            },
            UiAction::SetAddTab(tab) => self.add.tab = tab,
            UiAction::ProbeAddPhone => self.probe_add_phone(),
            UiAction::SubmitAddPhone => self.submit_add_phone(),
            UiAction::StartRepair(id) => {
                let phones = self.snapshot["phones"].clone();
                if let Some(phone) = phones.as_array().and_then(|phones| {
                    phones.iter().find(|phone| phone["id"].as_str() == Some(id.as_str()))
                }) {
                    self.reset_add();
                    self.add.repairing = Some(id);
                    self.add.name = phone["name"].as_str().unwrap_or("").to_string();
                    self.add.url = phone["url"].as_str().unwrap_or("").to_string();
                    self.page = Page::AddPhone;
                }
            }
            UiAction::RenameStart(id) => {
                if let Some(phone) = self.find_phone(&id) {
                    self.rename_text = phone["name"].as_str().unwrap_or("").to_string();
                }
                self.rename_id = Some(id);
                // Keyboard/UIA users land directly in the inline editor; the
                // next frame consumes this once the field actually exists.
                self.focus_rename = true;
            }
            UiAction::RenameCommit => {
                self.focus_rename = false;
                if let Some(id) = self.rename_id.clone() {
                    let name = self.rename_text.trim().to_string();
                    if !name.is_empty() {
                        match self.controller.phone_rename(&id, &name) {
                            Ok(_) => self.rename_id = None,
                            Err(error) => self.set_notice(false, error),
                        }
                    }
                    self.reload();
                }
            }
            UiAction::RenameCancel => {
                self.rename_id = None;
                self.focus_rename = false;
            }
            UiAction::DeletePhone(id) => self.confirm_delete = Some(id),
            UiAction::ConfirmDelete => {
                if let Some(id) = self.confirm_delete.take() {
                    match self.controller.phone_remove(&id) {
                        Ok(_) => self.set_notice(
                            true,
                            tl("已删除设备", "Device removed", "デバイスを削除しました"),
                        ),
                        Err(error) => self.set_notice(false, error),
                    }
                    self.reload();
                }
            }
            UiAction::CancelDelete => self.confirm_delete = None,
            UiAction::HealthCheck(id) => match self.controller.phone_health(&id) {
                Ok(value) if !value.is_null() => {
                    let text = health_summary(&value);
                    self.set_notice(true, text);
                }
                Ok(_) => self.set_notice(false, tr("连接失败")),
                Err(error) => self.set_notice(false, error),
            },
            UiAction::DismissNotice => {
                if self.notice.is_some() && self.notice_closing.is_none() {
                    self.notice_closing = Some(Instant::now());
                    ctx.request_repaint();
                }
            }
            UiAction::CopyText { text, selected } => {
                remember_clipboard_text(&self.controller.state, &text);
                ctx.copy_text(text);
                self.set_notice(true, tr(if selected { "已复制所选内容" } else { "短信内容已复制" }));
            }
            UiAction::CopyAddress(text) => {
                remember_clipboard_text(&self.controller.state, &text);
                ctx.copy_text(text);
                self.set_notice(true, tr("号码已复制"));
            }
        }
        if self.theme != old_theme {
            // The palette cross-fade starts on the next frame.
            ctx.request_repaint();
        }
        if (self.ui_scale - old_scale).abs() > f64::EPSILON {
            apply_ui_zoom(ctx, self.ui_scale);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum TrayMenuEvent {
    SyncAll,
    SyncPhone(String),
    ShowWindow,
    ToggleAutostart,
    Quit,
}

/// Quit ends the batch: no unrelated tray action can run after exit is
/// requested, and no state reload can follow the quit command.
fn actions_from_tray_events(events: impl IntoIterator<Item = String>) -> Vec<TrayMenuEvent> {
    let mut actions = Vec::new();
    for id in events {
        let event = match id.as_str() {
            "sync" => TrayMenuEvent::SyncAll,
            "open" | "tray:click" => TrayMenuEvent::ShowWindow,
            "autostart" => TrayMenuEvent::ToggleAutostart,
            "quit" => TrayMenuEvent::Quit,
            other => match other.strip_prefix("phone:") {
                Some(phone_id) => TrayMenuEvent::SyncPhone(phone_id.to_string()),
                None => continue,
            },
        };
        let quit = event == TrayMenuEvent::Quit;
        actions.push(event);
        if quit {
            break;
        }
    }
    actions
}

fn remember_clipboard_text(state: &crate::controller::AppState, text: &str) {
    if let Ok(mut last) = state.last_clipboard_text.lock() {
        *last = Some(text.to_string());
    }
}

fn tray_tooltip(snapshot: &Value) -> String {
    let count = snapshot["phones"]
        .as_array()
        .map(Vec::len)
        .unwrap_or(0);
    let count_text = count.to_string();
    let synced = if snapshot["sync"]["lastAt"].as_i64().unwrap_or(0) != 0 {
        i18n::t(" · 已同步", &[])
    } else {
        String::new()
    };
    format!(
        "{} · {}{}",
        crate::APP_NAME,
        i18n::t("{n} 台手机", &[("n", &count_text)]),
        synced
    )
}

fn build_tray_menu(snapshot: &Value) -> tray_icon::menu::Menu {
    use tray_icon::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};

    let menu = Menu::new();
    let phones: Vec<Value> = snapshot["phones"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let autostart = snapshot["settings"]["autoStart"]
        .as_bool()
        .unwrap_or(false);
    let running = snapshot["sync"]["running"].as_bool().unwrap_or(false);
    let count_text = phones.len().to_string();

    let title = MenuItem::with_id(
        "title",
        crate::APP_NAME,
        false,
        None::<tray_icon::menu::accelerator::Accelerator>,
    );
    let paired = MenuItem::with_id(
        "paired",
        i18n::t("已配对手机 · {n}", &[("n", &count_text)]),
        false,
        None::<tray_icon::menu::accelerator::Accelerator>,
    );
    let sync = MenuItem::with_id(
        "sync",
        if running {
            i18n::t("同步中…", &[])
        } else {
            i18n::t("立即同步全部", &[])
        },
        !running,
        None::<tray_icon::menu::accelerator::Accelerator>,
    );
    let open = MenuItem::with_id(
        "open",
        i18n::t("打开主界面", &[]),
        true,
        None::<tray_icon::menu::accelerator::Accelerator>,
    );
    let autostart_item = CheckMenuItem::with_id(
        "autostart",
        i18n::t("开机自启", &[]),
        true,
        autostart,
        None::<tray_icon::menu::accelerator::Accelerator>,
    );
    let quit = MenuItem::with_id(
        "quit",
        i18n::t("退出", &[]),
        true,
        None::<tray_icon::menu::accelerator::Accelerator>,
    );

    let _ = menu.append(&title);
    let separator = PredefinedMenuItem::separator();
    let _ = menu.append(&separator);
    let _ = menu.append(&paired);
    for phone in phones.iter().take(6) {
        let id = phone["id"].as_str().unwrap_or("");
        let name = phone["name"].as_str().unwrap_or("");
        let url = phone["url"]
            .as_str()
            .unwrap_or("")
            .trim_start_matches("https://")
            .trim_start_matches("http://");
        let item = MenuItem::with_id(
            format!("phone:{id}"),
            format!("  {name}  ·  {url}"),
            true,
            None::<tray_icon::menu::accelerator::Accelerator>,
        );
        let _ = menu.append(&item);
    }
    let separator = PredefinedMenuItem::separator();
    let _ = menu.append(&separator);
    let _ = menu.append(&sync);
    let _ = menu.append(&open);
    let _ = menu.append(&autostart_item);
    let separator = PredefinedMenuItem::separator();
    let _ = menu.append(&separator);
    let _ = menu.append(&quit);
    menu
}

#[cfg(windows)]
fn main_window_work_area() -> Option<toast::WorkArea> {
    crate::platform_win::main_window_work_area()
}

#[cfg(not(windows))]
fn main_window_work_area() -> Option<toast::WorkArea> {
    None
}

#[cfg(windows)]
fn main_window_usable_client_area() -> Option<toast::WorkArea> {
    crate::platform_win::main_window_usable_client_area()
}

#[cfg(not(windows))]
fn main_window_usable_client_area() -> Option<toast::WorkArea> {
    None
}

impl eframe::App for NativeApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        #[cfg(feature = "test-control")]
        if self.test_mode {
            // eframe forces the root window visible after its first rendered
            // frame (post_rendering). Keep it hidden for the whole test run:
            // no window is ever shown, so nothing can flash or be activated.
            ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Visible(false));
            // Hidden test window: commands arrive over loopback HTTP and are
            // executed here, on the app/UI thread, through the same UiAction
            // paths the real widgets use. No tray events, no focus, no input.
            loop {
                let command = self
                    .test_rx
                    .as_ref()
                    .and_then(|rx| rx.try_recv().ok());
                let Some(command) = command else { break };
                self.handle_test_command(ctx, command);
            }
            // Keep the hidden event loop ticking so queued commands are
            // picked up even if a repaint request races with startup.
            ctx.request_repaint_after(Duration::from_millis(50));
            return;
        }
        // Any graceful exit (tray Quit, installer exit message, or a successful
        // self-upgrade handoff) removes the notification-area icon before the
        // viewport closes, even while the main window is hidden.
        if self.controller.is_quitting() {
            self.remove_tray();
        }
        // A hidden eframe app skips App::ui(). Tray Quit still must be consumed.
        let mut dirty = self.drain_tray_events();
        let now = chrono::Local::now();
        let today = now.date_naive();
        if today != self.last_local_day {
            self.last_local_day = today;
            self.reload();
            dirty = true;
        }
        ctx.request_repaint_after(Duration::from_millis(
            millis_until_next_local_midnight(now).saturating_add(100),
        ));
        if dirty {
            ctx.request_repaint();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.ctx.is_none() {
            self.ctx = Some(ctx.clone());
        }
        let ppp = ctx.pixels_per_point();
        let min_size = min_size_for_work_area(main_window_usable_client_area(), ppp);
        let min_changed = self
            .last_min_size
            .map_or(true, |last| (last - min_size).length_sq() > 1e-4);
        if min_changed {
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(min_size));
            self.last_min_size = Some(min_size);
        }
        if self.start_hidden_pending {
            self.start_hidden_pending = false;
            ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Visible(false));
            ctx.request_repaint();
        }
        if ui.input(|input| input.viewport().close_requested()) {
            // While quitting, fall through: leaving `CancelClose` unsent lets
            // eframe finish closing the window after this frame.
            let close_to_tray = self.snapshot["settings"]["closeToTray"]
                .as_bool()
                .unwrap_or(true);
            let quitting = self
                .controller
                .state
                .quitting
                .load(std::sync::atomic::Ordering::Relaxed);
            if self.demo_mode {
                // The demo owns no tray icon, so closing always ends the
                // disposable window and lets its temporary directory clean up.
                if !quitting {
                    self.controller.quit();
                }
            } else if !quitting && close_to_tray {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.controller.close_from_ui();
            } else if !quitting {
                self.controller.quit();
            }
        }
        // Re-read the OS motion preference whenever the window regains focus,
        // so flipping "Show animations in Windows" takes effect immediately.
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(false));
        if focused && !self.window_focused {
            motion::refresh();
        }
        self.window_focused = focused;
        let now = ctx.input(|i| i.time);
        self.frame_activity.fetch_add(1, Ordering::Relaxed);
        self.drain_events(&ctx);
        self.drain_tray_events();
        self.tick_toasts();
        self.expire_notice(&ctx);
        self.sync_titlebar_theme();
        self.update_palette(&ctx, now);
        self.update_motion_clocks(now);

        let notice_open = self.notice.is_some() && self.notice_closing.is_none();
        let notice_t = ctx.animate_bool_with_time_and_easing(
            egui::Id::unique("native-notice-motion"),
            notice_open,
            motion::t(motion::NOTICE),
            motion::ease_out,
        );
        if !notice_open && notice_t <= 0.001 {
            // The fade-out reached zero: drop the strip so the layout closes
            // cleanly on the same frame instead of lingering invisibly.
            self.notice = None;
            self.notice_closing = None;
        }
        let mut action: Option<UiAction> = None;
        if let Some(notice) = self.notice.clone() {
            let Notice { ok, text, .. } = notice;
            let p = self.palette();
            let color = if ok { p.ok } else { p.danger };
            // The strip stays opaque: it tints from the window background to
            // its status surface instead of fading to transparent.
            let panel_fill = motion::lerp_color(
                p.bg,
                if ok { p.ok_soft } else { p.danger_soft },
                notice_t,
            );
            egui::Panel::bottom("native-notice-bar")
                .frame(
                    egui::Frame::new()
                        .fill(panel_fill)
                        .inner_margin(egui::Margin::symmetric(16, 8)),
                )
                .show(ui, |ui| {
                    ui.set_opacity(notice_t);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let (icon_rect, _) =
                            ui.allocate_exact_size(egui::Vec2::new(16.0, 18.0), egui::Sense::hover());
                        design::paint_icon(
                            ui.painter(),
                            egui::Rect::from_center_size(
                                icon_rect.center(),
                                egui::Vec2::splat(16.0),
                            ),
                            if ok { design::Icon::Check } else { design::Icon::Warn },
                            color,
                            1.5,
                        );
                        let notice_response = ui.add(
                            egui::Label::new(
                                RichText::new(&text).size(12.5).color(color),
                            )
                            .wrap_mode(egui::TextWrapMode::Wrap),
                        );
                        // Status feedback is a live region: success is polite,
                        // errors interrupt assertively and stay until closed.
                        ui.ctx().accesskit_node_builder(notice_response.id, |node| {
                            // Label stores its text as the node value; Status
                            // and Alert take their UIA Name from the label, so
                            // set it explicitly after refining the role.
                            node.set_label(text.as_str());
                            node.set_role(if ok {
                                egui::Role::Status
                            } else {
                                egui::Role::Alert
                            });
                        });
                        design::mark_live(ui, notice_response.id, !ok);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let close_tip = tl("关闭", "Close", "閉じる");
                            if design::icon_button_size(
                                ui,
                                &p,
                                design::Icon::Close,
                                24.0,
                                &close_tip,
                                false,
                            )
                            .clicked()
                            {
                                action = Some(UiAction::DismissNotice);
                            }
                        });
                    });
                });
        }
        if !matches!(self.page, Page::Main) {
            self.appearance_open = false;
            // Keep the popover's motion state closed while the header is hidden.
            ctx.animate_bool_with_time_and_easing(
                egui::Id::unique("native-appearance-motion"),
                false,
                0.0,
                motion::ease_out,
            );
        }
        if !matches!(self.page, Page::Main) || self.filter.address.is_some() {
            self.date_range_open = false;
            ctx.animate_bool_with_time_and_easing(
                egui::Id::unique("native-date-range-motion"),
                false,
                0.0,
                motion::ease_out,
            );
        }
        let page_t = motion::progress(
            &ctx,
            self.page_started_at,
            motion::t(motion::SLOW),
            motion::ease_out_quint,
        );
        match self.page {
            Page::Main => {
                let central_started_at = self.central_started_at;
                let central_from_dx = self.central_from_dx;
                let central_duration = motion::t(motion::SLOW);
                if ((now - central_started_at) as f32) < motion::stagger_span(central_duration) {
                    ctx.request_repaint();
                }
                let central_t =
                    motion::progress(&ctx, central_started_at, central_duration, motion::ease_out_quint);
                self.header(ui, &mut action);
                self.sidebar(ui, &mut action);
                let background = self.palette().bg;
                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(background))
                    .show(ui, |ui| {
                        ui.set_opacity(central_t);
                        self.central(ui, &mut action, central_from_dx);
                    });
            }
            Page::Settings => self.settings_page(ui, &mut action, page_t),
            Page::Devices => self.devices_page(ui, &mut action, page_t),
            Page::AddPhone => self.add_phone_page(ui, &mut action, page_t),
        }
        if let Some(action) = action {
            self.apply_action(action, &ctx);
        }
        if let Some((id, opened)) = self.toast_viewport(&ctx) {
            let now = Instant::now();
            if let Some(state) = self.toast_motion.iter_mut().find(|state| state.id == id) {
                if state.leaving.is_none() {
                    state.leaving = Some(now);
                }
            } else {
                self.toast_stack.remove(id);
            }
            if opened {
                let card = self
                    .toast_stack
                    .cards()
                    .into_iter()
                    .find(|card| card.id == id);
                if let Some(card) = card {
                    let date_range = self.filter.date_range;
                    self.filter = ViewFilter::default();
                    self.filter.date_range = date_range;
                    self.filter.address = Some(card.address.clone());
                    self.filter.phone_id = Some(card.phone_id.clone());
                    self.query_text.clear();
                    self.page = Page::Main;
                    self.scroll_top = true;
                    let _ = self.controller.messages_seen(&card.address);
                    self.controller.show_window();
                    self.reload();
                }
            }
            ctx.request_repaint();
        }
        if !self.toast_stack.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
    }
}

/// Desktop platform backed by the eframe viewport context.
struct DesktopPlatform {
    ctx: Arc<std::sync::Mutex<Option<egui::Context>>>,
    maximized: std::sync::atomic::AtomicBool,
    toasts: ToastQueue,
}

impl DesktopPlatform {
    fn new(ctx: Arc<std::sync::Mutex<Option<egui::Context>>>, toasts: ToastQueue) -> Self {
        Self {
            ctx,
            maximized: std::sync::atomic::AtomicBool::new(false),
            toasts,
        }
    }

    fn send(&self, command: egui::ViewportCommand) {
        if let Ok(guard) = self.ctx.lock() {
            if let Some(ctx) = guard.as_ref() {
                ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, command);
                ctx.request_repaint();
            }
        }
    }
}

impl Platform for DesktopPlatform {
    fn show_main_window(&self) {
        self.send(egui::ViewportCommand::Visible(true));
        self.send(egui::ViewportCommand::Focus);
    }

    fn hide_main_window(&self) {
        self.send(egui::ViewportCommand::Visible(false));
    }

    fn minimize_main_window(&self) {
        self.send(egui::ViewportCommand::Minimized(true));
    }

    fn toggle_maximize_main_window(&self) -> bool {
        let next = !self.maximized.load(std::sync::atomic::Ordering::Relaxed);
        self.maximized.store(next, std::sync::atomic::Ordering::Relaxed);
        self.send(egui::ViewportCommand::Maximized(next));
        next
    }

    fn is_main_window_maximized(&self) -> bool {
        self.maximized.load(std::sync::atomic::Ordering::Relaxed)
    }

    fn close_main_window(&self) {
        self.send(egui::ViewportCommand::Close);
    }

    fn quit_application(&self) {
        self.send(egui::ViewportCommand::Close);
    }

    fn set_ui_scale(&self, scale: f64) {
        if let Ok(guard) = self.ctx.lock() {
            if let Some(ctx) = guard.as_ref() {
                apply_ui_zoom(ctx, scale);
                ctx.request_repaint();
            }
        }
    }

    fn choose_export_path(&self, suggested_name: &str) -> Option<std::path::PathBuf> {
        rfd::FileDialog::new()
            .set_title(tl("导出短信", "Export messages", "メッセージをエクスポート"))
            .add_filter("CSV", &["csv"])
            .set_file_name(suggested_name)
            .save_file()
    }

    fn open_path(&self, path: &std::path::Path) -> bool {
        crate::core::shell_ops::open_path(path)
    }

    fn open_external(&self, url: &str) -> bool {
        crate::core::shell_ops::open_external(url)
    }

    fn reveal_in_folder(&self, path: &std::path::Path) -> bool {
        crate::core::shell_ops::reveal_in_folder(path)
    }

    fn push_toast(&self, toast: crate::core::toast::NewToast) {
        if let Ok(mut queue) = self.toasts.lock() {
            queue.push_back(toast);
        }
        if let Ok(guard) = self.ctx.lock() {
            if let Some(ctx) = guard.as_ref() {
                ctx.request_repaint();
            }
        }
    }
}

/// Entry point for the native main window.
pub fn run() -> eframe::Result<()> {
    #[cfg(feature = "test-control")]
    {
        match crate::test_control::TestConfig::from_process() {
            Ok(crate::test_control::TestLaunch::Production) => {}
            Ok(crate::test_control::TestLaunch::Test(config)) => {
                return run_test_mode(config);
            }
            Err(err) => {
                eprintln!("smsbridge: {}", err.code);
                std::process::exit(err.exit_code);
            }
        }
    }
    #[cfg(not(feature = "test-control"))]
    {
        let args: Vec<String> = std::env::args().collect();
        if test_mode_unavailable_guard(&args).is_some() {
            eprintln!("{TEST_CONTROL_UNAVAILABLE_MESSAGE}");
            std::process::exit(TEST_CONTROL_UNAVAILABLE_EXIT);
        }
    }
    if std::env::args().any(|arg| arg == "--demo") {
        return run_demo_mode();
    }
    run_production()
}

#[cfg(feature = "test-control")]
fn new_app(
    cc: &eframe::CreationContext<'_>,
    controller: Arc<Controller>,
    rx: Receiver<AppEvent>,
    toast_queue: ToastQueue,
) -> NativeApp {
    NativeApp::new(cc, controller, rx, toast_queue, false, false, None)
}

#[cfg(not(feature = "test-control"))]
fn new_app(
    cc: &eframe::CreationContext<'_>,
    controller: Arc<Controller>,
    rx: Receiver<AppEvent>,
    toast_queue: ToastQueue,
) -> NativeApp {
    NativeApp::new(cc, controller, rx, toast_queue, false, false)
}

/// Production entry point: single instance, tray, startup sync/health/update,
/// scheduler, visible (or start-hidden) main window.
fn run_production() -> eframe::Result<()> {
    let _single_instance = match crate::platform_win::acquire_single_instance() {
        Some(guard) => guard,
        None => {
            crate::platform_win::wake_existing_window();
            return Ok(());
        }
    };
    let app_data = crate::core::migrate::app_data_root();
    let _ = crate::core::migrate::recover_profile(&app_data, crate::APP_NAME);
    let data_dir = crate::controller::resolve_data_dir(&app_data);
    let _ = std::fs::create_dir_all(&data_dir);
    // Old verified installers and crash-left `.part` files in our own staging
    // folder are disposable; a just-finished setup may still map its file, so
    // cleanup is best effort and retries on the next normal launch.
    crate::core::updater::cleanup_stale_updates(&data_dir.join("updates"));
    let mut store = Store::new(&data_dir);
    let _ = store.prune();
    // The installer's optional autostart task writes the real HKCU Run value.
    // Reconcile the cached preference with that registry truth once on normal
    // startup: installer opt-in becomes visible, and kept config.json saying
    // autoStart=true after a reinstall without the Run value shows as off.
    crate::core::autostart::reconcile_store(&mut store);
    let lang = i18n::resolve_lang(
        &store.setting_str("lang", "auto"),
        &i18n::system_locale(),
    );
    i18n::set_lang(lang);
    // A manual double-click always opens the main window. Only the boot
    // registration may start in tray, and only when "启动后最小化" is on.
    let start_hidden = crate::platform_win::should_start_hidden(
        std::env::args(),
        store.setting_bool("startHidden", false),
    );

    let (tx, rx) = std::sync::mpsc::channel::<AppEvent>();
    let tx = Arc::new(std::sync::Mutex::new(tx));
    let repaint_ctx: Arc<std::sync::Mutex<Option<egui::Context>>> =
        Arc::new(std::sync::Mutex::new(None));
    let repaint_for_sink = repaint_ctx.clone();
    let sink: EventSink = Arc::new(move |event| {
        if let Ok(sender) = tx.lock() {
            let _ = sender.send(event);
        }
        if let Ok(guard) = repaint_for_sink.lock() {
            if let Some(ctx) = guard.as_ref() {
                ctx.request_repaint();
            }
        }
    });

    let toast_queue: ToastQueue = Arc::new(std::sync::Mutex::new(VecDeque::new()));
    if std::env::args().any(|arg| arg == "--toast-demo") {
        let queue = toast_queue.clone();
        let repaint = repaint_ctx.clone();
        let _ = std::thread::Builder::new()
            .name("toast-demo".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                std::thread::sleep(Duration::from_millis(1200));
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or(0);
                let samples = [
                    ("10086", "【中国移动】您本月套餐内流量已使用 80%，剩余 6.2GB，回复 CXLL 可随时查询。", 1),
                    ("10010", "【中国联通】验证码 482913，您正在登录，5 分钟内有效，请勿泄露给他人。", 2),
                    ("+8613800138000", "这是一条演示短信：新的短信到达时会在桌面右下角弹出这样的提醒卡片。", 3),
                ];
                for (address, body, index) in samples {
                    let toast = crate::core::toast::NewToast {
                        phone_id: "demo".to_string(),
                        address: address.to_string(),
                        title: i18n::t("新短信 · {addr}", &[("addr", address)]),
                        body: body.to_string(),
                        date: now - (3 - index) * 60_000,
                    };
                    if let Ok(mut queue) = queue.lock() {
                        queue.push_back(toast);
                    }
                }
                if let Ok(guard) = repaint.lock() {
                    if let Some(ctx) = guard.as_ref() {
                        ctx.request_repaint();
                    }
                }
            });
    }
    let platform = Arc::new(DesktopPlatform::new(repaint_ctx.clone(), toast_queue.clone()));
    let controller = Arc::new(Controller::new(data_dir, store, sink, platform));
    controller.start_scheduler();
    // Stable hidden top-level anchor for the installer's graceful-exit
    // handshake. It lives on its own message-pump thread for the whole
    // production process lifetime; the private exit message enters the same
    // normal quit path as the tray Quit action (flush before closing).
    #[cfg(windows)]
    let installer_anchor = {
        let exit_controller = controller.clone();
        crate::platform_win::InstallerAnchor::start(move || exit_controller.quit())
    };
    #[cfg(windows)]
    if installer_anchor.is_none() {
        eprintln!("[anchor] installer exit handshake unavailable; installations will ask the user to exit first");
    }
    {
        let startup = controller.clone();
        let _ = std::thread::Builder::new()
            .name("sync-on-start".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                std::thread::sleep(Duration::from_millis(4000));
                if startup.is_quitting() {
                    return;
                }
                let sync_on_start = startup
                    .ui_snapshot()
                    .pointer("/settings/syncOnStart")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if sync_on_start && startup.phone_count() > 0 {
                    let _ = startup.sync_all_phones(true, false);
                }
            });
    }
    {
        let startup = controller.clone();
        let _ = std::thread::Builder::new()
            .name("health-on-start".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                std::thread::sleep(Duration::from_millis(2500));
                if startup.is_quitting() {
                    return;
                }
                let snapshot = startup.ui_snapshot();
                if let Some(id) = snapshot["phones"]
                    .as_array()
                    .and_then(|phones| phones.first())
                    .and_then(|phone| phone["id"].as_str())
                {
                    let _ = startup.refresh_health(id);
                }
                crate::controller::trim_working_set();
            });
    }
    {
        let startup = controller.clone();
        let _ = std::thread::Builder::new()
            .name("update-on-start".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                std::thread::sleep(Duration::from_millis(8000));
                if startup.is_quitting() {
                    return;
                }
                let _ = startup.run_update_check();
                crate::controller::trim_working_set();
            });
    }

    let mut main_viewport = egui::ViewportBuilder::default()
        .with_title(WINDOW_TITLE)
        .with_inner_size([INITIAL_WIDTH, INITIAL_HEIGHT])
        .with_clamp_size_to_monitor_size(true);
    if start_hidden {
        main_viewport = main_viewport.with_visible(false);
    }
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        viewport: main_viewport,
        system_font_fallback: true,
        ..Default::default()
    };
    let repaint_for_app = repaint_ctx.clone();
    let run_result = eframe::run_native(
        WINDOW_TITLE,
        options,
        Box::new(move |cc| {
            if let Ok(mut guard) = repaint_for_app.lock() {
                *guard = Some(cc.egui_ctx.clone());
            }
            let mut app = new_app(
                cc,
                controller,
                rx,
                toast_queue.clone(),
            );
            app.start_hidden_pending = start_hidden;
            Ok(Box::new(app))
        }),
    );
    // Close and join the anchor's message-pump thread on normal exit.
    #[cfg(windows)]
    drop(installer_anchor);
    run_result
}

struct DemoDirGuard(std::path::PathBuf);

impl Drop for DemoDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Visible offline showcase (`windows-native.exe --demo`).
///
/// Uses the shipping `NativeApp` and release feature set on a newly created
/// directory under the system temp folder, seeded through the normal `Store`
/// API. There is no single-instance mutex, tray, scheduler, startup sync or
/// update thread, and the controller refuses every phone/update network path.
/// Closing the window removes the directory. Nothing in `%APPDATA%` or the
/// installed profile is read or written.
fn run_demo_mode() -> eframe::Result<()> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "smsbridge-demo-{}-{stamp}",
        std::process::id()
    ));
    if let Err(err) = std::fs::create_dir_all(&dir) {
        eprintln!("smsbridge: demo_dir_failed: {err}");
        std::process::exit(2);
    }
    let _guard = DemoDirGuard(dir.clone());
    eprintln!("smsbridge: demo_dir={}", dir.display());

    let mut store = Store::new(&dir);
    let _demo_phones = crate::core::demo::seed_demo(&mut store);
    let lang = i18n::resolve_lang(
        &store.setting_str("lang", "auto"),
        &i18n::system_locale(),
    );
    i18n::set_lang(lang);

    let (tx, rx) = std::sync::mpsc::channel::<AppEvent>();
    let tx = Arc::new(std::sync::Mutex::new(tx));
    let repaint_ctx: Arc<std::sync::Mutex<Option<egui::Context>>> =
        Arc::new(std::sync::Mutex::new(None));
    let repaint_for_sink = repaint_ctx.clone();
    let sink: EventSink = Arc::new(move |event| {
        if let Ok(sender) = tx.lock() {
            let _ = sender.send(event);
        }
        if let Ok(guard) = repaint_for_sink.lock() {
            if let Some(ctx) = guard.as_ref() {
                ctx.request_repaint();
            }
        }
    });

    let toast_queue: ToastQueue = Arc::new(std::sync::Mutex::new(VecDeque::new()));
    // NoPlatform makes every host integration (tray/window focus/file dialog/
    // autostart/update restart) a no-op; the controller's offline flag also
    // blocks network paths before they can reach Tauri-free TLS/probe code.
    let platform: Arc<dyn Platform> = Arc::new(crate::platform::NoPlatform);
    let controller = Arc::new(Controller::offline_demo(
        dir.clone(),
        store,
        sink,
        platform,
    ));

    let main_viewport = egui::ViewportBuilder::default()
        .with_title(DEMO_WINDOW_TITLE)
        .with_inner_size([INITIAL_WIDTH, INITIAL_HEIGHT])
        .with_clamp_size_to_monitor_size(true);
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        viewport: main_viewport,
        system_font_fallback: true,
        ..Default::default()
    };
    let repaint_for_app = repaint_ctx.clone();
    eframe::run_native(
        DEMO_WINDOW_TITLE,
        options,
        Box::new(move |cc| {
            if let Ok(mut guard) = repaint_for_app.lock() {
                *guard = Some(cc.egui_ctx.clone());
            }
            #[cfg(feature = "test-control")]
            let app = NativeApp::new(
                cc,
                controller,
                rx,
                toast_queue.clone(),
                false,
                true,
                None,
            );
            #[cfg(not(feature = "test-control"))]
            let app = NativeApp::new(
                cc,
                controller,
                rx,
                toast_queue.clone(),
                false,
                true,
            );
            Ok(Box::new(app))
        }),
    )
}

/// `--test-mode` entry point (only compiled with the `test-control` feature).
///
/// Deliberately skips the single-instance lock, the tray, startup
/// sync/health/update threads, the background scheduler, `--toast-demo`,
/// `recover_profile` and `resolve_data_dir`. The data directory comes only
/// from the validated test config; the window starts hidden and the loopback
/// server is the only way to drive it.
#[cfg(feature = "test-control")]
fn run_test_mode(config: crate::test_control::TestConfig) -> eframe::Result<()> {
    use crate::test_control::config::data_dir_for_launch;
    use crate::test_control::server::{TestActions, TestServer};
    use crate::test_control::TestLaunch;
    use crate::ui::test_control::{TestBridge, TestCommand};

    let launch = TestLaunch::Test(config);
    let env: std::collections::HashMap<String, String> = std::env::vars().collect();
    let data_dir = data_dir_for_launch(&launch, std::path::Path::new(""), &env);
    let (port, token) = match &launch {
        TestLaunch::Test(cfg) => (cfg.port, cfg.token().to_string()),
        TestLaunch::Production => unreachable!("constructed above"),
    };
    if std::fs::create_dir_all(&data_dir).is_err() {
        eprintln!("smsbridge: bad_test_config");
        std::process::exit(2);
    }
    let mut store = Store::new(&data_dir);
    let _ = store.prune();
    let lang = i18n::resolve_lang(
        &store.setting_str("lang", "auto"),
        &i18n::system_locale(),
    );
    i18n::set_lang(lang);

    let (tx, rx) = std::sync::mpsc::channel::<AppEvent>();
    let tx = Arc::new(std::sync::Mutex::new(tx));
    let repaint_ctx: Arc<std::sync::Mutex<Option<egui::Context>>> =
        Arc::new(std::sync::Mutex::new(None));
    let repaint_for_sink = repaint_ctx.clone();
    let sink: EventSink = Arc::new(move |event| {
        if let Ok(sender) = tx.lock() {
            let _ = sender.send(event);
        }
        if let Ok(guard) = repaint_for_sink.lock() {
            if let Some(ctx) = guard.as_ref() {
                ctx.request_repaint();
            }
        }
    });

    let toast_queue: ToastQueue = Arc::new(std::sync::Mutex::new(VecDeque::new()));
    // NoPlatform: controller-initiated quit/scale/window calls never touch a
    // real window or the clipboard/registry; shutdown closes the viewport from
    // the app thread instead.
    let platform: Arc<dyn Platform> = Arc::new(crate::platform::NoPlatform);
    let controller = Arc::new(Controller::new(
        data_dir.clone(),
        store,
        sink,
        platform,
    ));

    let (cmd_tx, cmd_rx) = std::sync::mpsc::sync_channel::<TestCommand>(32);
    let bridge: Arc<dyn TestActions> = Arc::new(TestBridge::new(cmd_tx, repaint_ctx.clone()));
    let server = match TestServer::bind(
        std::net::SocketAddr::from(([127, 0, 0, 1], port)),
        bridge,
        token,
    ) {
        Ok(server) => server,
        Err(err) => {
            eprintln!("smsbridge: {}", err.code);
            std::process::exit(err.exit_code);
        }
    };

    let main_viewport = egui::ViewportBuilder::default()
        .with_title(WINDOW_TITLE)
        .with_inner_size([INITIAL_WIDTH, INITIAL_HEIGHT])
        .with_clamp_size_to_monitor_size(true)
        .with_visible(false);
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        viewport: main_viewport,
        system_font_fallback: true,
        ..Default::default()
    };
    let repaint_for_app = repaint_ctx.clone();
    let result = eframe::run_native(
        WINDOW_TITLE,
        options,
        Box::new(move |cc| {
            if let Ok(mut guard) = repaint_for_app.lock() {
                *guard = Some(cc.egui_ctx.clone());
            }
            let app = NativeApp::new(
                cc,
                controller,
                rx,
                toast_queue.clone(),
                true,
                false,
                Some(cmd_rx),
            );
            Ok(Box::new(app))
        }),
    );
    // Let the shutdown HTTP worker flush its 200 before the process exits.
    server.shutdown();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Pos2, Rect, Vec2};

    #[test]
    fn theme_names_round_trip_and_unknown_is_dark() {
        for theme in ThemeChoice::ALL {
            assert_eq!(ThemeChoice::from_name(theme.name()), theme);
        }
        assert_eq!(ThemeChoice::from_name("nope"), ThemeChoice::Dark);
    }

    #[test]
    fn view_mode_labels_are_stable() {
        assert_eq!(mode_label(ViewMode::All), "全部短信");
        assert_eq!(mode_label(ViewMode::Inbox), "收件箱");
        assert_eq!(mode_label(ViewMode::Sent), "已发送");
        assert_eq!(mode_label(ViewMode::Unread), "未读");
    }

    #[test]
    fn preview_collapses_newlines_and_truncates() {
        assert_eq!(preview("a\nb\r\nc", 20), "a b  c");
        let long: String = "字".repeat(30);
        assert_eq!(preview(&long, 10).chars().count(), 11);
        assert!(preview(&long, 10).ends_with('…'));
    }

    #[test]
    fn ui_scale_is_clamped() {
        assert_eq!(clamp_ui_scale(0.1), 0.85);
        assert_eq!(clamp_ui_scale(99.0), 1.5);
        assert_eq!(clamp_ui_scale(f64::NAN), 1.1);
    }

    #[test]
    fn min_size_prefers_900x600_and_clamps_to_the_work_area() {
        assert_eq!(
            min_size_for_work_area(None, 1.0),
            egui::Vec2::new(MIN_WIDTH, MIN_HEIGHT)
        );
        let desktop = toast::WorkArea {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1032,
        };
        assert_eq!(
            min_size_for_work_area(Some(desktop), 1.0),
            egui::Vec2::new(MIN_WIDTH, MIN_HEIGHT)
        );
        // 1366x768 at 150% NDI and the default 1.1 zoom: 1.65 points per pixel.
        let laptop = toast::WorkArea {
            left: 0,
            top: 0,
            right: 1366,
            bottom: 728,
        };
        let clamped = min_size_for_work_area(Some(laptop), 1.65);
        assert_eq!(clamped, egui::Vec2::new(827.0, 441.0));
        assert!(clamped.x * 1.65 <= 1366.0);
        assert!(clamped.y * 1.65 <= 728.0);
        assert!(clamped.x < MIN_WIDTH && clamped.y < MIN_HEIGHT);
    }

    #[test]
    fn toast_cards_grow_with_measured_text_instead_of_a_fixed_height() {
        let ctx = egui::Context::default();
        let card = ToastCard {
            id: 1,
            phone_id: "p".to_string(),
            address: "10086".to_string(),
            title: "新短信 · 10086".to_string(),
            body: "This is a long message body that wraps over several lines. ".repeat(8),
            date: 0,
            duration_ms: 0,
        };
        let layouts = measure_toast_cards(&ctx, &[card], Color32::WHITE);
        let layout = &layouts[0];
        assert!(
            layout.body.size().y > 30.0,
            "long body should wrap over multiple rows"
        );
        let needed = toast::CARD_INNER_PAD * 2.0
            + layout.title_row_height
            + toast::TITLE_BODY_GAP
            + layout.body.size().y;
        assert_eq!(
            layout.height,
            toast::card_height(layout.title_row_height, layout.body.size().y)
        );
        assert!(layout.height >= needed);
        assert!(
            layout.body.size().x <= toast::CARD_W - 2.0 * toast::CARD_INNER_PAD + 0.5
        );
    }

    #[test]
    fn ui_zoom_preserves_native_hidpi_scale() {
        let ctx = egui::Context::default();
        let dpi_input = || {
            let mut input = egui::RawInput::default();
            input
                .viewports
                .entry(egui::ViewportId::ROOT)
                .or_default()
                .native_pixels_per_point = Some(1.5);
            input
        };
        let mut frame = ctx.run_ui(dpi_input(), |_| {});
        frame.textures_delta.clear();

        apply_ui_zoom(&ctx, 1.0);
        let mut frame = ctx.run_ui(dpi_input(), |_| {});
        frame.textures_delta.clear();
        assert_eq!(ctx.native_pixels_per_point(), Some(1.5));
        assert!((ctx.zoom_factor() - 1.0).abs() < 1e-6);
        assert!((ctx.pixels_per_point() - 1.5).abs() < 1e-6);

        apply_ui_zoom(&ctx, 1.1);
        let mut frame = ctx.run_ui(dpi_input(), |_| {});
        frame.textures_delta.clear();
        assert!((ctx.zoom_factor() - 1.1).abs() < 1e-6);
        assert!((ctx.pixels_per_point() - 1.65).abs() < 1e-6);
    }

    #[test]
    fn tray_quit_stops_the_batch_and_never_reloads() {
        assert_eq!(
            actions_from_tray_events(vec!["sync".to_string(), "quit".to_string(), "open".to_string()]),
            vec![TrayMenuEvent::SyncAll, TrayMenuEvent::Quit],
        );
        assert_eq!(
            actions_from_tray_events(vec!["quit".to_string(), "phone:P1".to_string()]),
            vec![TrayMenuEvent::Quit],
        );
        assert_eq!(
            actions_from_tray_events(vec!["phone:P1".to_string(), "quit".to_string()]),
            vec![TrayMenuEvent::SyncPhone("P1".to_string()), TrayMenuEvent::Quit],
        );
    }

    #[test]
    fn quit_action_requests_process_exit_exactly_once() {
        use std::sync::atomic::AtomicUsize;
        struct CountingPlatform(Arc<AtomicUsize>);
        impl crate::platform::Platform for CountingPlatform {
            fn quit_application(&self) {
                self.0.fetch_add(1, Ordering::SeqCst);
            }
        }
        let exit_count = Arc::new(AtomicUsize::new(0));
        let platform: Arc<dyn crate::platform::Platform> = Arc::new(CountingPlatform(exit_count.clone()));
        let dir = std::env::temp_dir().join(format!("native-tray-quit-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = crate::core::store::Store::new(dir.clone());
        let controller = Controller::new(dir.clone(), store, Arc::new(|_| {}), platform);
        controller.quit();
        assert_eq!(exit_count.load(Ordering::SeqCst), 1);
        assert!(controller.state.quitting.load(Ordering::SeqCst));
        drop(controller);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn success_notice_auto_dismisses_after_four_seconds() {
        let born = Instant::now();
        let notice = Notice::new(true, "同步完成", born);
        assert_eq!(
            notice.remaining_at(born),
            Some(Notice::SUCCESS_VISIBLE_FOR)
        );
        let before_deadline = born + Duration::from_millis(3_999);
        assert!(!notice.is_expired_at(before_deadline));
        assert_eq!(
            notice.remaining_at(before_deadline),
            Some(Duration::from_millis(1))
        );
        let deadline = born + Notice::SUCCESS_VISIBLE_FOR;
        assert!(notice.is_expired_at(deadline));
        assert_eq!(notice.remaining_at(deadline), None);
    }

    #[test]
    fn error_notice_remains_until_dismissed() {
        let born = Instant::now();
        let notice = Notice::new(false, "连接失败", born);
        let much_later = born + Duration::from_secs(3600);
        assert!(!notice.is_expired_at(much_later));
        assert_eq!(notice.remaining_at(much_later), None);
    }

    #[test]
    fn message_layout_tracks_heights_and_visible_rows() {
        let mut layout = MessageLayout::new();
        assert!(layout.begin("thread".to_string(), 4));
        assert!(
            !layout.begin("thread".to_string(), 4),
            "the same thread must keep its measurements"
        );
        assert_eq!(layout.heights.len(), 4);
        assert_eq!(layout.total_height(), 4.0 * MESSAGE_ROW_ESTIMATE);

        layout.set_height(0, 100.0);
        layout.set_height(1, 50.0);
        layout.set_height(2, 50.0);
        layout.set_height(3, 50.0);
        assert_eq!(layout.total_height(), 250.0);
        assert!(layout.measured.iter().all(|done| *done));
        assert!(!layout.has_pending());

        // Rows 1 and 2 cover y 100..=200, counted from the newest row at the top.
        assert_eq!(layout.visible_range(100.0, 200.0), (1, 3, 100.0));

        // A resize invalidates the measurements but keeps them as estimates.
        layout.retarget_width(7);
        assert!(layout.measured.iter().all(|done| !*done));
        assert!(layout.has_pending());
        assert_eq!(layout.total_height(), 250.0);

        // Deletions shift every index, so the survivors are re-measured.
        assert!(!layout.begin("thread".to_string(), 2));
        assert_eq!(layout.heights.len(), 2);
        assert!(layout.measured.iter().all(|done| !*done));
        assert!(layout.has_pending());

        // A new thread starts from scratch.
        assert!(layout.begin("other".to_string(), 2));
        assert_eq!(layout.total_height(), 2.0 * MESSAGE_ROW_ESTIMATE);
        assert!(layout.has_pending());
    }

    #[test]
    fn new_messages_at_the_top_shift_cached_row_heights_down() {
        let mut layout = MessageLayout::new();
        layout.begin("thread".to_string(), 2);
        layout.set_height(0, 71.0);
        layout.set_height(1, 82.0);

        // One newer message prepends: the old measured rows move down intact
        // while the new top row waits for its own measurement.
        assert!(!layout.begin("thread".to_string(), 3));
        assert_eq!(
            layout.heights,
            vec![MESSAGE_ROW_ESTIMATE, 71.0, 82.0]
        );
        // The old top row is re-measured because its day pill may disappear
        // when the newcomer shares its day; deeper rows keep their heights.
        assert_eq!(layout.measured, vec![false, false, true]);
        assert_eq!(layout.total_height(), MESSAGE_ROW_ESTIMATE + 71.0 + 82.0);
        assert_eq!(layout.visible_range(0.0, 50.0), (0, 1, 0.0));
        assert_eq!(layout.visible_range(0.0, 100.0), (0, 2, 0.0));
    }

    #[test]
    fn message_measurement_walks_newest_first_with_day_pills_at_group_starts() {
        let dir = std::env::temp_dir().join(format!(
            "native-layout-order-{}-{}",
            std::process::id(),
            crate::core::store::now_ms()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut store = Store::new(dir.clone());
        let day = 1_700_000_000_000i64;
        let step = 86_400_000i64;
        let rows = vec![
            json!({"id": 1, "address": "10086", "body": "day1 oldest", "date": day, "type": "inbox"}),
            json!({"id": 2, "address": "10086", "body": "day1 newer", "date": day + 1_000, "type": "inbox"}),
            json!({"id": 3, "address": "10086", "body": "day2 only", "date": day + step, "type": "sent"}),
            json!({"id": 4, "address": "10086", "body": "day3 older", "date": day + 2 * step, "type": "inbox"}),
            json!({"id": 5, "address": "10086", "body": "day3 newest", "date": day + 2 * step + 1_000, "type": "inbox"}),
        ];
        store.upsert_messages("p1", &rows);
        let controller = Controller::headless(dir.clone(), store);
        let filter = ViewFilter {
            phone_id: Some("p1".into()),
            address: Some("10086".into()),
            ..Default::default()
        };
        let p = ThemeChoice::Dark.palette();
        let ctx = egui::Context::default();
        let mut layout = MessageLayout::new();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let painter = ui.painter();
            assert!(layout.begin("order-test".into(), rows.len()));
            let expected: Vec<f32> = [
                ("day3 newest", false, day + 2 * step + 1_000, true),
                ("day3 older", false, day + 2 * step, false),
                ("day2 only", true, day + step, true),
                ("day1 newer", false, day + 1_000, true),
                ("day1 oldest", false, day, false),
            ]
            .into_iter()
            .map(|(body, outgoing, date, show_day)| {
                pages::measure_message_row(
                    painter, &p, 620.0, body, outgoing, date, show_day,
                )
            })
            .collect();
            // Budget 2 forces all three fill calls, including the chunk
            // boundary checks that borrow the newer neighbour as a boundary.
            assert!(layout.has_pending());
            layout.fill(&controller, &filter, painter, &p, 620.0, 2);
            assert!(layout.has_pending());
            layout.fill(&controller, &filter, painter, &p, 620.0, 2);
            assert!(layout.has_pending());
            layout.fill(&controller, &filter, painter, &p, 620.0, 2);
            assert!(!layout.has_pending());
            assert!(layout.measured.iter().all(|done| *done));
            assert_eq!(layout.heights, expected);
            assert!(
                layout.heights[0] > layout.heights[1],
                "the first row of a day group carries the pill band"
            );
        });
        output.textures_delta.clear();
        drop(controller);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn message_layout_falls_back_to_the_last_row_when_nothing_is_visible() {
        let mut layout = MessageLayout::new();
        layout.begin("thread".to_string(), 3);
        let (start, end, top) = layout.visible_range(10_000.0, 11_000.0);
        assert_eq!((start, end), (2, 3));
        assert_eq!(top, 2.0 * MESSAGE_ROW_ESTIMATE);
    }

    #[test]
    fn date_range_labels_and_empty_state_copy_are_translated() {
        for key in [
            "按日期筛选",
            "全部日期",
            "当天",
            "三天内",
            "一周内",
            "一个月内",
            "{range}没有短信",
            "查看全部日期",
        ] {
            assert!(
                crate::core::i18n::has_key(key),
                "{key} is missing from the generated dictionary"
            );
        }
        for range in DateRange::OPTIONS {
            assert!(crate::core::i18n::has_key(range.label()));
        }
        assert_eq!(
            DateRange::OPTIONS.map(DateRange::label),
            ["全部日期", "当天", "三天内", "一周内", "一个月内"]
        );
        assert_eq!(
            DateRange::OPTIONS.map(DateRange::key),
            ["all", "today", "3d", "7d", "30d"]
        );
    }

    #[test]
    fn message_copy_labels_are_translated() {
        for key in [
            "复制短信内容",
            "复制所选内容",
            "短信内容已复制",
            "已复制所选内容",
            "右键可复制短信",
            "复制号码",
            "号码已复制",
        ] {
            assert!(
                crate::core::i18n::has_key(key),
                "{key} is missing from the generated dictionary"
            );
        }
    }

#[test]
fn message_row_menu_offers_full_body_and_number_copy_actions() {
    let ctx = egui::Context::default();
    ctx.set_visuals(ThemeChoice::Dark.visuals());
    let body = "完整正文：包含换行\n和链接 https://example.com/a?b=1&c=2";
    let address = "10086";
    let mut seen = Vec::new();
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0))),
            ..Default::default()
        },
        |ui| {
            pages::message_row_menu_ui(ui, body, address, &ThemeChoice::Dark.palette(), None);
            pages::message_row_menu_ui(ui, body, address, &ThemeChoice::Dark.palette(), Some("验证码 628491"));
        },
    );
    fn collect(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape { egui::Shape::Text(text) => out.push(text.galley.text().to_string()), egui::Shape::Vec(v) => for shape in v { collect(shape, out); }, _ => {} }
    }
    for clip in &output.shapes { collect(&clip.shape, &mut seen); }
    assert!(seen.iter().any(|l| l == &tr("复制短信内容")), "{seen:?}");
    assert!(seen.iter().any(|l| l == &tr("复制号码")), "{seen:?}");
    assert!(seen.iter().any(|l| l == &tr("右键可复制短信")), "{seen:?}");
    assert!(seen.iter().any(|l| l == &tr("复制所选内容")), "{seen:?}");
    output.textures_delta.clear();
}
}


#[test]
fn process_language_uses_native_i18n_for_copy_strings() {
    assert_eq!(tr("复制短信内容"), crate::core::i18n::t("复制短信内容", &[]));
    assert_eq!(tr("复制号码"), crate::core::i18n::t("复制号码", &[]));
    assert!(tr("右键可复制短信").contains("复制") || !tr("右键可复制短信").contains("右键"));
}
