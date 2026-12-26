//! Small, allocation-light visual primitives for the native shell.
//!
//! Everything here is painted with egui's own shape/text primitives: no
//! images, fonts, shaders, blur layers or background timers. Palette values
//! follow a three-theme ink-and-metal set: 曜夜·墨金 (dark), 霜瓷·靛蓝
//! (cool light) and 宣纸·古铜 (warm paper). Each theme owns its accent
//! (champagne gold / ink navy / antique bronze) so primary buttons, selections
//! and badges inherit it from the same tokens. Values are opaque HEX tokens,
//! so no blur layers or extra allocations are needed to paint them.

use eframe::egui::{
    self, Align, Color32, FontFamily, FontId, Pos2, Rect, Response, RichText, Sense,
    Stroke, StrokeKind, Ui, Vec2,
};
use eframe::egui::text::{LayoutJob, TextWrapping};

use super::motion;
use super::ThemeChoice;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AvatarColors {
    pub bg: Color32,
    pub fg: Color32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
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
    pub accent_pressed: Color32,
    pub accent_text: Color32,
    pub accent_soft: Color32,
    pub ok: Color32,
    pub ok_soft: Color32,
    pub warn: Color32,
    pub warn_soft: Color32,
    pub danger: Color32,
    pub danger_text: Color32,
    pub danger_soft: Color32,
    pub input_bg: Color32,
    pub input_border: Color32,
    pub bubble_in: Color32,
    pub bubble_out: Color32,
    pub bubble_out_text: Color32,
    pub bubble_out_muted: Color32,
    pub overlay: Color32,
    pub titlebar_bg: Color32,
    pub titlebar_text: Color32,
    /// Eight low-chroma background/foreground pairs, assigned stably by the
    /// same FNV hash for a given address within every theme.
    pub avatars: [AvatarColors; 8],
}

pub fn alpha(color: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), a)
}

/// Exact RGB token from the Open Design palette (solid, never alpha-blended).
const fn hex(value: u32) -> Color32 {
    Color32::from_rgb(
        ((value >> 16) & 0xFF) as u8,
        ((value >> 8) & 0xFF) as u8,
        (value & 0xFF) as u8,
    )
}

const fn av(bg: u32, fg: u32) -> AvatarColors {
    AvatarColors {
        bg: hex(bg),
        fg: hex(fg),
    }
}

pub fn palette(theme: ThemeChoice) -> Palette {
    match theme {
        // 曜夜 · 墨金 (dark). Obsidian ink surfaces with warm ivory text and a
        // champagne-gold accent; primary buttons are gold with ink text.
        ThemeChoice::Dark => Palette {
            bg: hex(0x0B0C0F),
            sidebar: hex(0x101217),
            topbar: hex(0x0E1014),
            surface: hex(0x15181E),
            surface_alt: hex(0x1B1F27),
            surface_hover: hex(0x232833),
            surface_active: hex(0x2B3240),
            border: hex(0x262B35),
            border_strong: hex(0x414A5C),
            text: hex(0xF2EFE8),
            muted: hex(0xB4B8C2),
            faint: hex(0x8E94A2),
            accent: hex(0xD2B47E),
            accent_hover: hex(0xDFC592),
            accent_pressed: hex(0xB89763),
            accent_text: hex(0x1A150D),
            accent_soft: hex(0x33291A),
            ok: hex(0x7FD1A4),
            ok_soft: hex(0x183830),
            warn: hex(0xE8B86A),
            warn_soft: hex(0x3A2E1B),
            danger: hex(0xF08A7E),
            danger_text: hex(0x2A0F0C),
            danger_soft: hex(0x3B2220),
            input_bg: hex(0x0D0F13),
            input_border: hex(0x2D333F),
            bubble_in: hex(0x171A21),
            bubble_out: hex(0x3E3420),
            bubble_out_text: hex(0xF6ECDA),
            bubble_out_muted: hex(0xC9BBA2),
            overlay: hex(0x171B22),
            titlebar_bg: hex(0x08090B),
            titlebar_text: hex(0x9AA0AE),
            avatars: [
                av(0x1C4440, 0x96D5CB),
                av(0x1F3A55, 0xA6C8EA),
                av(0x4A3A1E, 0xEBCB8E),
                av(0x4A2A2C, 0xEFB3AE),
                av(0x2D4126, 0xBADBA0),
                av(0x3B2D4D, 0xD2BCEA),
                av(0x44391C, 0xE8D189),
                av(0x283B44, 0xB6CED8),
            ],
        },
        // 霜瓷 · 靛蓝 (cool light). Cool porcelain paper with ink-navy text and
        // a deep indigo accent; primary buttons are ink navy with soft white
        // text, while white is reserved for cards and inputs.
        ThemeChoice::Light => Palette {
            bg: hex(0xF2F4F7),
            sidebar: hex(0xE9ECF1),
            topbar: hex(0xE9ECF1),
            surface: hex(0xFCFDFE),
            surface_alt: hex(0xEDF0F5),
            surface_hover: hex(0xDFE5EE),
            surface_active: hex(0xD1D9E6),
            border: hex(0xD7DDE8),
            border_strong: hex(0xA9B5C7),
            text: hex(0x131822),
            muted: hex(0x475263),
            faint: hex(0x5C6879),
            accent: hex(0x1E3A5F),
            accent_hover: hex(0x172F4E),
            accent_pressed: hex(0x102540),
            accent_text: hex(0xF7F9FC),
            accent_soft: hex(0xD8E2F0),
            ok: hex(0x1B6E4D),
            ok_soft: hex(0xDCEFE5),
            warn: hex(0x8A5A10),
            warn_soft: hex(0xF5E9D2),
            danger: hex(0xB03A3F),
            danger_text: hex(0xFFF8F5),
            danger_soft: hex(0xF6E0E0),
            input_bg: hex(0xFFFFFF),
            input_border: hex(0xC3CCDA),
            bubble_in: hex(0xFCFDFE),
            bubble_out: hex(0x1E3A5F),
            bubble_out_text: hex(0xF5F8FC),
            bubble_out_muted: hex(0xC2D2E6),
            overlay: hex(0xF8FAFC),
            titlebar_bg: hex(0xE3E8EF),
            titlebar_text: hex(0x3A475A),
            avatars: [
                av(0xC6E4DE, 0x0C5A52),
                av(0xCCDFF2, 0x173F6B),
                av(0xF2DCB8, 0x6E4612),
                av(0xF4D4CE, 0x8B352C),
                av(0xDDE8C6, 0x3F5A1A),
                av(0xE7D6EE, 0x5F3A78),
                av(0xF1E3B7, 0x685210),
                av(0xD3E1E9, 0x30566A),
            ],
        },
        // 宣纸 · 古铜 (warm paper). Warm parchment with espresso ink and an
        // antique-bronze accent; primary buttons are bronze with cream text.
        // Muted text stays darkened so it reads cleanly on cream.
        ThemeChoice::Paper => Palette {
            bg: hex(0xF2EDE3),
            sidebar: hex(0xEAE3D5),
            topbar: hex(0xEAE3D5),
            surface: hex(0xFCF9F2),
            surface_alt: hex(0xEFE8DA),
            surface_hover: hex(0xE6DBC8),
            surface_active: hex(0xD9CBB2),
            border: hex(0xDCD0BB),
            border_strong: hex(0xBCAC92),
            text: hex(0x241C14),
            muted: hex(0x5A4C3E),
            faint: hex(0x6E5F4E),
            accent: hex(0x6A4A24),
            accent_hover: hex(0x583C1B),
            accent_pressed: hex(0x472F14),
            accent_text: hex(0xFCF6EA),
            accent_soft: hex(0xE9DAC1),
            ok: hex(0x2B6648),
            ok_soft: hex(0xE1EADD),
            warn: hex(0x8A5A12),
            warn_soft: hex(0xF3E5CB),
            danger: hex(0xA33A36),
            danger_text: hex(0xFFF9F2),
            danger_soft: hex(0xF4DFD8),
            input_bg: hex(0xFEFBF5),
            input_border: hex(0xCBBCA4),
            bubble_in: hex(0xFCF9F2),
            bubble_out: hex(0x6A4A24),
            bubble_out_text: hex(0xFCF5E7),
            bubble_out_muted: hex(0xDCC9AB),
            overlay: hex(0xF8F3E9),
            titlebar_bg: hex(0xE5DDCD),
            titlebar_text: hex(0x4C3F30),
            avatars: [
                av(0xD4E4D5, 0x1C5545),
                av(0xD2DFEA, 0x234E68),
                av(0xF0D8B2, 0x6C4413),
                av(0xF2D0C2, 0x88382B),
                av(0xE1E6C3, 0x4B571B),
                av(0xEAD4DD, 0x6A3B55),
                av(0xF0E1AA, 0x655011),
                av(0xE5D7C2, 0x504434),
            ],
        },
    }
}

impl Palette {
    /// Straight colour mix between two themes, used to cross-fade the whole
    /// shell when the appearance theme changes.
    pub fn lerp(from: Self, to: Self, t: f32) -> Self {
        let c = |a: Color32, b: Color32| motion::lerp_color(a, b, t);
        let av = |a: AvatarColors, b: AvatarColors| AvatarColors {
            bg: c(a.bg, b.bg),
            fg: c(a.fg, b.fg),
        };
        let mut avatars = from.avatars;
        for (slot, target) in avatars.iter_mut().zip(to.avatars) {
            *slot = av(*slot, target);
        }
        Self {
            bg: c(from.bg, to.bg),
            sidebar: c(from.sidebar, to.sidebar),
            topbar: c(from.topbar, to.topbar),
            surface: c(from.surface, to.surface),
            surface_alt: c(from.surface_alt, to.surface_alt),
            surface_hover: c(from.surface_hover, to.surface_hover),
            surface_active: c(from.surface_active, to.surface_active),
            border: c(from.border, to.border),
            border_strong: c(from.border_strong, to.border_strong),
            text: c(from.text, to.text),
            muted: c(from.muted, to.muted),
            faint: c(from.faint, to.faint),
            accent: c(from.accent, to.accent),
            accent_hover: c(from.accent_hover, to.accent_hover),
            accent_pressed: c(from.accent_pressed, to.accent_pressed),
            accent_text: c(from.accent_text, to.accent_text),
            accent_soft: c(from.accent_soft, to.accent_soft),
            ok: c(from.ok, to.ok),
            ok_soft: c(from.ok_soft, to.ok_soft),
            warn: c(from.warn, to.warn),
            warn_soft: c(from.warn_soft, to.warn_soft),
            danger: c(from.danger, to.danger),
            danger_text: c(from.danger_text, to.danger_text),
            danger_soft: c(from.danger_soft, to.danger_soft),
            input_bg: c(from.input_bg, to.input_bg),
            input_border: c(from.input_border, to.input_border),
            bubble_in: c(from.bubble_in, to.bubble_in),
            bubble_out: c(from.bubble_out, to.bubble_out),
            bubble_out_text: c(from.bubble_out_text, to.bubble_out_text),
            bubble_out_muted: c(from.bubble_out_muted, to.bubble_out_muted),
            overlay: c(from.overlay, to.overlay),
            titlebar_bg: c(from.titlebar_bg, to.titlebar_bg),
            titlebar_text: c(from.titlebar_text, to.titlebar_text),
            avatars,
        }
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
    Calendar,
    ChevronDown,
    Storage,
}

struct Pen {
    painter: egui::Painter,
    rect: Rect,
    color: Color32,
    width: f32,
    /// Rotation around the icon centre, in radians. Used for chevrons that
    /// flip when their control opens.
    rotation: f32,
}

impl Pen {
    fn p(&self, x: f32, y: f32) -> Pos2 {
        let (x, y) = if self.rotation == 0.0 {
            (x, y)
        } else {
            let (dx, dy) = (x - 0.5, y - 0.5);
            let (sin, cos) = self.rotation.sin_cos();
            (dx * cos - dy * sin + 0.5, dx * sin + dy * cos + 0.5)
        };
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
    paint_icon_rotated(painter, rect, icon, color, stroke, 0.0);
}

/// Paint an icon rotated around its own centre (radians, clockwise).
pub fn paint_icon_rotated(
    painter: &egui::Painter,
    rect: Rect,
    icon: Icon,
    color: Color32,
    stroke: f32,
    rotation: f32,
) {
    let unit = rect.width().min(rect.height());
    let pen = Pen {
        painter: painter.clone(),
        rect,
        color,
        width: (stroke.max(1.2) * (unit / 18.0)).clamp(1.2, 2.2),
        rotation,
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
        Icon::Calendar => {
            pen.round_rect(0.14, 0.2, 0.86, 0.86, 0.08, false);
            pen.line(&[(0.14, 0.38), (0.86, 0.38)]);
            pen.line(&[(0.32, 0.1), (0.32, 0.26)]);
            pen.line(&[(0.68, 0.1), (0.68, 0.26)]);
            pen.circle(0.33, 0.55, 0.045, true);
            pen.circle(0.5, 0.55, 0.045, true);
            pen.circle(0.67, 0.55, 0.045, true);
            pen.circle(0.33, 0.71, 0.045, true);
            pen.circle(0.5, 0.71, 0.045, true);
        }
        Icon::ChevronDown => {
            pen.line(&[(0.24, 0.38), (0.5, 0.64), (0.76, 0.38)]);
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
    Ghost,
    Danger,
    DangerGhost,
}

/// High-contrast keyboard focus outline shared by the painted widgets. It is
/// deliberately drawn outside the control so it never hides its label.
pub fn paint_focus_ring(ui: &Ui, rect: Rect, corner_radius: f32, color: Color32) {
    ui.painter().rect_stroke(
        rect.expand(3.0),
        corner_radius + 3.0,
        Stroke::new(2.0, color),
        StrokeKind::Inside,
    );
}

/// Marks an existing text/status node as an AT live region so screen readers
/// hear notices and errors change without having to hunt for them.
pub fn mark_live(ui: &Ui, id: egui::Id, assertive: bool) {
    ui.ctx().accesskit_node_builder(id, |node| {
        node.set_live(if assertive {
            egui::accesskit::Live::Assertive
        } else {
            egui::accesskit::Live::Polite
        });
        node.set_live_atomic();
    });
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
    let hover_t = ui.ctx().animate_bool_with_time_and_easing(
        response.id.with("hover"),
        hovered,
        motion::t(motion::FAST),
        motion::ease_out,
    );
    let fill = if selected {
        motion::lerp_color(p.accent_soft, p.surface_active, hover_t)
    } else {
        motion::lerp_color(Color32::TRANSPARENT, p.surface_hover, hover_t)
    };
    if fill.a() > 0 {
        ui.painter().rect_filled(rect, 8.0, fill);
    }
    let color = if selected {
        p.accent
    } else {
        motion::lerp_color(p.muted, p.text, hover_t)
    };
    let icon_size = (size * 0.55).clamp(15.0, 19.0);
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(icon_size));
    paint_icon(ui.painter(), icon_rect, icon, color, 1.6);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), tooltip)
    });
    if response.has_focus() {
        paint_focus_ring(ui, rect, 8.0, p.accent);
    }
    if response.clicked() {
        // Pointer, Enter/Space and an AccessKit Invoke all arrive as `clicked`;
        // keep visible keyboard focus on the command the user just ran.
        response.request_focus();
    }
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
    let hover_t = ui.ctx().animate_bool_with_time_and_easing(
        response.id.with("hover"),
        hovered,
        motion::t(motion::FAST),
        motion::ease_out,
    );
    let press_t = ui.ctx().animate_bool_with_time_and_easing(
        response.id.with("press"),
        pressed,
        motion::t(motion::FAST),
        motion::ease_out,
    );
    let blend = |rest: Color32, hover: Color32, press: Color32| {
        let lit = motion::lerp_color(rest, hover, hover_t);
        motion::lerp_color(lit, press, press_t)
    };
    let (fill, stroke, text_color) = match kind {
        ButtonKind::Primary => (
            blend(p.accent, p.accent_hover, p.accent_pressed),
            Stroke::NONE,
            p.accent_text,
        ),
        ButtonKind::Secondary => (
            blend(p.surface, p.surface_hover, p.surface_active),
            Stroke::new(
                1.0,
                motion::lerp_color(p.border, p.border_strong, hover_t.max(press_t)),
            ),
            p.text,
        ),
        ButtonKind::Danger => (
            blend(
                p.danger,
                p.danger.gamma_multiply(1.1),
                p.danger.gamma_multiply(0.88),
            ),
            Stroke::NONE,
            p.danger_text,
        ),
        ButtonKind::Ghost => (
            blend(Color32::TRANSPARENT, p.surface_hover, p.surface_active),
            Stroke::NONE,
            p.text,
        ),
        ButtonKind::DangerGhost => (
            blend(Color32::TRANSPARENT, p.danger_soft, p.danger_soft),
            {
                let edge = motion::lerp_color(Color32::TRANSPARENT, p.danger, hover_t.max(press_t));
                if edge.a() > 0 {
                    Stroke::new(1.0, edge)
                } else {
                    Stroke::NONE
                }
            },
            p.danger,
        ),
    };
    if fill.a() > 0 {
        ui.painter().rect_filled(rect, 9.0, fill);
    }
    if stroke.width > 0.0 {
        ui.painter()
            .rect_stroke(rect, 9.0, stroke, StrokeKind::Inside);
    }
    // Pressed content settles half a pixel into the surface: enough to feel
    // the click, not enough to read as a layout shift.
    let sink = 0.6 * press_t;
    let content_w = icon_w + gap + text_width(ui, label, 13.0);
    let start_x = if matches!(kind, ButtonKind::Ghost) {
        rect.left() + _pad
    } else {
        rect.center().x - content_w * 0.5
    };
    if let Some(icon) = icon {
        let icon_rect = Rect::from_center_size(
            Pos2::new(start_x + icon_w * 0.5, rect.center().y + sink),
            Vec2::splat(16.0),
        );
        paint_icon(ui.painter(), icon_rect, icon, text_color, 1.7);
    }
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font(13.0), text_color);
    let pos = Pos2::new(
        start_x + icon_w + gap,
        rect.center().y - galley.size().y * 0.5 + sink,
    );
    ui.painter().galley(pos, galley, text_color);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label)
    });
    if response.has_focus() {
        let ring = match kind {
            ButtonKind::Primary => p.accent_text,
            ButtonKind::Danger => p.danger_text,
            _ => p.accent,
        };
        paint_focus_ring(ui, rect, 9.0, ring);
    }
    if response.clicked() {
        response.request_focus();
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Pill used for single-choice controls (theme, language, sync intervals).
pub fn pill(ui: &mut Ui, p: &Palette, label: &str, selected: bool) -> Response {
    pill_inner(ui, p, label, selected, None, label)
}

/// Single-choice pill whose accessible name adds the visible section context
/// when two groups share an option label (for example "30 天").
pub fn pill_named(
    ui: &mut Ui,
    p: &Palette,
    label: &str,
    selected: bool,
    accessible_name: &str,
) -> Response {
    pill_inner(ui, p, label, selected, None, accessible_name)
}

pub fn pill_width(ui: &Ui, label: &str, swatch: bool) -> f32 {
    let extra = if swatch { 16.0 } else { 0.0 };
    (text_width(ui, label, 12.5) + 24.0 + extra).ceil().max(48.0)
}

/// Pill with a small colour swatch, used for theme selection.
pub fn theme_pill(ui: &mut Ui, p: &Palette, label: &str, selected: bool, swatch: Color32) -> Response {
    pill_inner(ui, p, label, selected, Some(swatch), label)
}

fn pill_inner(
    ui: &mut Ui,
    p: &Palette,
    label: &str,
    selected: bool,
    swatch: Option<Color32>,
    accessible_name: &str,
) -> Response {
    let width = pill_width(ui, label, swatch.is_some());
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 32.0), Sense::click());
    let hovered = response.hovered();
    let hover_t = ui.ctx().animate_bool_with_time_and_easing(
        response.id.with("hover"),
        hovered,
        motion::t(motion::FAST),
        motion::ease_out,
    );
    let select_t = ui.ctx().animate_bool_with_time_and_easing(
        response.id.with("selected"),
        selected,
        motion::t(motion::BASE),
        motion::ease_out,
    );
    let idle_fill = motion::lerp_color(p.surface_alt, p.surface_hover, hover_t);
    let fill = motion::lerp_color(idle_fill, p.accent_soft, select_t);
    ui.painter().rect_filled(rect, 16.0, fill);
    let hover_edge = motion::lerp_color(Color32::TRANSPARENT, p.border_strong, hover_t * (1.0 - select_t));
    if hover_edge.a() > 0 {
        ui.painter()
            .rect_stroke(rect, 16.0, Stroke::new(1.0, hover_edge), StrokeKind::Inside);
    }
    let active_edge = motion::lerp_color(Color32::TRANSPARENT, p.accent, select_t);
    if active_edge.a() > 0 {
        ui.painter()
            .rect_stroke(rect, 16.0, Stroke::new(1.0, active_edge), StrokeKind::Inside);
    }
    let text_color = motion::lerp_color(
        motion::lerp_color(p.muted, p.text, hover_t),
        p.accent,
        select_t,
    );
    let text_w = text_width(ui, label, 12.5);
    let swatch_w = if swatch.is_some() { 16.0 } else { 0.0 };
    let content_w = swatch_w + text_w;
    let start_x = rect.center().x - content_w * 0.5;
    if let Some(color) = swatch {
        let c = Pos2::new(start_x + 4.0, rect.center().y);
        ui.painter().circle_filled(c, 4.0, color);
        let ring = motion::lerp_color(Color32::TRANSPARENT, p.accent_text, select_t);
        if ring.a() > 0 {
            ui.painter()
                .circle_stroke(c, 4.0, Stroke::new(1.0, ring));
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
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::Role::RadioButton,
            ui.is_enabled(),
            selected,
            accessible_name,
        )
    });
    if response.has_focus() {
        paint_focus_ring(ui, rect, 16.0, p.accent);
    }
    if response.clicked() {
        response.request_focus();
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// WinUI-style toggle switch. Returns a response whose `clicked()` flips the
/// caller-owned value; painting is driven by the passed value.
pub fn toggle_switch(ui: &mut Ui, p: &Palette, on: bool, label: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(40.0, 22.0), Sense::click());
    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    let ctx = ui.ctx();
    let hover_t = ctx.animate_bool_with_time_and_easing(
        response.id.with("hover"),
        hovered,
        motion::t(motion::FAST),
        motion::ease_out,
    );
    let press_t = ctx.animate_bool_with_time_and_easing(
        response.id.with("press"),
        pressed,
        motion::t(motion::FAST),
        motion::ease_out,
    );
    // The knob glides to its side; the track colour follows the same curve so
    // the two never disagree mid-toggle.
    let on_t = ctx.animate_bool_with_time_and_easing(
        response.id.with("on"),
        on,
        motion::t(motion::BASE),
        motion::ease_out,
    );
    let off_track = motion::lerp_color(p.surface_active, p.border_strong, hover_t);
    let on_track = motion::lerp_color(
        motion::lerp_color(p.accent, p.accent_hover, hover_t),
        p.accent_pressed,
        press_t,
    );
    let track = motion::lerp_color(off_track, on_track, on_t);
    ui.painter().rect_filled(rect, 11.0, track);
    let off_rim = motion::lerp_color(Color32::TRANSPARENT, p.border_strong, 1.0 - on_t);
    if off_rim.a() > 0 {
        ui.painter()
            .rect_stroke(rect, 11.0, Stroke::new(1.0, off_rim), StrokeKind::Inside);
    }
    let knob_x = motion::mix(rect.left() + 11.0, rect.right() - 11.0, on_t);
    let knob_color = motion::lerp_color(p.muted, p.accent_text, on_t);
    let knob_radius = 7.0 + 0.6 * press_t;
    ui.painter()
        .circle_filled(Pos2::new(knob_x, rect.center().y), knob_radius, knob_color);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), on, label)
    });
    if response.has_focus() {
        paint_focus_ring(ui, rect, 11.0, p.accent);
        if on {
            // On-state tracks share the accent colour with the ring; add a
            // thin inner ink/ivory line so keyboard focus stays unmistakable.
            ui.painter().rect_stroke(
                rect.shrink(1.0),
                10.0,
                Stroke::new(1.5, p.accent_text),
                StrokeKind::Inside,
            );
        }
    }
    if response.clicked() {
        response.request_focus();
    }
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
    accessible_name: &str,
) -> Response {
    let width = width.max(80.0);
    let frame = egui::Frame::new()
        .fill(p.input_bg)
        .corner_radius(9.0)
        .inner_margin(egui::Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.set_width((width - 20.0).max(40.0));
            let edit = ui.add_sized(
                [ui.available_width(), 20.0],
                egui::TextEdit::singleline(value)
                    .frame(egui::Frame::NONE)
                    .hint_text(RichText::new(hint).size(13.0).color(p.faint))
                    .font(font(13.0))
                    .text_color(p.text)
                    .margin(egui::Margin::same(0))
                    .desired_width(f32::INFINITY),
            );
            // egui's TextEdit already exposes the Value pattern, current text
            // and caret to AccessKit; give it the same visible label a sighted
            // user reads above the field.
            edit.accessible_name(accessible_name)
        });
    let focused = frame.inner.has_focus();
    let hover_t = ui.ctx().animate_bool_with_time_and_easing(
        frame.response.id.with("hover"),
        frame.inner.hovered(),
        motion::t(motion::FAST),
        motion::ease_out,
    );
    let focus_t = ui.ctx().animate_bool_with_time_and_easing(
        frame.response.id.with("focus"),
        focused,
        motion::t(motion::FAST),
        motion::ease_out,
    );
    let border = motion::lerp_color(
        motion::lerp_color(p.input_border, p.border_strong, hover_t),
        p.accent,
        focus_t,
    );
    let stroke_width = if focused { 2.0 } else { 1.0 };
    ui.painter().rect_stroke(
        frame.response.rect,
        9.0,
        Stroke::new(stroke_width, border),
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

fn avatar_slot(address: &str) -> usize {
    let mut hash: u32 = 2_166_136_261;
    for b in address.as_bytes() {
        hash ^= u32::from(*b);
        hash = hash.wrapping_mul(16_777_619);
    }
    (hash as usize) % 8
}

fn avatar_colors(p: &Palette, address: &str) -> AvatarColors {
    p.avatars[avatar_slot(address)]
}

pub fn avatar(painter: &egui::Painter, p: &Palette, center: Pos2, radius: f32, address: &str) {
    let color = avatar_colors(p, address);
    painter.circle_filled(center, radius, color.bg);
    let label = initials(address);
    let size = if label.chars().count() <= 2 {
        (radius * 0.8).clamp(11.0, 15.0)
    } else {
        (radius * 0.7).clamp(10.0, 13.0)
    };
    paint_centered_text(painter, center, &label, size, color.fg);
}

#[cfg(test)]
mod tests {
    use super::*;

    macro_rules! assert_tokens {
        ($palette:expr, $($field:ident => $value:expr),+ $(,)?) => {{
            let p = $palette;
            $(
                assert_eq!(p.$field, hex($value), "token {}", stringify!($field));
            )+
        }};
    }

    #[test]
    fn palettes_match_solid_tokens() {
        let dark = palette(ThemeChoice::Dark);
        let light = palette(ThemeChoice::Light);
        let paper = palette(ThemeChoice::Paper);
        assert_tokens!(
            dark,
            bg => 0x0B0C0F,
            topbar => 0x0E1014,
            sidebar => 0x101217,
            surface => 0x15181E,
            surface_alt => 0x1B1F27,
            surface_hover => 0x232833,
            surface_active => 0x2B3240,
            overlay => 0x171B22,
            input_bg => 0x0D0F13,
            input_border => 0x2D333F,
            border => 0x262B35,
            border_strong => 0x414A5C,
            titlebar_bg => 0x08090B,
            titlebar_text => 0x9AA0AE,
            text => 0xF2EFE8,
            muted => 0xB4B8C2,
            faint => 0x8E94A2,
            accent_text => 0x1A150D,
            danger_text => 0x2A0F0C,
            accent => 0xD2B47E,
            accent_hover => 0xDFC592,
            accent_pressed => 0xB89763,
            accent_soft => 0x33291A,
            bubble_in => 0x171A21,
            bubble_out => 0x3E3420,
            bubble_out_text => 0xF6ECDA,
            bubble_out_muted => 0xC9BBA2,
            ok => 0x7FD1A4,
            ok_soft => 0x183830,
            warn => 0xE8B86A,
            warn_soft => 0x3A2E1B,
            danger => 0xF08A7E,
            danger_soft => 0x3B2220,
        );
        assert_tokens!(
            light,
            bg => 0xF2F4F7,
            topbar => 0xE9ECF1,
            sidebar => 0xE9ECF1,
            surface => 0xFCFDFE,
            surface_alt => 0xEDF0F5,
            surface_hover => 0xDFE5EE,
            surface_active => 0xD1D9E6,
            overlay => 0xF8FAFC,
            input_bg => 0xFFFFFF,
            input_border => 0xC3CCDA,
            border => 0xD7DDE8,
            border_strong => 0xA9B5C7,
            titlebar_bg => 0xE3E8EF,
            titlebar_text => 0x3A475A,
            text => 0x131822,
            muted => 0x475263,
            faint => 0x5C6879,
            accent_text => 0xF7F9FC,
            danger_text => 0xFFF8F5,
            accent => 0x1E3A5F,
            accent_hover => 0x172F4E,
            accent_pressed => 0x102540,
            accent_soft => 0xD8E2F0,
            bubble_in => 0xFCFDFE,
            bubble_out => 0x1E3A5F,
            bubble_out_text => 0xF5F8FC,
            bubble_out_muted => 0xC2D2E6,
            ok => 0x1B6E4D,
            ok_soft => 0xDCEFE5,
            warn => 0x8A5A10,
            warn_soft => 0xF5E9D2,
            danger => 0xB03A3F,
            danger_soft => 0xF6E0E0,
        );
        assert_tokens!(
            paper,
            bg => 0xF2EDE3,
            topbar => 0xEAE3D5,
            sidebar => 0xEAE3D5,
            surface => 0xFCF9F2,
            surface_alt => 0xEFE8DA,
            surface_hover => 0xE6DBC8,
            surface_active => 0xD9CBB2,
            overlay => 0xF8F3E9,
            input_bg => 0xFEFBF5,
            input_border => 0xCBBCA4,
            border => 0xDCD0BB,
            border_strong => 0xBCAC92,
            titlebar_bg => 0xE5DDCD,
            titlebar_text => 0x4C3F30,
            text => 0x241C14,
            muted => 0x5A4C3E,
            faint => 0x6E5F4E,
            accent_text => 0xFCF6EA,
            danger_text => 0xFFF9F2,
            accent => 0x6A4A24,
            accent_hover => 0x583C1B,
            accent_pressed => 0x472F14,
            accent_soft => 0xE9DAC1,
            bubble_in => 0xFCF9F2,
            bubble_out => 0x6A4A24,
            bubble_out_text => 0xFCF5E7,
            bubble_out_muted => 0xDCC9AB,
            ok => 0x2B6648,
            ok_soft => 0xE1EADD,
            warn => 0x8A5A12,
            warn_soft => 0xF3E5CB,
            danger => 0xA33A36,
            danger_soft => 0xF4DFD8,
        );
        assert_ne!(dark.bg, light.bg);
        assert_ne!(light.bg, paper.bg);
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
    fn avatars_use_eight_same_hue_pairs_per_theme() {
        let dark = palette(ThemeChoice::Dark);
        let light = palette(ThemeChoice::Light);
        let paper = palette(ThemeChoice::Paper);
        let expected = [
            (dark, [(0x1C4440, 0x96D5CB), (0x1F3A55, 0xA6C8EA), (0x4A3A1E, 0xEBCB8E), (0x4A2A2C, 0xEFB3AE), (0x2D4126, 0xBADBA0), (0x3B2D4D, 0xD2BCEA), (0x44391C, 0xE8D189), (0x283B44, 0xB6CED8)]),
            (light, [(0xC6E4DE, 0x0C5A52), (0xCCDFF2, 0x173F6B), (0xF2DCB8, 0x6E4612), (0xF4D4CE, 0x8B352C), (0xDDE8C6, 0x3F5A1A), (0xE7D6EE, 0x5F3A78), (0xF1E3B7, 0x685210), (0xD3E1E9, 0x30566A)]),
            (paper, [(0xD4E4D5, 0x1C5545), (0xD2DFEA, 0x234E68), (0xF0D8B2, 0x6C4413), (0xF2D0C2, 0x88382B), (0xE1E6C3, 0x4B571B), (0xEAD4DD, 0x6A3B55), (0xF0E1AA, 0x655011), (0xE5D7C2, 0x504434)]),
        ];
        for (p, pairs) in expected {
            for (slot, (bg, fg)) in pairs.into_iter().enumerate() {
                assert_eq!(p.avatars[slot], AvatarColors { bg: hex(bg), fg: hex(fg) });
            }
        }
    }

    #[test]
    fn avatar_colors_are_stable_and_bounded() {
        let themes = [palette(ThemeChoice::Dark), palette(ThemeChoice::Light), palette(ThemeChoice::Paper)];
        for address in ["10086", "张三", "", "+1 (555) 010-9999"] {
            for p in &themes {
                assert_eq!(avatar_colors(p, address), avatar_colors(p, address));
                assert!(p.avatars.contains(&avatar_colors(p, address)));
            }
        }
        assert_ne!(avatar_slot("10086"), avatar_slot("10010"));
        assert_ne!(themes[0].avatars[0], themes[1].avatars[0]);
    }

    fn relative_luminance(color: Color32) -> f32 {
        let channel = |v: u8| {
            let s = v as f32 / 255.0;
            if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
    }

    fn contrast_ratio(a: Color32, b: Color32) -> f32 {
        let (hi, lo) = {
            let (la, lb) = (relative_luminance(a), relative_luminance(b));
            if la >= lb { (la, lb) } else { (lb, la) }
        };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn semantic_pairs_keep_readable_contrast_in_every_theme() {
        for theme in ThemeChoice::ALL {
            let p = palette(theme);
            let pairs: &[(&str, Color32, Color32)] = &[
                ("text/bg", p.text, p.bg),
                ("text/surface", p.text, p.surface),
                ("text/sidebar", p.text, p.sidebar),
                ("text/topbar", p.text, p.topbar),
                ("text/surface_alt", p.text, p.surface_alt),
                ("text/bubble_in", p.text, p.bubble_in),
                ("muted/bg", p.muted, p.bg),
                ("muted/surface", p.muted, p.surface),
                ("muted/sidebar", p.muted, p.sidebar),
                ("muted/topbar", p.muted, p.topbar),
                ("muted/surface_alt", p.muted, p.surface_alt),
                ("muted/surface_hover", p.muted, p.surface_hover),
                ("muted/surface_active", p.muted, p.surface_active),
                ("faint/bg", p.faint, p.bg),
                ("faint/surface", p.faint, p.surface),
                ("faint/bubble_in", p.faint, p.bubble_in),
                ("faint/topbar", p.faint, p.topbar),
                ("accent/bg", p.accent, p.bg),
                ("accent/surface", p.accent, p.surface),
                ("accent/sidebar", p.accent, p.sidebar),
                ("accent/surface_alt", p.accent, p.surface_alt),
                ("accent/accent_soft", p.accent, p.accent_soft),
                ("accent_text/accent", p.accent_text, p.accent),
                ("accent_text/accent_hover", p.accent_text, p.accent_hover),
                ("accent_text/accent_pressed", p.accent_text, p.accent_pressed),
                ("ok/ok_soft", p.ok, p.ok_soft),
                ("ok/surface", p.ok, p.surface),
                ("warn/warn_soft", p.warn, p.warn_soft),
                ("warn/surface", p.warn, p.surface),
                ("danger/danger_soft", p.danger, p.danger_soft),
                ("danger/surface", p.danger, p.surface),
                ("danger_text/danger", p.danger_text, p.danger),
                ("bubble_out_text/bubble_out", p.bubble_out_text, p.bubble_out),
                ("bubble_out_muted/bubble_out", p.bubble_out_muted, p.bubble_out),
                ("titlebar_text/titlebar_bg", p.titlebar_text, p.titlebar_bg),
            ];
            for &(name, fg, bg) in pairs {
                let ratio = contrast_ratio(fg, bg);
                assert!(ratio >= 4.5, "{theme:?} {name}: {ratio:.2}");
            }
            for avatar in p.avatars {
                let ratio = contrast_ratio(avatar.fg, avatar.bg);
                assert!(ratio >= 4.5, "{:?} avatar: {ratio:.2}", theme);
            }
        }
    }

    #[test]
    fn text_width_is_positive_for_all_scripts() {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            assert!(text_width(ui, "Settings", 13.0) > 0.0);
            assert!(text_width(ui, "设置", 13.0) > 0.0);
            assert!(pill_width(ui, "主题", true) >= 48.0);
        });
        output.textures_delta.clear();
    }

    #[test]
    fn palette_crossfade_hits_exact_endpoints_and_mixes_between_themes() {
        let dark = palette(ThemeChoice::Dark);
        let light = palette(ThemeChoice::Light);
        let paper = palette(ThemeChoice::Paper);
        assert_eq!(Palette::lerp(dark, light, 0.0), dark);
        assert_eq!(Palette::lerp(dark, light, 1.0), light);
        assert_eq!(Palette::lerp(dark, paper, 1.0), paper);
        let mid = Palette::lerp(dark, light, 0.5);
        assert_ne!(mid.bg, dark.bg);
        assert_ne!(mid.bg, light.bg);
        // Every channel of the midpoint sits between the two endpoints.
        let d = dark.bg.to_srgba_unmultiplied();
        let l = light.bg.to_srgba_unmultiplied();
        let m = mid.bg.to_srgba_unmultiplied();
        for channel in 0..4 {
            let (lo, hi) = if d[channel] <= l[channel] {
                (d[channel], l[channel])
            } else {
                (l[channel], d[channel])
            };
            assert!(m[channel] >= lo && m[channel] <= hi, "channel {channel}");
        }
        assert_eq!(mid.avatars[0], AvatarColors {
            bg: motion::lerp_color(dark.avatars[0].bg, light.avatars[0].bg, 0.5),
            fg: motion::lerp_color(dark.avatars[0].fg, light.avatars[0].fg, 0.5),
        });
    }

    fn paint_frame(
        ctx: &egui::Context,
        time: f64,
        events: Vec<egui::Event>,
        mut add: impl FnMut(&mut Ui),
    ) -> egui::FullOutput {
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 300.0))),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ui| {
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 300.0))),
                    |ui| add(ui),
                );
            },
        )
    }

    #[test]
    fn button_hover_fades_in_over_frames_and_settles_on_the_hover_token() {
        use std::cell::Cell;
        motion::force_for_test(true);
        let ctx = egui::Context::default();
        let p = palette(ThemeChoice::Dark);
        let rect = Cell::new(Rect::NOTHING);
        let fill_of = |output: &egui::FullOutput, target: Rect| -> Option<Color32> {
            output.shapes.iter().find_map(|clipped| match &clipped.shape {
                egui::Shape::Rect(shape)
                    if (shape.rect.min - target.min).length() < 0.01
                        && (shape.rect.max - target.max).length() < 0.01 =>
                {
                    Some(shape.fill)
                }
                _ => None,
            })
        };

        let mut output = paint_frame(&ctx, 0.0, vec![], |ui| {
            rect.set(button(ui, &p, "Sync", ButtonKind::Primary).rect);
        });
        let rest = fill_of(&output, rect.get()).expect("button fill is painted");
        assert_eq!(rest, p.accent);
        output.textures_delta.clear();

        let center = rect.get().center();
        let mut settled = rest;
        for step in 1..=20 {
            let mut output = paint_frame(
                &ctx,
                step as f64 * 0.016,
                vec![egui::Event::PointerMoved(center)],
                |ui| {
                    button(ui, &p, "Sync", ButtonKind::Primary);
                },
            );
            settled = fill_of(&output, rect.get()).unwrap_or(settled);
            if step == 1 {
                assert_ne!(settled, rest, "hover feedback should start immediately");
                assert_ne!(settled, p.accent_hover, "hover must not snap in one frame");
            }
            output.textures_delta.clear();
        }
        assert_eq!(settled, p.accent_hover, "hover settles on the hover token");
    }

    #[test]
    fn toggle_knob_glides_between_its_two_sides() {
        use std::cell::Cell;
        motion::force_for_test(true);
        let ctx = egui::Context::default();
        let p = palette(ThemeChoice::Dark);
        let rect = Cell::new(Rect::NOTHING);
        let knob_of = |output: &egui::FullOutput| -> Option<Pos2> {
            output.shapes.iter().find_map(|clipped| match &clipped.shape {
                egui::Shape::Circle(circle) => Some(circle.center),
                _ => None,
            })
        };
        let mut output = paint_frame(&ctx, 0.0, vec![], |ui| {
            rect.set(toggle_switch(ui, &p, false, "开关").rect);
        });
        output.textures_delta.clear();
        let left_x = rect.get().left() + 11.0;
        let right_x = rect.get().right() - 11.0;
        assert_eq!(knob_of(&output).map(|p| p.x), Some(left_x));

        let mut output = paint_frame(&ctx, 0.016, vec![], |ui| {
            toggle_switch(ui, &p, true, "开关");
        });
        let first_x = knob_of(&output).expect("knob is painted").x;
        assert!(first_x > left_x && first_x < right_x, "knob={first_x}");
        output.textures_delta.clear();

        for step in 2..=20 {
            output = paint_frame(&ctx, step as f64 * 0.016, vec![], |ui| {
                toggle_switch(ui, &p, true, "开关");
            });
            let x = knob_of(&output).expect("knob is painted").x;
            if step == 20 {
                assert!((x - right_x).abs() < 0.01, "knob settles on the right: {x}");
            }
            output.textures_delta.clear();
        }
    }

    #[test]
    fn light_highlight_states_stay_distinct_from_normal_surfaces() {
        let p = palette(ThemeChoice::Light);
        assert_ne!(p.surface_hover, p.surface_alt);
        assert_ne!(p.surface_active, p.surface_hover);
        assert!(relative_luminance(p.surface_hover) < relative_luminance(p.surface_alt));
        assert!(relative_luminance(p.surface_active) < relative_luminance(p.surface_hover));
    }
}
