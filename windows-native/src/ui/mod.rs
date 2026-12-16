//! M2 native main window (eframe/egui + glow).
//!
//! The window reads small snapshots and paged query results from the
//! controller. It never asks for a snapshot that carries message rows: the
//! virtual lists fetch one screenful at a time with `query_page`.

use std::collections::VecDeque;
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{self, Align, Color32, Layout, RichText};
use serde_json::{json, Map, Value};

use crate::controller::Controller;
use crate::core::export::format_timestamp;
use crate::core::i18n;
use crate::core::store::Store;
use crate::core::toast::{self, ToastStack};
use crate::events::{AppEvent, EventSink};
use crate::platform::Platform;
use crate::query::{ConversationSummary, SimOption, ViewCounts, ViewFilter, ViewMode};

pub const WINDOW_TITLE: &str = "Windows SMS Bridge";
const TOAST_WINDOW_TITLE: &str = "Windows SMS Bridge Toast";
const TOAST_VIEWPORT_KEY: &str = "windows-sms-bridge-toast";
const INITIAL_WIDTH: f32 = 1000.0;
const INITIAL_HEIGHT: f32 = 640.0;
const MIN_WIDTH: f32 = 900.0;
const MIN_HEIGHT: f32 = 600.0;
const CONVERSATION_ROW_HEIGHT: f32 = 68.0;
const MESSAGE_ROW_HEIGHT: f32 = 68.0;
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

    /// Approximate the original CSS palette (`styles.css` theme tokens).
    pub fn visuals(self) -> egui::Visuals {
        let (bg, faint, text, accent) = match self {
            ThemeChoice::Dark => (
                Color32::from_rgb(6, 6, 10),
                Color32::from_rgb(15, 17, 28),
                Color32::from_rgb(243, 244, 250),
                Color32::from_rgb(125, 140, 255),
            ),
            ThemeChoice::Light => (
                Color32::from_rgb(231, 234, 239),
                Color32::from_rgb(219, 223, 231),
                Color32::from_rgb(23, 26, 32),
                Color32::from_rgb(79, 107, 255),
            ),
            ThemeChoice::Paper => (
                Color32::from_rgb(233, 226, 211),
                Color32::from_rgb(221, 211, 191),
                Color32::from_rgb(31, 26, 20),
                Color32::from_rgb(95, 111, 245),
            ),
        };
        let mut visuals = if self == ThemeChoice::Dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        visuals.panel_fill = bg;
        visuals.window_fill = bg;
        visuals.extreme_bg_color = faint;
        visuals.faint_bg_color = faint;
        visuals.override_text_color = Some(text);
        visuals.hyperlink_color = accent;
        visuals.selection.bg_fill = accent.gamma_multiply(0.32);
        visuals.selection.stroke = egui::Stroke::new(1.0, accent);
        visuals.widgets.hovered.bg_fill = accent.gamma_multiply(0.18);
        visuals.widgets.active.bg_fill = accent.gamma_multiply(0.28);
        visuals
    }
}

pub fn clamp_ui_scale(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(UI_SCALE_MIN, UI_SCALE_MAX)
    } else {
        1.1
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

fn conversation_counts(conversations: usize, messages: usize) -> String {
    match i18n::get_lang() {
        "en" => format!("{conversations} conversations · {messages} messages"),
        "ja" => format!("{conversations} 件の会話 · {messages} 件のメッセージ"),
        _ => format!("{conversations} 个会话 · {messages} 条消息"),
    }
}

fn truncation_note(shown: usize, total: usize) -> String {
    match i18n::get_lang() {
        "en" => format!("Showing first {shown} of {total} conversations"),
        "ja" => format!("{total} 件中最初の {shown} 件を表示"),
        _ => format!("显示前 {shown} 个会话（共 {total} 个）"),
    }
}

fn direction_received() -> String {
    match i18n::get_lang() {
        "en" => "Received".to_string(),
        "ja" => "受信".to_string(),
        _ => "收到".to_string(),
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
    About,
    AddPhone,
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

#[derive(Debug)]
enum UiAction {
    SetMode(ViewMode),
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
    OpenAbout,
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
    ui_scale: f64,
    scroll_top: bool,
    started: Instant,
    first_frame_logged: bool,
    frames: u64,
    last_error: Option<String>,
    page: Page,
    add: AddPhoneState,
    rename_id: Option<String>,
    rename_text: String,
    confirm_delete: Option<String>,
    confirm_clear: bool,
    notice: Option<(bool, String)>,
    ctx: Option<egui::Context>,
    toast_queue: ToastQueue,
    toast_stack: ToastStack,
    toast_born: Vec<(u64, Instant)>,
    tray: Option<tray_icon::TrayIcon>,
    tray_signature: String,
    tray_events: Arc<std::sync::Mutex<Vec<String>>>,
    start_hidden_pending: bool,
}

impl NativeApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        controller: Arc<Controller>,
        rx: Receiver<AppEvent>,
        started: Instant,
        toast_queue: ToastQueue,
    ) -> Self {
        let tray_events: Arc<std::sync::Mutex<Vec<String>>> =
            Arc::new(std::sync::Mutex::new(Vec::new()));
        {
            let queue = tray_events.clone();
            let repaint_ctx = cc.egui_ctx.clone();
            let handler: tray_icon::menu::MenuEventHandler = Arc::new(move |event: tray_icon::menu::MenuEvent| {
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
            ui_scale: 1.1,
            scroll_top: true,
            started,
            first_frame_logged: false,
            frames: 0,
            last_error: None,
            page: Page::Main,
            add: AddPhoneState::default(),
            rename_id: None,
            rename_text: String::new(),
            confirm_delete: None,
            confirm_clear: false,
            notice: None,
            ctx: None,
            toast_queue,
            toast_stack: ToastStack::default(),
            toast_born: Vec::new(),
            tray: None,
            tray_signature: String::new(),
            tray_events,
            start_hidden_pending: false,
        };
        app.reload();
        cc.egui_ctx.set_visuals(app.theme.visuals());
        cc.egui_ctx.set_pixels_per_point(app.ui_scale as f32);
        app.sync_tray();
        app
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
            if self.theme != old_theme {
                ctx.set_visuals(self.theme.visuals());
            }
            if (self.ui_scale - old_scale).abs() > f64::EPSILON {
                ctx.set_pixels_per_point(self.ui_scale as f32);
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

    fn sync_tray(&mut self) {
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
            match tray_icon::Icon::from_path(
                concat!(env!("CARGO_MANIFEST_DIR"), "/assets/tray.ico"),
                Some((32, 32)),
            ) {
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

    fn drain_tray_events(&mut self) {
        let events: Vec<String> = {
            let mut queue = match self.tray_events.lock() {
                Ok(queue) => queue,
                Err(_) => return,
            };
            queue.drain(..).collect()
        };
        if events.is_empty() {
            return;
        }
        for id in events {
            match id.as_str() {
                "sync" => self.controller.sync_all_from_tray(),
                "open" | "tray:click" => self.controller.show_window(),
                "autostart" => {
                    let current = self.snapshot["settings"]["autoStart"]
                        .as_bool()
                        .unwrap_or(false);
                    self.controller.set_autostart_from_tray(!current);
                }
                "quit" => {
                    self.controller.quit();
                    return;
                }
                other => {
                    if let Some(phone_id) = other.strip_prefix("phone:") {
                        self.controller.show_window();
                        self.controller.sync_device_from_tray(phone_id.to_string());
                    }
                }
            }
        }
        self.reload();
    }

    fn tick_toasts(&mut self) {
        while let Ok(mut queue) = self.toast_queue.lock() {
            let Some(toast) = queue.pop_front() else {
                break;
            };
            let card = self.toast_stack.push(toast);
            self.toast_born.push((card.id, Instant::now()));
        }
        let now = Instant::now();
        let expired: Vec<u64> = self
            .toast_born
            .iter()
            .filter(|(_, born)| now.duration_since(*born).as_millis() >= toast::CARD_DURATION_MS as u128)
            .map(|(id, _)| *id)
            .collect();
        for id in expired {
            self.toast_stack.remove(id);
            self.toast_born.retain(|(existing, _)| *existing != id);
        }
    }

    /// Draw the toast stack in a borderless, always-on-top viewport.
    /// Returns `(card id, click_opened_conversation)`.
    fn toast_viewport(&mut self, ctx: &egui::Context) -> Option<(u64, bool)> {
        if self.toast_stack.is_empty() {
            return None;
        }
        let cards = self.toast_stack.cards();
        let height = toast::window_height(cards.len());
        let points_per_pixel = ctx.pixels_per_point().max(0.1);
        let work = primary_work_area().unwrap_or(toast::WorkArea {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        });
        let (x, y) = toast::anchor_position(
            work,
            (toast::WINDOW_W as f32 * points_per_pixel).round() as u32,
            (height as f32 * points_per_pixel).round() as u32,
            toast::EDGE_RIGHT as i32,
            toast::EDGE_BOTTOM as i32,
        );
        let theme = self.theme.visuals();
        let background = theme.panel_fill;
        let card_fill = theme.extreme_bg_color;
        let foreground = theme.override_text_color.unwrap_or(Color32::WHITE);
        let accent = theme.hyperlink_color;
        let mut outcome: Option<(u64, bool)> = None;
        let builder = egui::ViewportBuilder::default()
            .with_title(TOAST_WINDOW_TITLE)
            .with_decorations(false)
            .with_resizable(false)
            .with_transparent(true)
            .with_taskbar(false)
            .with_active(false)
            .with_window_level(egui::WindowLevel::AlwaysOnTop)
            .with_inner_size([toast::WINDOW_W as f32, height as f32])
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
                        ui.add_space(toast::PAD_TOP as f32);
                        for (index, card) in cards.iter().enumerate() {
                            if index > 0 {
                                ui.add_space(toast::CARD_GAP as f32);
                            }
                            egui::Frame::new()
                                .fill(card_fill)
                                .stroke(egui::Stroke::new(1.0, accent.gamma_multiply(0.6)))
                                .corner_radius(10.0)
                                .inner_margin(10.0)
                                .show(ui, |ui| {
                                    ui.set_width((toast::CARD_W - 20.0) as f32);
                                    ui.horizontal(|ui| {
                                        if ui
                                            .add(
                                                egui::Label::new(
                                                    RichText::new(&card.title)
                                                        .strong()
                                                        .size(14.0)
                                                        .color(foreground),
                                                )
                                                .sense(egui::Sense::click()),
                                            )
                                            .clicked()
                                        {
                                            outcome = Some((card.id, true));
                                        }
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if ui.small_button("×").clicked() {
                                                outcome = Some((card.id, false));
                                            }
                                        });
                                    });
                                    let body = preview(&card.body, 140);
                                    if ui
                                        .add(
                                            egui::Label::new(
                                                RichText::new(body).size(13.0).color(foreground),
                                            )
                                            .sense(egui::Sense::click()),
                                        )
                                        .clicked()
                                    {
                                        outcome = Some((card.id, true));
                                    }
                                });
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
                self.notice = Some((true, i18n::t("已导入「{name}」", &[("name", &label)])));
                self.add = AddPhoneState::default();
                self.page = Page::Main;
                self.reload();
            }
            Err(error) => self.add.hint = Some((false, error)),
        }
    }

    fn apply_action(&mut self, action: UiAction, ctx: &egui::Context) {
        let old_theme = self.theme;
        let old_scale = self.ui_scale;
        match action {
            UiAction::SetMode(mode) => {
                self.filter.mode = mode;
                self.filter.address = None;
                self.scroll_top = true;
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
                ctx.set_visuals(theme.visuals());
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
                ctx.set_pixels_per_point(scale as f32);
                let mut patch = Map::new();
                patch.insert("uiScale".to_string(), json!(scale));
                if let Err(error) = self.controller.settings_set(patch) {
                    self.last_error = Some(error);
                }
                self.reload();
            }
            UiAction::Reload => self.reload(),
            UiAction::OpenSettings => self.page = Page::Settings,
            UiAction::OpenDevices => self.page = Page::Devices,
            UiAction::OpenAbout => self.page = Page::About,
            UiAction::OpenAddPhone => {
                self.reset_add();
                self.page = Page::AddPhone;
            }
            UiAction::BackToMain => {
                self.page = Page::Main;
                self.add = AddPhoneState::default();
                self.rename_id = None;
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
                Ok(_) => self.notice = Some((true, tl("同步完成", "Sync complete", "同期完了"))),
                Err(error) => self.notice = Some((false, error)),
            },
            UiAction::SyncPhone(id) => match self.controller.sync_one(&id) {
                Ok(_) => self.notice = Some((true, tl("同步完成", "Sync complete", "同期完了"))),
                Err(error) => self.notice = Some((false, error)),
            },
            UiAction::ExportCsv => match self.controller.messages_export(None) {
                Ok(value) => {
                    if value.get("saved").and_then(Value::as_bool).unwrap_or(false) {
                        let count = value.get("count").and_then(Value::as_u64).unwrap_or(0);
                        let n = count.to_string();
                        self.notice = Some((
                            true,
                            i18n::t("已导出 {n} 条到 CSV", &[("n", &n)]),
                        ));
                    }
                }
                Err(error) => self.notice = Some((false, error)),
            },
            UiAction::ClearMessages => self.confirm_clear = true,
            UiAction::ConfirmClear => {
                self.confirm_clear = false;
                match self.controller.messages_clear(None) {
                    Ok(_) => {
                        self.notice = Some((
                            true,
                            tl(
                                "已清空本地缓存",
                                "Local cache cleared",
                                "ローカルキャッシュを消去しました",
                            ),
                        ))
                    }
                    Err(error) => self.notice = Some((false, error)),
                }
                self.reload();
            }
            UiAction::CheckUpdate => {
                let _ = self.controller.run_update_check();
                self.reload();
                let update = &self.snapshot["app"]["update"];
                if let Some(error) = update.get("error").and_then(Value::as_str) {
                    if !error.is_empty() {
                        let text = i18n::t("检查更新失败：{msg}", &[("msg", error)]);
                        self.notice = Some((false, text));
                    }
                } else if update
                    .get("available")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                {
                    let version = update.get("version").and_then(Value::as_str).unwrap_or("");
                    self.notice = Some((true, i18n::t("发现新版本 {v}", &[("v", version)])));
                } else {
                    self.notice = Some((true, tr("已是最新版本")));
                }
            }
            UiAction::ApplyUpdate => match self.controller.update_apply() {
                Ok(_) => self.notice = Some((true, tr("正在下载更新…"))),
                Err(error) => self.notice = Some((false, error)),
            },
            UiAction::OpenDataDir => match self.controller.app_open_data_dir() {
                Ok(_) => {}
                Err(error) => self.notice = Some((false, error)),
            },
            UiAction::RevealConfig => match self.controller.app_reveal_config() {
                Ok(_) => {}
                Err(error) => self.notice = Some((false, error)),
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
            }
            UiAction::RenameCommit => {
                if let Some(id) = self.rename_id.clone() {
                    let name = self.rename_text.trim().to_string();
                    if !name.is_empty() {
                        match self.controller.phone_rename(&id, &name) {
                            Ok(_) => self.rename_id = None,
                            Err(error) => self.notice = Some((false, error)),
                        }
                    }
                    self.reload();
                }
            }
            UiAction::RenameCancel => self.rename_id = None,
            UiAction::DeletePhone(id) => self.confirm_delete = Some(id),
            UiAction::ConfirmDelete => {
                if let Some(id) = self.confirm_delete.take() {
                    match self.controller.phone_remove(&id) {
                        Ok(_) => self.notice = Some((
                            true,
                            tl("已删除设备", "Device removed", "デバイスを削除しました"),
                        )),
                        Err(error) => self.notice = Some((false, error)),
                    }
                    self.reload();
                }
            }
            UiAction::CancelDelete => self.confirm_delete = None,
            UiAction::HealthCheck(id) => match self.controller.phone_health(&id) {
                Ok(value) if !value.is_null() => {
                    let text = health_summary(&value);
                    self.notice = Some((true, text));
                }
                Ok(_) => self.notice = Some((false, tr("连接失败"))),
                Err(error) => self.notice = Some((false, error)),
            },
            UiAction::DismissNotice => self.notice = None,
        }
        if self.theme != old_theme {
            ctx.set_visuals(self.theme.visuals());
        }
        if (self.ui_scale - old_scale).abs() > f64::EPSILON {
            ctx.set_pixels_per_point(self.ui_scale as f32);
        }
    }

    fn header(&self, ui: &mut egui::Ui, action: &mut Option<UiAction>) {
        let version = self
            .snapshot
            .pointer("/app/version")
            .and_then(Value::as_str)
            .unwrap_or(env!("CARGO_PKG_VERSION"));
        egui::Panel::top("native-header")
            .exact_size(46.0)
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(RichText::new(WINDOW_TITLE).strong().size(17.0));
                    ui.label(RichText::new(format!("v{version}")).weak().size(12.0));
                    ui.separator();
                    let sync = &self.snapshot["sync"];
                    if sync["running"].as_bool().unwrap_or(false) {
                        ui.spinner();
                        ui.label(tr("同步中…"));
                    } else {
                        let last_at = sync["lastAt"].as_i64().unwrap_or(0);
                        if last_at > 0 {
                            ui.label(format!("{} {}", tr("上次同步"), short_time(last_at)));
                        } else {
                            ui.label(tr("尚未同步"));
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        for theme in [
                            ThemeChoice::Paper,
                            ThemeChoice::Light,
                            ThemeChoice::Dark,
                        ] {
                            if ui
                                .selectable_label(self.theme == theme, i18n::t(theme.label(), &[]))
                                .clicked()
                            {
                                *action = Some(UiAction::SetTheme(theme));
                            }
                        }
                        ui.separator();
                        if ui.small_button("+").clicked() {
                            *action = Some(UiAction::SetScale(self.ui_scale + 0.05));
                        }
                        ui.label(format!("{:.0}%", self.ui_scale * 100.0));
                        if ui.small_button("-").clicked() {
                            *action = Some(UiAction::SetScale(self.ui_scale - 0.05));
                        }
                        ui.label(tr("界面缩放"));
                        ui.separator();
                        ui.label(tr("外观主题"));
                    });
                });
            });
    }

    fn sidebar(&self, ui: &mut egui::Ui, action: &mut Option<UiAction>) {
        egui::Panel::left("native-sidebar")
            .exact_size(230.0)
            .show(ui, |ui| {
                ui.add_space(8.0);
                ui.label(RichText::new(tr("视图")).strong());
                for mode in ViewMode::ALL_MODES {
                    let label = format!(
                        "{}  {}",
                        i18n::t(mode_label(mode), &[]),
                        self.counts.for_mode(mode)
                    );
                    if ui.selectable_label(self.filter.mode == mode, label).clicked() {
                        *action = Some(UiAction::SetMode(mode));
                    }
                }
                ui.separator();
                ui.label(RichText::new(tr("设备")).strong());
                if ui
                    .selectable_label(self.filter.phone_id.is_none(), tr("全部设备"))
                    .clicked()
                {
                    *action = Some(UiAction::SetPhone(None));
                }
                for (id, name) in phone_entries(&self.snapshot) {
                    let selected = self.filter.phone_id.as_deref() == Some(id.as_str());
                    if ui.selectable_label(selected, name).clicked() {
                        *action = Some(UiAction::SetPhone(Some(id)));
                    }
                }
                ui.separator();
                ui.label(RichText::new(tl("SIM 卡", "SIM cards", "SIM カード")).strong());
                if ui
                    .selectable_label(self.filter.sim.is_none(), tr("全部卡"))
                    .clicked()
                {
                    *action = Some(UiAction::SetSim(None));
                }
                for sim in &self.sims {
                    let selected = self.filter.sim.as_deref() == Some(sim.key.as_str());
                    if ui.selectable_label(selected, sim_label(sim)).clicked() {
                        *action = Some(UiAction::SetSim(Some(sim.key.clone())));
                    }
                }
                ui.separator();
                if ui.button(tl("刷新", "Refresh", "更新")).clicked() {
                    *action = Some(UiAction::Reload);
                }
                if ui.button(tr("立即同步全部")).clicked() {
                    *action = Some(UiAction::SyncAll);
                }
                ui.separator();
                if ui.button(tr("设置")).clicked() {
                    *action = Some(UiAction::OpenSettings);
                }
                if ui.button(tr("设备")).clicked() {
                    *action = Some(UiAction::OpenDevices);
                }
                if ui.button(tr("关于")).clicked() {
                    *action = Some(UiAction::OpenAbout);
                }
                if ui.button(tr("配对手机")).clicked() {
                    *action = Some(UiAction::OpenAddPhone);
                }
                if let Some(error) = &self.last_error {
                    ui.colored_label(Color32::from_rgb(220, 80, 80), error);
                }
            });
    }

    fn central(&mut self, ui: &mut egui::Ui, action: &mut Option<UiAction>) {
        if let Some(address) = self.filter.address.clone() {
            self.detail_ui(ui, &address, action);
        } else {
            self.conversation_list_ui(ui, action);
        }
    }

    fn conversation_list_ui(&mut self, ui: &mut egui::Ui, action: &mut Option<UiAction>) {
        ui.horizontal(|ui| {
            ui.label("🔍");
            let response = ui.add(
                egui::TextEdit::singleline(&mut self.query_text)
                    .hint_text(tr("搜索号码或内容"))
                    .desired_width(300.0),
            );
            if response.changed() {
                *action = Some(UiAction::SetQuery(self.query_text.trim().to_string()));
            }
            if !self.query_text.is_empty() && ui.button(tl("清空", "Clear", "クリア")).clicked() {
                self.query_text.clear();
                *action = Some(UiAction::SetQuery(String::new()));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(conversation_counts(
                    self.conversation_total,
                    self.counts.for_mode(self.filter.mode),
                ));
            });
        });
        ui.separator();

        if self.conversation_total == 0 {
            ui.centered_and_justified(|ui| {
                ui.label(tr("没有匹配的短信"));
            });
            return;
        }

        let rows = self.conversations.clone();
        let count = rows.len().min(self.conversation_total);
        let mut scroll = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .max_height(ui.available_height());
        if self.scroll_top {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        scroll.show_rows(ui, CONVERSATION_ROW_HEIGHT, count, |ui, range| {
            for index in range {
                let row = &rows[index];
                let block = if row.unread > 0 {
                    format!("● {}   {}", row.unread, row.address)
                } else {
                    row.address.clone()
                };
                let text = format!(
                    "{}   ·   {}\n{}",
                    block,
                    short_time(row.last_date),
                    preview(&row.last_body, 56)
                );
                let clicked = ui
                    .add_sized(
                        [ui.available_width(), CONVERSATION_ROW_HEIGHT],
                        egui::Button::new(RichText::new(text).size(13.0)).frame(false),
                    )
                    .clicked();
                if clicked {
                    *action = Some(UiAction::OpenConversation(row.address.clone()));
                }
            }
        });
        self.scroll_top = false;

        if self.conversation_total > rows.len() {
            ui.label(truncation_note(rows.len(), self.conversation_total));
        }
    }

    fn detail_ui(
        &mut self,
        ui: &mut egui::Ui,
        address: &str,
        action: &mut Option<UiAction>,
    ) {
        ui.horizontal(|ui| {
            if ui.button(tl("← 返回会话", "← Back to conversations", "← 会話一覧")).clicked() {
                *action = Some(UiAction::BackToList);
            }
            ui.separator();
            ui.label(RichText::new(address).strong().size(16.0));
            let n = self.detail_total.to_string();
            ui.label(i18n::t("{n} 条", &[("n", &n)]));
        });
        ui.separator();

        if self.detail_total == 0 {
            ui.centered_and_justified(|ui| {
                ui.label(tr("没有匹配的短信"));
            });
            return;
        }

        let controller = self.controller.clone();
        let filter = self.filter.clone();
        let scroll = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .max_height(ui.available_height())
            .id_salt("native-message-detail")
            .stick_to_bottom(true);
        let total = self.detail_total;
        scroll.show_rows(ui, MESSAGE_ROW_HEIGHT, total, |ui, range| {
            // query_page is newest-first; render the thread oldest-first like the
            // old Electron client, opening at the bottom (newest message).
            // One extra row gives the day-boundary check its previous message.
            let page = controller.query_page(&filter, total - range.end, range.len() + 1);
            let mut rows: Vec<&Value> = page.rows.iter().rev().collect();
            let mut previous_day = None;
            if range.start > 0 && rows.len() > range.len() {
                if let Some(older) = rows.first() {
                    previous_day = Some(day_key(
                        older.get("date").and_then(Value::as_i64).unwrap_or(0),
                    ));
                }
                rows.remove(0);
            }
            for row in rows {
                let direction = if row.get("type").and_then(Value::as_str) == Some("sent") {
                    tr("已发送")
                } else {
                    direction_received()
                };
                let date = row.get("date").and_then(Value::as_i64).unwrap_or(0);
                let body = row.get("body").and_then(Value::as_str).unwrap_or("");
                let today = day_key(date);
                let day_header = if previous_day == Some(today) {
                    String::new()
                } else {
                    format!("── {} ──\n", day_label(date))
                };
                let text = format!(
                    "{day_header}{direction} · {}\n{}",
                    short_time(date),
                    preview(body, 120)
                );
                ui.add_sized(
                    [ui.available_width(), MESSAGE_ROW_HEIGHT],
                    egui::Button::new(RichText::new(text).size(13.0)).frame(false),
                );
                previous_day = Some(today);
            }
        });
        self.scroll_top = false;
    }

    fn subpage_bar(&self, ui: &mut egui::Ui, title: &str, action: &mut Option<UiAction>) {
        egui::Panel::top("native-subpage-bar")
            .exact_size(46.0)
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    if ui.button(tl("← 返回", "← Back", "← 戻る")).clicked() {
                        *action = Some(UiAction::BackToMain);
                    }
                    ui.separator();
                    ui.label(RichText::new(title).strong().size(17.0));
                });
            });
    }

    fn settings_page(&mut self, ui: &mut egui::Ui, action: &mut Option<UiAction>) {
        self.subpage_bar(ui, &tr("设置"), action);
        let settings = self.snapshot["settings"].clone();
        let theme = self.theme;
        let ui_scale = self.ui_scale;
        let lang = settings
            .get("lang")
            .and_then(Value::as_str)
            .unwrap_or("auto")
            .to_string();
        let total = self.snapshot["stats"]["total"].as_u64().unwrap_or(0);
        let data_dir = self.snapshot["app"]["dataDir"]
            .as_str()
            .unwrap_or("")
            .to_string();
        let confirm_clear = self.confirm_clear;

        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.heading(tr("外观主题"));
                ui.horizontal(|ui| {
                    for choice in ThemeChoice::ALL {
                        if ui
                            .selectable_label(theme == choice, i18n::t(choice.label(), &[]))
                            .clicked()
                        {
                            *action = Some(UiAction::SetTheme(choice));
                        }
                    }
                });

                ui.add_space(12.0);
                ui.heading(tr("语言"));
                ui.horizontal(|ui| {
                    for (value, label) in [
                        ("auto", "自动"),
                        ("zh", "简体中文"),
                        ("en", "English"),
                        ("ja", "日本語"),
                    ] {
                        if ui.selectable_label(lang == value, label).clicked() {
                            *action = Some(UiAction::SetLanguage(value.to_string()));
                        }
                    }
                });

                ui.add_space(12.0);
                ui.heading(tr("界面缩放"));
                ui.horizontal(|ui| {
                    if ui.button("−").clicked() {
                        *action = Some(UiAction::SetScale(ui_scale - 0.05));
                    }
                    ui.label(format!("{:.0}%", ui_scale * 100.0));
                    if ui.button("+").clicked() {
                        *action = Some(UiAction::SetScale(ui_scale + 0.05));
                    }
                });

                ui.add_space(12.0);
                for (key, label) in [
                    ("autoStart", "开机自动启动"),
                    ("startHidden", "启动后最小化"),
                    ("closeToTray", "关闭窗口时最小化到托盘"),
                    ("syncOnStart", "启动时自动同步"),
                    ("notifyNew", "新短信桌面通知"),
                ] {
                    let mut value = settings
                        .get(key)
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    if ui.checkbox(&mut value, tr(label)).changed() {
                        *action = Some(UiAction::SetSettingBool(key, value));
                    }
                }

                ui.add_space(12.0);
                ui.heading(tr("定时同步"));
                ui.horizontal_wrapped(|ui| {
                    let current = settings
                        .get("syncIntervalMin")
                        .and_then(Value::as_f64)
                        .unwrap_or(15.0);
                    for value in [
                        0.0_f64,
                        5.0 / 60.0,
                        10.0 / 60.0,
                        30.0 / 60.0,
                        1.0,
                        5.0,
                        15.0,
                        30.0,
                        60.0,
                    ] {
                        let label = if value <= 0.0 {
                            tr("关闭定时同步")
                        } else if value < 1.0 {
                            let n = (value * 60.0).round() as i64;
                            let n = n.to_string();
                            i18n::t("每 {n} 秒自动同步", &[("n", &n)])
                        } else {
                            let n = value.round() as i64;
                            let n = n.to_string();
                            i18n::t("每 {n} 分钟自动同步", &[("n", &n)])
                        };
                        if ui.selectable_label((current - value).abs() < 1e-6, label).clicked() {
                            *action = Some(UiAction::SetSettingNumber("syncIntervalMin", value));
                        }
                    }
                });

                ui.add_space(8.0);
                ui.label(tr("每次同步回溯"));
                ui.horizontal(|ui| {
                    let current = settings
                        .get("pullDays")
                        .and_then(Value::as_f64)
                        .unwrap_or(30.0);
                    for day in [1.0, 3.0, 7.0, 30.0] {
                        let label = i18n::t(
                            match day as i64 {
                                1 => "1 天",
                                3 => "3 天",
                                7 => "7 天",
                                _ => "30 天",
                            },
                            &[],
                        );
                        if ui.selectable_label((current - day).abs() < 1e-6, label).clicked() {
                            *action = Some(UiAction::SetSettingNumber("pullDays", day));
                        }
                    }
                });
                ui.label(tr("从手机读取最近多少天的短信（手机端上限 30 天）"));

                ui.add_space(8.0);
                ui.label(tr("本地保留"));
                ui.horizontal(|ui| {
                    let current = settings
                        .get("keepDays")
                        .and_then(Value::as_f64)
                        .unwrap_or(0.0);
                    for (day, label) in [
                        (0.0, tl("永久", "Forever", "無期限")),
                        (30.0, i18n::t("30 天", &[])),
                        (90.0, i18n::t("90 天", &[])),
                        (365.0, tl("365 天", "365 days", "365日")),
                    ] {
                        if ui
                            .selectable_label((current - day).abs() < 1e-6, label)
                            .clicked()
                        {
                            *action = Some(UiAction::SetSettingNumber("keepDays", day));
                        }
                    }
                });

                ui.add_space(16.0);
                ui.separator();
                let n = total.to_string();
                ui.label(i18n::t(
                    "本地消息 {n} 条 · 数据目录 {dir}",
                    &[("n", &n), ("dir", &data_dir)],
                ));
                ui.horizontal(|ui| {
                    if ui.button(tr("数据目录")).clicked() {
                        *action = Some(UiAction::OpenDataDir);
                    }
                    if ui
                        .button(tl("查看配置文件", "View config file", "設定ファイルを表示"))
                        .clicked()
                    {
                        *action = Some(UiAction::RevealConfig);
                    }
                    if ui.button(tr("导出 CSV")).clicked() {
                        *action = Some(UiAction::ExportCsv);
                    }
                    if ui.button(tr("清空本地缓存")).clicked() {
                        *action = Some(UiAction::ClearMessages);
                    }
                });
                if confirm_clear {
                    ui.horizontal(|ui| {
                        ui.label(tl(
                            "确定要清空本地缓存吗？",
                            "Clear the local cache?",
                            "ローカルキャッシュを消去しますか？",
                        ));
                        if ui.button(tr("确认")).clicked() {
                            *action = Some(UiAction::ConfirmClear);
                        }
                        if ui.button(tr("取消")).clicked() {
                            *action = Some(UiAction::Reload);
                        }
                    });
                }
            });
        });
    }

    fn devices_page(&mut self, ui: &mut egui::Ui, action: &mut Option<UiAction>) {
        self.subpage_bar(ui, &tr("设备"), action);
        let phones = self.snapshot["phones"].clone();
        let rename_id = self.rename_id.clone();
        let confirm_delete = self.confirm_delete.clone();
        let mut rename_text = self.rename_text.clone();
        let mut manual_add = false;

        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.heading(tr("设备"));
                    if ui.button(tr("配对手机")).clicked() {
                        manual_add = true;
                    }
                });
                let list = phones.as_array().cloned().unwrap_or_default();
                if list.is_empty() {
                    ui.label(tl("还没有配对手机", "No phone paired yet", "まだ携帯電話がペアリングされていません"));
                }
                for phone in &list {
                    let id = phone["id"].as_str().unwrap_or("").to_string();
                    let name = phone["name"].as_str().unwrap_or("").to_string();
                    let url = phone["url"].as_str().unwrap_or("").to_string();
                    ui.group(|ui| {
                        if rename_id.as_deref() == Some(id.as_str()) {
                            ui.horizontal(|ui| {
                                ui.text_edit_singleline(&mut rename_text);
                                if ui.button(tl("保存", "Save", "保存")).clicked() {
                                    *action = Some(UiAction::RenameCommit);
                                }
                                if ui.button(tr("取消")).clicked() {
                                    *action = Some(UiAction::RenameCancel);
                                }
                            });
                        } else {
                            ui.label(RichText::new(&name).strong().size(16.0));
                        }
                        ui.label(&url);
                        if let Some(error) = phone["lastError"].as_str() {
                            if !error.is_empty() {
                                ui.colored_label(Color32::from_rgb(220, 80, 80), error);
                            }
                        }
                        ui.horizontal(|ui| {
                            if ui.button(tr("立即同步")).clicked() {
                                *action = Some(UiAction::SyncPhone(id.clone()));
                            }
                            if ui.button(tr("重命名")).clicked() {
                                *action = Some(UiAction::RenameStart(id.clone()));
                            }
                            if ui.button(tr("测试连接")).clicked() {
                                *action = Some(UiAction::HealthCheck(id.clone()));
                            }
                            if ui.button(tr("重新配对")).clicked() {
                                *action = Some(UiAction::StartRepair(id.clone()));
                            }
                            if ui.button(tr("删除这台手机")).clicked() {
                                *action = Some(UiAction::DeletePhone(id.clone()));
                            }
                        });
                        if confirm_delete.as_deref() == Some(id.as_str()) {
                            ui.horizontal(|ui| {
                                ui.label(tl(
                                    "确认删除这台手机？",
                                    "Remove this phone?",
                                    "この携帯電話を削除しますか？",
                                ));
                                if ui.button(tr("确认")).clicked() {
                                    *action = Some(UiAction::ConfirmDelete);
                                }
                                if ui.button(tr("取消")).clicked() {
                                    *action = Some(UiAction::CancelDelete);
                                }
                            });
                        }
                    });
                }
            });
        });
        self.rename_text = rename_text;
        if manual_add {
            self.reset_add();
            self.page = Page::AddPhone;
        }
    }

    fn add_phone_page(&mut self, ui: &mut egui::Ui, action: &mut Option<UiAction>) {
        let repairing = self.add.repairing.is_some();
        let title = if repairing { tr("重新配对") } else { tr("配对手机") };
        self.subpage_bar(ui, &title, action);
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                if !repairing {
                    ui.horizontal(|ui| {
                        if ui
                            .selectable_label(self.add.tab == AddTab::Code, tr("配对码"))
                            .clicked()
                        {
                            *action = Some(UiAction::SetAddTab(AddTab::Code));
                        }
                        if ui
                            .selectable_label(self.add.tab == AddTab::Import, tr("已有凭据"))
                            .clicked()
                        {
                            *action = Some(UiAction::SetAddTab(AddTab::Import));
                        }
                    });
                }
                ui.horizontal(|ui| {
                    ui.label(tl("名称", "Name", "名前"));
                    ui.add(egui::TextEdit::singleline(&mut self.add.name).desired_width(320.0));
                });
                ui.horizontal(|ui| {
                    ui.label(tl("地址", "Address", "アドレス"));
                    ui.add(egui::TextEdit::singleline(&mut self.add.url).desired_width(420.0));
                });
                match self.add.tab {
                    AddTab::Code => {
                        ui.label(tr("6 位配对码（5 分钟内有效）"));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.add.code).desired_width(180.0),
                        );
                    }
                    AddTab::Import => {
                        ui.horizontal(|ui| {
                            ui.label("client_id");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.add.client_id)
                                    .desired_width(320.0),
                            );
                        });
                        ui.horizontal(|ui| {
                            ui.label("token");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.add.token)
                                    .desired_width(420.0),
                            );
                        });
                    }
                }
                ui.horizontal(|ui| {
                    if ui.button(tr("测试连接")).clicked() {
                        *action = Some(UiAction::ProbeAddPhone);
                    }
                    let submit = if repairing {
                        tr("配对并同步")
                    } else if self.add.tab == AddTab::Code {
                        tr("配对并同步")
                    } else {
                        tr("导入并同步")
                    };
                    if ui.button(submit).clicked() {
                        *action = Some(UiAction::SubmitAddPhone);
                    }
                });
                if let Some((ok, hint)) = &self.add.hint {
                    let color = if *ok {
                        Color32::from_rgb(48, 160, 90)
                    } else {
                        Color32::from_rgb(220, 80, 80)
                    };
                    ui.colored_label(color, hint);
                }
            });
        });
    }

    fn about_page(&mut self, ui: &mut egui::Ui, action: &mut Option<UiAction>) {
        self.subpage_bar(ui, &tr("关于"), action);
        let version = self
            .snapshot
            .pointer("/app/version")
            .and_then(Value::as_str)
            .unwrap_or(env!("CARGO_PKG_VERSION"))
            .to_string();
        let update = self.snapshot["app"]["update"].clone();
        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading(WINDOW_TITLE);
            ui.label(format!("v{version}"));
            ui.add_space(12.0);
            ui.label(tl(
                "Windows SMS Bridge 是 Android SMS Bridge 的原生 Windows 客户端。",
                "Windows SMS Bridge is the native Windows client for Android SMS Bridge.",
                "Windows SMS Bridge は Android SMS Bridge のネイティブ Windows クライアントです。",
            ));
            ui.label(tl(
                "短信在本机处理，数据目录位于 %APPDATA%\\Windows SMS Bridge。",
                "Messages are processed locally. The data folder is %APPDATA%\\Windows SMS Bridge.",
                "メッセージはこの PC 上で処理されます。データフォルダーは %APPDATA%\\Windows SMS Bridge です。",
            ));
            ui.add_space(12.0);
            if ui.button(tl("检查更新", "Check for updates", "アップデートを確認")).clicked() {
                *action = Some(UiAction::CheckUpdate);
            }
            if update["available"].as_bool().unwrap_or(false) {
                let v = update["version"].as_str().unwrap_or("");
                ui.label(i18n::t("发现新版本 {v}", &[("v", v)]));
                if let Some(notes) = update["notes"].as_str() {
                    ui.label(notes);
                }
                if ui.button(i18n::t("更新到 {v}", &[("v", v)])).clicked() {
                    *action = Some(UiAction::ApplyUpdate);
                }
            }
            if update["checking"].as_bool().unwrap_or(false) {
                ui.spinner();
                ui.label(tl("正在检查更新…", "Checking for updates…", "アップデートを確認中…"));
            }
        });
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
fn primary_work_area() -> Option<toast::WorkArea> {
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
    result.ok().map(|_| toast::WorkArea {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    })
}

#[cfg(not(windows))]
fn primary_work_area() -> Option<toast::WorkArea> {
    None
}

impl eframe::App for NativeApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.ctx.is_none() {
            self.ctx = Some(ctx.clone());
        }
        if self.start_hidden_pending {
            self.start_hidden_pending = false;
            ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Visible(false));
            ctx.request_repaint();
        }
        if ui.input(|input| input.viewport().close_requested()) {
            let close_to_tray = self.snapshot["settings"]["closeToTray"]
                .as_bool()
                .unwrap_or(true);
            let quitting = self
                .controller
                .state
                .quitting
                .load(std::sync::atomic::Ordering::Relaxed);
            if !quitting && close_to_tray {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.controller.close_from_ui();
            } else if !quitting {
                self.controller.quit();
            }
        }
        self.frames += 1;
        if !self.first_frame_logged {
            self.first_frame_logged = true;
            println!("PROBE first_frame_ms={}", self.started.elapsed().as_millis());
        }
        self.drain_events(&ctx);
        self.drain_tray_events();
        self.tick_toasts();

        let mut action: Option<UiAction> = None;
        if let Some((ok, text)) = self.notice.clone() {
            egui::Panel::bottom("native-notice-bar").show(ui, |ui| {
                ui.horizontal(|ui| {
                    let color = if ok {
                        Color32::from_rgb(48, 160, 90)
                    } else {
                        Color32::from_rgb(220, 80, 80)
                    };
                    ui.colored_label(color, text);
                    if ui.button("×").clicked() {
                        action = Some(UiAction::DismissNotice);
                    }
                });
            });
        }
        match self.page {
            Page::Main => {
                self.header(ui, &mut action);
                self.sidebar(ui, &mut action);
                egui::CentralPanel::default().show(ui, |ui| {
                    self.central(ui, &mut action);
                });
            }
            Page::Settings => self.settings_page(ui, &mut action),
            Page::Devices => self.devices_page(ui, &mut action),
            Page::About => self.about_page(ui, &mut action),
            Page::AddPhone => self.add_phone_page(ui, &mut action),
        }
        if let Some(action) = action {
            self.apply_action(action, &ctx);
        }
        if let Some((id, opened)) = self.toast_viewport(&ctx) {
            let card = self
                .toast_stack
                .cards()
                .into_iter()
                .find(|card| card.id == id);
            self.toast_stack.remove(id);
            self.toast_born.retain(|(existing, _)| *existing != id);
            if opened {
                if let Some(card) = card {
                    self.filter = ViewFilter::default();
                    self.filter.address = Some(card.address.clone());
                    self.filter.phone_id = Some(card.phone_id.clone());
                    self.query_text.clear();
                    self.page = Page::Main;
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
                ctx.set_pixels_per_point(scale as f32);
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
    let started = Instant::now();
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
    let mut store = Store::new(&data_dir);
    let _ = store.prune();
    let lang = i18n::resolve_lang(
        &store.setting_str("lang", "auto"),
        &i18n::system_locale(),
    );
    i18n::set_lang(lang);
    let start_hidden = crate::platform_win::start_hidden_from_args(std::env::args())
        || store.setting_bool("startHidden", false);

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
            .stack_size(64 * 1024)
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
    {
        let startup = controller.clone();
        let _ = std::thread::Builder::new()
            .name("sync-on-start".into())
            .stack_size(64 * 1024)
            .spawn(move || {
                std::thread::sleep(Duration::from_millis(4000));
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
            .stack_size(64 * 1024)
            .spawn(move || {
                std::thread::sleep(Duration::from_millis(2500));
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
            .stack_size(64 * 1024)
            .spawn(move || {
                std::thread::sleep(Duration::from_millis(8000));
                let _ = startup.run_update_check();
                crate::controller::trim_working_set();
            });
    }

    let mut main_viewport = egui::ViewportBuilder::default()
        .with_title(WINDOW_TITLE)
        .with_inner_size([INITIAL_WIDTH, INITIAL_HEIGHT])
        .with_min_inner_size([MIN_WIDTH, MIN_HEIGHT]);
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
    eframe::run_native(
        WINDOW_TITLE,
        options,
        Box::new(move |cc| {
            if let Ok(mut guard) = repaint_for_app.lock() {
                *guard = Some(cc.egui_ctx.clone());
            }
            let mut app = NativeApp::new(
                cc,
                controller,
                rx,
                started,
                toast_queue.clone(),
            );
            app.start_hidden_pending = start_hidden;
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
