//! Small, allocation-light visual primitives for the native shell.
//!
//! Everything here is painted with egui's own shape/text primitives: no
//! images, fonts, shaders, blur layers or background timers. Palette values
//! follow the shared "glass" colours of the Electron UI, flattened into
//! opaque WinUI-like surfaces so the idle footprint stays unchanged.

use eframe::egui::{
    self, Align, Color32, FontFamily, FontId, Pos2, Rect, Response, RichText, Sense,
    Stroke, StrokeKind, Ui, Vec2,
};
use eframe::egui::text::{LayoutJob, TextWrapping};

use super::ThemeChoice;

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub bg: Color32,
    pub sidebar: Color32,
    pub topbar: Color32,
    pub surface: Color32,
    pub surface_alt: Color32,
    pub surface_hover: Color32,
    pub surface_active: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_text: Color32,
    pub accent_soft: Color32,
    pub ok: Color32,
    pub ok_soft: Color32,
    pub warn: Color32,
    pub danger: Color32,
    pub danger_soft: Color32,
    pub input_bg: Color32,
    pub input_border: Color32,
    pub bubble_in: Color32,
    pub bubble_out: Color32,
    pub bubble_out_text: Color32,
    pub bubble_out_muted: Color32,
    pub shadowless_overlay: Color32,
}

pub fn alpha(color: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), a)
}

pub fn palette(theme: ThemeChoice) -> Palette {
    match theme {
        ThemeChoice::Dark => Palette {
            bg: Color32::from_rgb(6, 6, 10),
            sidebar: Color32::from_rgb(11, 12, 20),
            topbar: Color32::from_rgb(9, 10, 17),
            surface: Color32::from_rgb(17, 19, 31),
            surface_alt: Color32::from_rgb(23, 26, 42),
            surface_hover: Color32::from_rgb(30, 34, 54),
            surface_active: Color32::from_rgb(38, 43, 70),
            border: Color32::from_rgb(34, 37, 56),
            border_strong: Color32::from_rgb(62, 67, 96),
            text: Color32::from_rgb(244, 245, 252),
            muted: Color32::from_rgb(163, 170, 198),
            faint: Color32::from_rgb(108, 116, 148),
            accent: Color32::from_rgb(125, 140, 255),
            accent_hover: Color32::from_rgb(149, 162, 255),
            accent_text: Color32::from_rgb(10, 12, 26),
            accent_soft: Color32::from_rgba_unmultiplied(125, 140, 255, 36),
            ok: Color32::from_rgb(94, 227, 168),
            ok_soft: Color32::from_rgba_unmultiplied(75, 220, 155, 26),
            warn: Color32::from_rgb(255, 193, 115),
            danger: Color32::from_rgb(255, 126, 150),
            danger_soft: Color32::from_rgba_unmultiplied(255, 126, 150, 28),
            input_bg: Color32::from_rgb(13, 15, 26),
            input_border: Color32::from_rgb(45, 49, 74),
            bubble_in: Color32::from_rgb(24, 27, 44),
            bubble_out: Color32::from_rgb(88, 101, 222),
            bubble_out_text: Color32::from_rgb(248, 249, 255),
            bubble_out_muted: Color32::from_rgba_unmultiplied(248, 249, 255, 205),
            shadowless_overlay: Color32::from_rgb(26, 29, 48),
        },
        ThemeChoice::Light => Palette {
            bg: Color32::from_rgb(241, 243, 248),
            sidebar: Color32::from_rgb(231, 234, 241),
            topbar: Color32::from_rgb(231, 234, 241),
            surface: Color32::from_rgb(251, 252, 254),
            surface_alt: Color32::from_rgb(239, 242, 248),
            surface_hover: Color32::from_rgb(226, 231, 241),
            surface_active: Color32::from_rgb(213, 221, 239),
            border: Color32::from_rgb(214, 220, 232),
            border_strong: Color32::from_rgb(181, 190, 208),
            text: Color32::from_rgb(23, 26, 36),
            muted: Color32::from_rgb(86, 96, 116),
            faint: Color32::from_rgb(123, 132, 152),
            accent: Color32::from_rgb(64, 92, 238),
            accent_hover: Color32::from_rgb(48, 76, 222),
            accent_text: Color32::from_rgb(255, 255, 255),
            accent_soft: Color32::from_rgba_unmultiplied(79, 107, 255, 24),
            ok: Color32::from_rgb(20, 142, 94),
            ok_soft: Color32::from_rgba_unmultiplied(20, 142, 94, 20),
            warn: Color32::from_rgb(172, 108, 24),
            danger: Color32::from_rgb(200, 58, 84),
            danger_soft: Color32::from_rgba_unmultiplied(200, 58, 84, 20),
            input_bg: Color32::from_rgb(255, 255, 255),
            input_border: Color32::from_rgb(194, 202, 219),
            bubble_in: Color32::from_rgb(255, 255, 255),
            bubble_out: Color32::from_rgb(64, 92, 238),
            bubble_out_text: Color32::from_rgb(255, 255, 255),
            bubble_out_muted: Color32::from_rgba_unmultiplied(255, 255, 255, 208),
            shadowless_overlay: Color32::from_rgb(250, 251, 254),
        },
        ThemeChoice::Paper => Palette {
            bg: Color32::from_rgb(233, 226, 211),
            sidebar: Color32::from_rgb(222, 213, 195),
            topbar: Color32::from_rgb(222, 213, 195),
            surface: Color32::from_rgb(243, 238, 227),
            surface_alt: Color32::from_rgb(230, 222, 205),
            surface_hover: Color32::from_rgb(219, 208, 186),
            surface_active: Color32::from_rgb(207, 195, 170),
            border: Color32::from_rgb(204, 194, 173),
            border_strong: Color32::from_rgb(166, 153, 130),
            text: Color32::from_rgb(31, 26, 20),
            muted: Color32::from_rgb(92, 81, 66),
            faint: Color32::from_rgb(128, 115, 96),
            accent: Color32::from_rgb(83, 100, 236),
            accent_hover: Color32::from_rgb(68, 85, 220),
            accent_text: Color32::from_rgb(255, 255, 255),
            accent_soft: Color32::from_rgba_unmultiplied(95, 111, 245, 26),
            ok: Color32::from_rgb(26, 126, 88),
            ok_soft: Color32::from_rgba_unmultiplied(26, 126, 88, 20),
            warn: Color32::from_rgb(152, 98, 22),
            danger: Color32::from_rgb(186, 54, 77),
            danger_soft: Color32::from_rgba_unmultiplied(186, 54, 77, 20),
            input_bg: Color32::from_rgb(248, 244, 236),
            input_border: Color32::from_rgb(196, 184, 162),
            bubble_in: Color32::from_rgb(250, 246, 239),
            bubble_out: Color32::from_rgb(83, 100, 236),
            bubble_out_text: Color32::from_rgb(255, 255, 255),
            bubble_out_muted: Color32::from_rgba_unmultiplied(255, 255, 255, 208),
            shadowless_overlay: Color32::from_rgb(244, 239, 229),
        },
    }
}

/// Compact (< 840 logical points wide) shells collapse the sidebar into an
/// icon rail and move appearance controls into the popover.
pub const COMPACT_BELOW: f32 = 840.0;
pub const SIDEBAR_WIDTH: f32 = 236.0;
pub const SIDEBAR_COMPACT_WIDTH: f32 = 64.0;

pub fn compact_shell(available_width: f32) -> bool {
    available_width < COMPACT_BELOW
}

pub fn sidebar_width(compact: bool) -> f32 {
    if compact {
        SIDEBAR_COMPACT_WIDTH
    } else {
        SIDEBAR_WIDTH
    }
}

pub fn font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn text_width(ui: &Ui, text: &str, size: f32) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_owned(), font(size), Color32::PLACEHOLDER)
        .size()
        .x
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Search,
    Close,
    Refresh,
    Sync,
    Plus,
    Minus,
    Palette,
    Settings,
    Devices,
    Phone,
    Info,
    Message,
    Inbox,
    Sent,
    Unread,
    Sim,
    Check,
    Warn,
    Back,
    Globe,
    Bell,
    Clock,
    Storage,
}

struct Pen {
    painter: egui::Painter,
    rect: Rect,
    color: Color32,
    width: f32,
}

impl Pen {
    fn p(&self, x: f32, y: f32) -> Pos2 {
        Pos2::new(
            self.rect.left() + x * self.rect.width(),
            self.rect.top() + y * self.rect.height(),
        )
    }

    fn line(&self, pts: &[(f32, f32)]) {
        let points: Vec<Pos2> = pts.iter().map(|&(x, y)| self.p(x, y)).collect();
        if points.len() >= 2 {
            self.painter
                .add(egui::Shape::line(points, Stroke::new(self.width, self.color)));
        }
    }

    fn circle(&self, x: f32, y: f32, r: f32, fill: bool) {
        let c = self.p(x, y);
        let radius = r * self.rect.width().min(self.rect.height());
        if fill {
            self.painter.circle_filled(c, radius, self.color);
        } else {
            self.painter
                .circle_stroke(c, radius, Stroke::new(self.width, self.color));
        }
    }

    fn round_rect(&self, x0: f32, y0: f32, x1: f32, y1: f32, radius: f32, fill: bool) {
        let rect = Rect::from_min_max(self.p(x0, y0), self.p(x1, y1));
        let r = radius * self.rect.width().min(self.rect.height());
        if fill {
            self.painter.rect_filled(rect, r, self.color);
        } else {
            self.painter
                .rect_stroke(rect, r, Stroke::new(self.width, self.color), StrokeKind::Middle);
        }
    }

    fn arc(&self, cx: f32, cy: f32, r: f32, start: f32, end: f32) {
        let steps = 16;
        let mut pts = Vec::with_capacity(steps + 1);
        for i in 0..=steps {
            let a = start + (end - start) * i as f32 / steps as f32;
            pts.push((cx + r * a.cos(), cy + r * a.sin()));
        }
        if let (Some(&last), Some(&before)) = (pts.last(), pts.get(pts.len().saturating_sub(2))) {
            self.line(&pts);
            let dx = last.0 - before.0;
            let dy = last.1 - before.1;
            let base = (-dy).atan2(dx);
            let h = 0.13;
            let a1 = base + 0.55;
            let a2 = base - 0.55;
            self.line(&[
                (last.0 + h * a1.cos(), last.1 + h * a1.sin()),
                last,
                (last.0 + h * a2.cos(), last.1 + h * a2.sin()),
            ]);
        }
    }
}

pub fn paint_icon(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32, stroke: f32) {
    let unit = rect.width().min(rect.height());
    let pen = Pen {
        painter: painter.clone(),
        rect,
        color,
        width: (stroke.max(1.2) * (unit / 18.0)).clamp(1.2, 2.2),
    };
    match icon {
        Icon::Search => {
            pen.circle(0.43, 0.43, 0.26, false);
            pen.line(&[(0.62, 0.62), (0.86, 0.86)]);
        }
        Icon::Close => {
            pen.line(&[(0.24, 0.24), (0.76, 0.76)]);
            pen.line(&[(0.76, 0.24), (0.24, 0.76)]);
        }
        Icon::Plus => {
            pen.line(&[(0.5, 0.2), (0.5, 0.8)]);
            pen.line(&[(0.2, 0.5), (0.8, 0.5)]);
        }
        Icon::Minus => pen.line(&[(0.2, 0.5), (0.8, 0.5)]),
        Icon::Refresh => {
            pen.arc(0.5, 0.5, 0.32, -1.15, 4.6);
        }
        Icon::Sync => {
            pen.arc(0.5, 0.5, 0.32, 3.65, 5.6);
            pen.arc(0.5, 0.5, 0.32, 0.55, 2.55);
        }
        Icon::Palette => {
            pen.circle(0.5, 0.5, 0.15, false);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let (s, c) = a.sin_cos();
                pen.line(&[(0.5 + 0.24 * c, 0.5 + 0.24 * s), (0.5 + 0.36 * c, 0.5 + 0.36 * s)]);
            }
        }
        Icon::Settings => {
            pen.circle(0.5, 0.5, 0.14, false);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let (s, c) = a.sin_cos();
                pen.line(&[(0.5 + 0.25 * c, 0.5 + 0.25 * s), (0.5 + 0.36 * c, 0.5 + 0.36 * s)]);
            }
        }
        Icon::Devices => {
            pen.round_rect(0.12, 0.22, 0.7, 0.68, 0.08, false);
            pen.round_rect(0.58, 0.36, 0.88, 0.86, 0.08, false);
            pen.line(&[(0.68, 0.76), (0.78, 0.76)]);
            pen.line(&[(0.3, 0.78), (0.52, 0.78)]);
        }
        Icon::Phone => {
            pen.round_rect(0.29, 0.1, 0.71, 0.9, 0.06, false);
            pen.line(&[(0.44, 0.78), (0.56, 0.78)]);
        }
        Icon::Info => {
            pen.circle(0.5, 0.5, 0.36, false);
            pen.line(&[(0.5, 0.45), (0.5, 0.69)]);
            pen.circle(0.5, 0.32, 0.05, true);
        }
        Icon::Message => {
            pen.round_rect(0.12, 0.2, 0.88, 0.72, 0.12, false);
            pen.line(&[(0.3, 0.72), (0.22, 0.86), (0.48, 0.72)]);
        }
        Icon::Inbox => {
            pen.line(&[(0.14, 0.56), (0.14, 0.8), (0.86, 0.8), (0.86, 0.56)]);
            pen.line(&[(0.14, 0.56), (0.32, 0.56), (0.38, 0.68), (0.62, 0.68), (0.68, 0.56), (0.86, 0.56)]);
        }
        Icon::Sent => {
            pen.line(&[(0.12, 0.48), (0.86, 0.16), (0.62, 0.84), (0.46, 0.58), (0.12, 0.48)]);
            pen.line(&[(0.46, 0.58), (0.86, 0.16)]);
        }
        Icon::Unread => {
            pen.circle(0.5, 0.5, 0.34, false);
            pen.circle(0.5, 0.5, 0.11, true);
        }
        Icon::Sim => {
            pen.round_rect(0.25, 0.1, 0.75, 0.9, 0.08, false);
            pen.line(&[(0.36, 0.1), (0.43, 0.28), (0.57, 0.28), (0.64, 0.1)]);
            pen.line(&[(0.38, 0.62), (0.62, 0.62)]);
            pen.line(&[(0.38, 0.74), (0.52, 0.74)]);
        }
        Icon::Check => pen.line(&[(0.18, 0.52), (0.42, 0.76), (0.84, 0.26)]),
        Icon::Warn => {
            pen.line(&[(0.5, 0.13), (0.9, 0.82), (0.1, 0.82), (0.5, 0.13)]);
            pen.line(&[(0.5, 0.36), (0.5, 0.59)]);
            pen.circle(0.5, 0.7, 0.045, true);
        }
        Icon::Back => {
            pen.line(&[(0.82, 0.5), (0.2, 0.5)]);
            pen.line(&[(0.42, 0.28), (0.2, 0.5), (0.42, 0.72)]);
        }
        Icon::Globe => {
            pen.circle(0.5, 0.5, 0.35, false);
            pen.line(&[(0.5, 0.15), (0.36, 0.5), (0.5, 0.85), (0.64, 0.5), (0.5, 0.15)]);
            pen.line(&[(0.16, 0.5), (0.84, 0.5)]);
            pen.line(&[(0.22, 0.32), (0.78, 0.32)]);
            pen.line(&[(0.22, 0.68), (0.78, 0.68)]);
        }
        Icon::Bell => {
            pen.line(&[(0.22, 0.68), (0.3, 0.55), (0.3, 0.4), (0.4, 0.26), (0.5, 0.22), (0.6, 0.26), (0.7, 0.4), (0.7, 0.55), (0.78, 0.68), (0.22, 0.68)]);
            pen.line(&[(0.5, 0.22), (0.5, 0.15)]);
            pen.circle(0.5, 0.78, 0.055, true);
        }
        Icon::Clock => {
            pen.circle(0.5, 0.5, 0.35, false);
            pen.line(&[(0.5, 0.5), (0.5, 0.3)]);
            pen.line(&[(0.5, 0.5), (0.65, 0.59)]);
        }
        Icon::Storage => {
            pen.round_rect(0.16, 0.16, 0.84, 0.4, 0.07, false);
            pen.round_rect(0.16, 0.4, 0.84, 0.62, 0.07, false);
            pen.round_rect(0.16, 0.62, 0.84, 0.84, 0.07, false);
            pen.circle(0.3, 0.28, 0.035, true);
            pen.circle(0.3, 0.51, 0.035, true);
            pen.circle(0.3, 0.73, 0.035, true);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Danger,
    DangerGhost,
}

pub fn icon_button(ui: &mut Ui, p: &Palette, icon: Icon, tooltip: &str, selected: bool) -> Response {
    icon_button_size(ui, p, icon, 32.0, tooltip, selected)
}

pub fn icon_button_size(
    ui: &mut Ui,
    p: &Palette,
    icon: Icon,
    size: f32,
    tooltip: &str,
    selected: bool,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let hovered = response.hovered();
    let fill = if selected {
        if hovered { p.surface_active } else { p.accent_soft }
    } else if hovered {
        p.surface_hover
    } else {
        Color32::TRANSPARENT
    };
    if fill != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, 8.0, fill);
    }
    let color = if selected {
        p.accent
    } else if hovered {
        p.text
    } else {
        p.muted
    };
    let icon_size = (size * 0.55).clamp(15.0, 19.0);
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(icon_size));
    paint_icon(ui.painter(), icon_rect, icon, color, 1.6);
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tooltip)
}

fn button_metrics(ui: &Ui, label: &str, icon: Option<Icon>) -> (f32, f32, f32, f32, f32) {
    let text_w = text_width(ui, label, 13.0);
    let (pad, gap) = (15.0, 7.0);
    let icon_w = if icon.is_some() { 16.0 } else { 0.0 };
    let gap = if icon.is_some() { gap } else { 0.0 };
    let width = (pad * 2.0 + icon_w + gap + text_w).ceil();
    (width, 34.0, pad, icon_w, gap)
}

pub fn button(ui: &mut Ui, p: &Palette, label: &str, kind: ButtonKind) -> Response {
    button_inner(ui, p, label, None, kind)
}

pub fn button_with_icon(
    ui: &mut Ui,
    p: &Palette,
    icon: Icon,
    label: &str,
    kind: ButtonKind,
) -> Response {
    button_inner(ui, p, label, Some(icon), kind)
}

fn button_inner(
    ui: &mut Ui,
    p: &Palette,
    label: &str,
    icon: Option<Icon>,
    kind: ButtonKind,
) -> Response {
    let (width, height, _pad, icon_w, gap) = button_metrics(ui, label, icon);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    let (fill, stroke, text_color) = match kind {
        ButtonKind::Primary => (
            if pressed {
                p.accent.gamma_multiply(0.86)
            } else if hovered {
                p.accent_hover
            } else {
                p.accent
            },
            Stroke::NONE,
            p.accent_text,
        ),
        ButtonKind::Secondary => (
            if hovered { p.surface_hover } else { p.surface },
            Stroke::new(1.0, if hovered { p.border_strong } else { p.border }),
            p.text,
        ),
        ButtonKind::Danger => (
            if hovered { p.danger.gamma_multiply(1.1) } else { p.danger },
            Stroke::NONE,
            if p.danger.r() > 150 && p.danger.g() < 150 {
                Color32::from_rgb(255, 255, 255)
            } else {
                Color32::from_rgb(20, 10, 14)
            },
        ),
        ButtonKind::DangerGhost => (
            if hovered { p.danger_soft } else { Color32::TRANSPARENT },
            if hovered { Stroke::new(1.0, p.danger) } else { Stroke::NONE },
            p.danger,
        ),
    };
    if fill != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, 9.0, fill);
    }
    if stroke.width > 0.0 {
        ui.painter()
            .rect_stroke(rect, 9.0, stroke, StrokeKind::Inside);
    }
    let content_w = icon_w + gap + text_width(ui, label, 13.0);
    let start_x = rect.center().x - content_w * 0.5;
    if let Some(icon) = icon {
        let icon_rect = Rect::from_center_size(
            Pos2::new(start_x + icon_w * 0.5, rect.center().y),
            Vec2::splat(16.0),
        );
        paint_icon(ui.painter(), icon_rect, icon, text_color, 1.7);
    }
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font(13.0), text_color);
    let pos = Pos2::new(
        start_x + icon_w + gap,
        rect.center().y - galley.size().y * 0.5,
    );
    ui.painter().galley(pos, galley, text_color);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Pill used for single-choice controls (theme, language, sync intervals).
pub fn pill(ui: &mut Ui, p: &Palette, label: &str, selected: bool) -> Response {
    pill_inner(ui, p, label, selected, None, 0.0)
}

pub fn pill_width(ui: &Ui, label: &str, swatch: bool) -> f32 {
    let extra = if swatch { 16.0 } else { 0.0 };
    (text_width(ui, label, 12.5) + 24.0 + extra).ceil().max(48.0)
}

/// Pill with a small colour swatch, used for theme selection.
pub fn theme_pill(ui: &mut Ui, p: &Palette, label: &str, selected: bool, swatch: Color32) -> Response {
    pill_inner(ui, p, label, selected, Some(swatch), swatch_border(p, swatch))
}

fn swatch_border(_p: &Palette, swatch: Color32) -> f32 {
    // Border uses the swatch itself, kept separate to make the call-site clear.
    swatch.r() as f32 * 0.0 + 1.0
}

fn pill_inner(
    ui: &mut Ui,
    p: &Palette,
    label: &str,
    selected: bool,
    swatch: Option<Color32>,
    _swatch_stroke: f32,
) -> Response {
    let width = pill_width(ui, label, swatch.is_some());
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 32.0), Sense::click());
    let hovered = response.hovered();
    let fill = if selected {
        p.accent_soft
    } else if hovered {
        p.surface_hover
    } else {
        p.surface_alt
    };
    ui.painter().rect_filled(rect, 16.0, fill);
    if selected {
        ui.painter()
            .rect_stroke(rect, 16.0, Stroke::new(1.0, p.accent), StrokeKind::Inside);
    } else if hovered {
        ui.painter()
            .rect_stroke(rect, 16.0, Stroke::new(1.0, p.border_strong), StrokeKind::Inside);
    }
    let text_color = if selected {
        p.accent
    } else if hovered {
        p.text
    } else {
        p.muted
    };
    let text_w = text_width(ui, label, 12.5);
    let swatch_w = if swatch.is_some() { 16.0 } else { 0.0 };
    let content_w = swatch_w + text_w;
    let start_x = rect.center().x - content_w * 0.5;
    if let Some(color) = swatch {
        let c = Pos2::new(start_x + 4.0, rect.center().y);
        ui.painter().circle_filled(c, 4.0, color);
        if selected {
            ui.painter().circle_stroke(c, 4.0, Stroke::new(1.0, Color32::from_white_alpha(130)));
        }
    }
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font(12.5), text_color);
    let pos = Pos2::new(
        start_x + swatch_w,
        rect.center().y - galley.size().y * 0.5,
    );
    ui.painter().galley(pos, galley, text_color);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// WinUI-style toggle switch. Returns a response whose `clicked()` flips the
/// caller-owned value; painting is driven by the passed value.
pub fn toggle_switch(ui: &mut Ui, p: &Palette, on: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(40.0, 22.0), Sense::click());
    let hovered = response.hovered();
    let track = if on {
        if hovered { p.accent_hover } else { p.accent }
    } else if hovered {
        p.border_strong
    } else {
        p.surface_active
    };
    ui.painter().rect_filled(rect, 11.0, track);
    if !on {
        ui.painter()
            .rect_stroke(rect, 11.0, Stroke::new(1.0, p.border_strong), StrokeKind::Inside);
    }
    let knob_x = if on { rect.right() - 11.0 } else { rect.left() + 11.0 };
    let knob_color = if on { p.accent_text } else { p.muted };
    ui.painter()
        .circle_filled(Pos2::new(knob_x, rect.center().y), 7.0, knob_color);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Rounded card surface. All cards share the same corner radius and border.
pub fn card_frame(p: &Palette, pad: i8) -> egui::Frame {
    egui::Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(14.0)
        .inner_margin(egui::Margin::same(pad))
}

pub fn badge(ui: &mut Ui, p: &Palette, icon: Icon, size: f32, radius: f32) -> Rect {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    ui.painter().rect_filled(rect, radius, p.accent_soft);
    paint_icon(
        ui.painter(),
        Rect::from_center_size(rect.center(), Vec2::splat(size * 0.56)),
        icon,
        p.accent,
        1.7,
    );
    rect
}

/// Section title with a tinted icon badge, vertically centred on one axis.
pub fn section_header(ui: &mut Ui, p: &Palette, icon: Icon, title: &str) {
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.spacing_mut().item_spacing.y = 0.0;
        badge(ui, p, icon, 28.0, 8.0);
        ui.add(egui::Label::new(RichText::new(title).size(15.0).color(p.text)));
    });
}

pub fn divider(ui: &mut Ui, p: &Palette) {
    ui.add_space(4.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, p.border);
    ui.add_space(4.0);
}

pub fn wrapped_label(ui: &mut Ui, _p: &Palette, text: &str, size: f32, color: Color32) -> Response {
    ui.add(
        egui::Label::new(RichText::new(text).size(size).color(color))
            .wrap_mode(egui::TextWrapMode::Wrap),
    )
}

/// One settings row: truncating label on the left, control anchored right.
pub fn labeled_row(
    ui: &mut Ui,
    p: &Palette,
    label: &str,
    control_width: f32,
    height: f32,
    add_control: impl FnOnce(&mut Ui),
) {
    let avail = ui.available_width();
    let label_width = (avail - control_width - 12.0).max(24.0);
    ui.allocate_ui_with_layout(
        Vec2::new(avail, height),
        egui::Layout::left_to_right(Align::Center),
        |ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(label_width, 24.0),
                egui::Layout::left_to_right(Align::Center),
                |ui| {
                    ui.add(
                        egui::Label::new(RichText::new(label).size(13.5).color(p.text))
                            .truncate(),
                    );
                },
            );
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                add_control(ui);
            });
        },
    );
}

/// Custom-painted single-line text field matching the card surfaces.
/// Selection/caret colours come from egui's `Visuals`, which follow the theme.
pub fn text_input(
    ui: &mut Ui,
    p: &Palette,
    value: &mut String,
    width: f32,
    hint: &str,
) -> Response {
    let width = width.max(80.0);
    let frame = egui::Frame::new()
        .fill(p.input_bg)
        .corner_radius(9.0)
        .inner_margin(egui::Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.set_width((width - 20.0).max(40.0));
            ui.add_sized(
                [ui.available_width(), 20.0],
                egui::TextEdit::singleline(value)
                    .frame(egui::Frame::NONE)
                    .hint_text(RichText::new(hint).size(13.0).color(p.faint))
                    .font(font(13.0))
                    .text_color(p.text)
                    .margin(egui::Margin::same(0))
                    .desired_width(f32::INFINITY),
            )
        });
    let focused = frame.inner.has_focus();
    ui.painter().rect_stroke(
        frame.response.rect,
        9.0,
        Stroke::new(
            1.0,
            if focused {
                p.accent
            } else if frame.inner.hovered() {
                p.border_strong
            } else {
                p.input_border
            },
        ),
        StrokeKind::Inside,
    );
    frame.inner
}

/// Full-width text truncation using egui's own galley elision. The caller
/// passes a bounded string so long message previews stay cheap to layout.
pub fn paint_text(
    painter: &egui::Painter,
    rect: Rect,
    text: &str,
    size: f32,
    color: Color32,
    align: Align,
) {
    if rect.width() <= 0.0 || text.is_empty() {
        return;
    }
    let mut job = LayoutJob::simple(
        text.to_owned(),
        font(size),
        color,
        rect.width(),
    );
    job.wrap = TextWrapping {
        max_width: rect.width(),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
        ..Default::default()
    };
    job.break_on_newline = false;
    let galley = painter.layout_job(job);
    let x = match align {
        Align::Min => rect.left(),
        Align::Center => rect.center().x - galley.size().x * 0.5,
        Align::Max => rect.right() - galley.size().x,
    };
    let pos = Pos2::new(x, rect.center().y - galley.size().y * 0.5);
    painter.galley(pos, galley, color);
}

pub fn paint_centered_text(
    painter: &egui::Painter,
    center: Pos2,
    text: &str,
    size: f32,
    color: Color32,
) {
    let galley = painter.layout_no_wrap(text.to_owned(), font(size), color);
    let pos = Pos2::new(
        center.x - galley.size().x * 0.5,
        center.y - galley.size().y * 0.5,
    );
    painter.galley(pos, galley, color);
}

/// Initials for the circular avatar in conversation rows and thread header.
/// Phone numbers use their last two digits; textual senders use their first
/// two meaningful characters so CJK names still produce a readable badge.
pub fn initials(address: &str) -> String {
    let trimmed = address.trim();
    let digits: String = trimmed.chars().filter(|c| c.is_ascii_digit()).collect();
    let looks_like_number = digits.len() >= 4
        && trimmed
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | ' ' | '(' | ')'));
    if looks_like_number {
        let start = digits.len().saturating_sub(2);
        return digits[start..].to_string();
    }
    let words: Vec<&str> = trimmed
        .split(|c: char| c.is_whitespace() || c == '.')
        .filter(|part| !part.is_empty())
        .collect();
    if words.len() >= 2 {
        let first = words[0].chars().next().unwrap_or('?');
        let second = words[1].chars().next().unwrap_or('?');
        return format!("{}{}", first.to_uppercase(), second.to_uppercase());
    }
    trimmed.chars().take(2).collect::<String>().to_uppercase()
}

const AVATAR_COLORS: [Color32; 8] = [
    Color32::from_rgb(86, 101, 214),
    Color32::from_rgb(36, 137, 128),
    Color32::from_rgb(176, 105, 58),
    Color32::from_rgb(140, 91, 196),
    Color32::from_rgb(181, 72, 106),
    Color32::from_rgb(55, 122, 184),
    Color32::from_rgb(111, 134, 62),
    Color32::from_rgb(164, 90, 60),
];

pub fn avatar_color(address: &str) -> Color32 {
    let mut hash: u32 = 2_166_136_261;
    for b in address.as_bytes() {
        hash ^= u32::from(*b);
        hash = hash.wrapping_mul(16_777_619);
    }
    AVATAR_COLORS[(hash as usize) % AVATAR_COLORS.len()]
}

pub fn avatar(painter: &egui::Painter, center: Pos2, radius: f32, address: &str) {
    let color = avatar_color(address);
    painter.circle_filled(center, radius, color);
    let label = initials(address);
    let size = if label.chars().count() <= 2 {
        (radius * 0.8).clamp(11.0, 15.0)
    } else {
        (radius * 0.7).clamp(10.0, 13.0)
    };
    paint_centered_text(painter, center, &label, size, Color32::WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palettes_keep_main_branch_anchors_and_stay_distinct() {
        let dark = palette(ThemeChoice::Dark);
        assert_eq!(dark.bg, Color32::from_rgb(6, 6, 10));
        assert_eq!(dark.accent, Color32::from_rgb(125, 140, 255));
        let light = palette(ThemeChoice::Light);
        assert_eq!(light.accent, Color32::from_rgb(64, 92, 238));
        let paper = palette(ThemeChoice::Paper);
        assert_eq!(paper.bg, Color32::from_rgb(233, 226, 211));
        assert_ne!(dark.bg, light.bg);
        assert_ne!(light.bg, paper.bg);
        // Outgoing bubbles carry light text on every theme.
        for p in [dark, light, paper] {
            assert_ne!(p.bubble_out, p.bubble_out_text);
            assert_ne!(p.surface, p.bg);
            assert_ne!(p.border, p.bg);
        }
    }

    #[test]
    fn compact_shell_threshold_matches_rail_width() {
        assert!(compact_shell(600.0));
        assert!(compact_shell(839.9));
        assert!(!compact_shell(840.0));
        assert_eq!(sidebar_width(true), 64.0);
        assert_eq!(sidebar_width(false), 236.0);
        assert!(sidebar_width(false) > sidebar_width(true));
    }

    #[test]
    fn initials_cover_numbers_names_and_cjk() {
        assert_eq!(initials("+86 138 0013 8000"), "00");
        assert_eq!(initials("10690001"), "01");
        assert_eq!(initials("John Appleseed"), "JA");
        assert_eq!(initials("张三"), "张三");
        assert_eq!(initials(""), "");
    }

    #[test]
    fn avatar_colors_are_stable_and_bounded() {
        for address in ["10086", "张三", "", "+1 (555) 010-9999"] {
            assert_eq!(avatar_color(address), avatar_color(address));
            assert!(AVATAR_COLORS.contains(&avatar_color(address)));
        }
        assert_ne!(avatar_color("10086"), avatar_color("10010"));
    }

    #[test]
    fn text_width_is_positive_for_all_scripts() {
        let ctx = egui::Context::default();
        let _ = ctx.run_ui(Default::default(), |ui| {
            assert!(text_width(ui, "Settings", 13.0) > 0.0);
            assert!(text_width(ui, "设置", 13.0) > 0.0);
            assert!(pill_width(ui, "主题", true) >= 48.0);
        });
    }
}
