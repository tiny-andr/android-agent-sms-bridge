#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! M0 selection probe for the native Windows client.
//!
//! This is a deliberately small, read-only window: synthetic data only, no
//! access to a phone, no pairing token, no real message store. It measures
//! whether egui/eframe with the glow renderer can stay under the M0 budget
//! with a 20,000-row virtual list, a Chinese text field and a tray icon.

use eframe::egui::{self, Color32};
use std::sync::Arc;
use std::time::Instant;

const MESSAGE_COUNT: usize = 20_000;
const SENDERS: [&str; 9] = [
    "10086", "张三", "李四", "95588", "1069 0001", "+86 138 0013 8000",
    "银行通知", "外卖", "快递",
];

#[derive(Copy, Clone, PartialEq, Eq)]
enum DemoTheme {
    Dark,
    Light,
    Paper,
}

impl DemoTheme {
    fn label(self) -> &'static str {
        match self {
            Self::Dark => "暗色",
            Self::Light => "亮色",
            Self::Paper => "纸质",
        }
    }

    fn visuals(self) -> egui::Visuals {
        match self {
            Self::Dark => egui::Visuals::dark(),
            Self::Light => egui::Visuals::light(),
            Self::Paper => {
                let mut visuals = egui::Visuals::light();
                visuals.panel_fill = Color32::from_rgb(243, 236, 219);
                visuals.faint_bg_color = Color32::from_rgb(235, 226, 205);
                visuals
            }
        }
    }
}

struct ProbeMessage {
    sender: u8,
    number: u32,
    unread: bool,
}

fn probe_body(number: u32) -> String {
    format!(
        "这是一条用于虚拟列表验证的合成短信，编号 {number:05}。中文渲染与滚动必须正常，且不接触任何真实短信。"
    )
}

fn probe_time(number: u32) -> String {
    format!("2026-12-16 {:02}:{:02}", (number / 60) % 24, number % 60)
}

struct ProbeApp {
    messages: Vec<ProbeMessage>,
    visible: Vec<usize>,
    query: String,
    theme: DemoTheme,
    frames: u64,
    started: Instant,
    first_frame_logged: bool,
    font_status: String,
    #[allow(dead_code)] // Kept alive so the tray icon stays registered.
    tray: Option<tray_icon::TrayIcon>,
    tray_status: String,
    scroll_offset: f32,
    auto_demo: bool,
    auto_stage: u8,
}

impl ProbeApp {
    fn new(cc: &eframe::CreationContext<'_>, started: Instant) -> Self {
        let font_status = if std::env::var_os("PROBE_SKIP_CJK_FONT").is_some() {
            "字体: 已跳过 (诊断)".to_owned()
        } else {
            match install_cjk_font(&cc.egui_ctx) {
                Ok(path) => format!("字体: {path}"),
                Err(error) => format!("字体加载失败: {error}"),
            }
        };
        if let Some(size) = std::env::var("PROBE_FONT_SIZE")
            .ok()
            .and_then(|value| value.parse::<f32>().ok())
        {
            cc.egui_ctx.all_styles_mut(|style| {
                for (_, font_id) in &mut style.text_styles {
                    font_id.size = size;
                }
            });
        }
        if let Some(scale) = std::env::var("PROBE_SCALE")
            .ok()
            .and_then(|value| value.parse::<f32>().ok())
        {
            cc.egui_ctx.set_pixels_per_point(scale);
        }

        let message_count = std::env::var("PROBE_MESSAGE_COUNT")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(MESSAGE_COUNT);

        let messages: Vec<ProbeMessage> = (0..message_count)
            .map(|i| ProbeMessage {
                sender: (i % SENDERS.len()) as u8,
                number: i as u32,
                unread: i % 7 == 0,
            })
            .collect();
        let visible = (0..message_count).collect();

        let (tray, tray_status) = if std::env::var_os("PROBE_SKIP_TRAY").is_some() {
            (None, "托盘: 已跳过 (诊断)".to_owned())
        } else {
            create_tray_icon()
        };
        println!(
            "PROBE pid={} messages={message_count} struct_size={} tray={tray_status}",
            std::process::id(),
            std::mem::size_of::<ProbeMessage>()
        );

        Self {
            messages,
            visible,
            query: String::new(),
            theme: DemoTheme::Dark,
            frames: 0,
            started,
            first_frame_logged: false,
            font_status,
            tray,
            tray_status,
            scroll_offset: 0.0,
            auto_demo: std::env::var_os("PROBE_AUTO_DEMO").is_some(),
            auto_stage: 0,
        }
    }

    fn rebuild_visible(&mut self) {
        let needle = self.query.trim();
        self.visible.clear();
        if needle.is_empty() {
            self.visible.extend(0..self.messages.len());
        } else {
            for (index, message) in self.messages.iter().enumerate() {
                if SENDERS[message.sender as usize].contains(needle)
                    || probe_body(message.number).contains(needle)
                {
                    self.visible.push(index);
                }
            }
        }
    }
}

impl eframe::App for ProbeApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.frames += 1;

        if !self.first_frame_logged {
            self.first_frame_logged = true;
            println!("PROBE first_frame_ms={}", self.started.elapsed().as_millis());
        }
        if self.auto_demo {
            let elapsed = self.started.elapsed().as_millis();
            if self.auto_stage == 0 && elapsed > 1_500 {
                self.auto_stage = 1;
                self.theme = DemoTheme::Light;
                ctx.set_visuals(self.theme.visuals());
                self.query = "00001".to_owned();
                self.rebuild_visible();
            } else if self.auto_stage == 1 && elapsed > 30_000 {
                self.auto_stage = 2;
                self.query.clear();
                self.rebuild_visible();
                self.scroll_offset = 8_000.0;
            }
            if self.auto_stage < 2 {
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
            }
        }

        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Windows SMS Bridge · 原生 M0 探针");
                ui.separator();
                let mut theme_changed = false;
                for theme in [DemoTheme::Dark, DemoTheme::Light, DemoTheme::Paper] {
                    if ui.selectable_label(self.theme == theme, theme.label()).clicked() {
                        self.theme = theme;
                        theme_changed = true;
                    }
                }
                if theme_changed {
                    ctx.set_visuals(self.theme.visuals());
                }
            });

            ui.horizontal(|ui| {
                ui.label("搜索 / 中文输入：");
                let changed = ui
                    .add(
                        egui::TextEdit::singleline(&mut self.query)
                            .hint_text("在这里输入中文，测试输入法和渲染")
                            .desired_width(380.0),
                    )
                    .changed();
                if changed {
                    self.rebuild_visible();
                }
                if ui.button("清空").clicked() {
                    self.query.clear();
                    self.rebuild_visible();
                }
            });

            ui.horizontal(|ui| {
                ui.label(format!(
                    "显示 {} / {} 条 · DPI {:.2} · 帧 {} · {} · {}",
                    self.visible.len(),
                    self.messages.len(),
                    ctx.pixels_per_point(),
                    self.frames,
                    self.font_status,
                    self.tray_status
                ));
            });
            ui.separator();

            let row_height = 44.0;
            let mut scroll = egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .max_height(ui.available_height());
            if self.scroll_offset > 0.0 {
                scroll = scroll.vertical_scroll_offset(self.scroll_offset);
            }
            scroll.show_rows(ui, row_height, self.visible.len(), |ui, range| {
                for position in range {
                    let message = &self.messages[self.visible[position]];
                    let address = SENDERS[message.sender as usize];
                    let body = probe_body(message.number);
                    let time = probe_time(message.number);
                    let marker = if message.unread { "● " } else { "" };
                    let row = format!("{marker}{address}   {body}   {time}");
                    ui.add_sized(
                        [ui.available_width(), row_height],
                        egui::Label::new(row)
                            .truncate()
                            .sense(egui::Sense::click()),
                    );
                }
            });
        });
    }
}

fn install_cjk_font(ctx: &egui::Context) -> Result<String, String> {
    let candidates = [
        concat!(env!("CARGO_MANIFEST_DIR"), "/assets/probe-cjk-subset.ttf"),
        "C:\\Windows\\Fonts\\msyh.ttc",
        "C:\\Windows\\Fonts\\simsun.ttc",
    ];
    let path = candidates
        .iter()
        .find(|path| std::path::Path::new(path).is_file())
        .ok_or_else(|| "找不到系统 CJK 字体".to_owned())?;
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    let mut fonts = egui::FontDefinitions::default();
    fonts
        .font_data
        .insert("cjk".to_owned(), Arc::new(egui::FontData::from_owned(bytes)));
    fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default()
        .push("cjk".to_owned());
    fonts
        .families
        .entry(egui::FontFamily::Monospace)
        .or_default()
        .push("cjk".to_owned());
    ctx.set_fonts(fonts);
    Ok((*path).to_owned())
}

fn create_tray_icon() -> (Option<tray_icon::TrayIcon>, String) {
    let icon_path = concat!(env!("CARGO_MANIFEST_DIR"), "/../windows-rust/assets/tray.ico");
    let icon = match tray_icon::Icon::from_path(icon_path, Some((32, 32))) {
        Ok(icon) => icon,
        Err(error) => return (None, format!("托盘图标失败: {error}")),
    };
    match tray_icon::TrayIconBuilder::new()
        .with_tooltip("Windows SMS Bridge · 原生 M0 探针")
        .with_icon(icon)
        .build()
    {
        Ok(tray) => (Some(tray), "托盘已创建".to_owned()),
        Err(error) => (None, format!("托盘创建失败: {error}")),
    }
}

fn main() {
    let started = Instant::now();
    let window_size = std::env::var("PROBE_SIZE")
        .ok()
        .and_then(|value| {
            let (width, height) = value.split_once('x')?;
            Some([width.parse().ok()?, height.parse().ok()?])
        })
        .unwrap_or([1000.0, 640.0]);
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        viewport: egui::ViewportBuilder::default()
            .with_title("Windows SMS Bridge · 原生 M0 探针")
            .with_inner_size(window_size)
            .with_min_inner_size([900.0, 600.0]),
        system_font_fallback: false,
        ..Default::default()
    };
    let result = eframe::run_native(
        "Windows SMS Bridge · 原生 M0 探针",
        options,
        Box::new(move |cc| Ok(Box::new(ProbeApp::new(cc, started)))),
    );
    if let Err(error) = result {
        eprintln!("eframe failed: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_body_keeps_the_five_digit_number() {
        let body = probe_body(42);
        assert!(body.contains("00042"));
        assert!(body.contains("中文渲染"));
    }

    #[test]
    fn probe_time_wraps_the_day() {
        assert_eq!(probe_time(0), "2026-12-16 00:00");
        assert_eq!(probe_time(61), "2026-12-16 01:01");
    }

    #[test]
    fn theme_labels_are_stable() {
        assert_eq!(DemoTheme::Dark.label(), "暗色");
        assert_eq!(DemoTheme::Light.label(), "亮色");
        assert_eq!(DemoTheme::Paper.label(), "纸质");
    }
}
