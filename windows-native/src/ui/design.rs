//! Small, allocation-light visual primitives for the native shell.
//!
//! Everything here is painted with egui's own shape/text primitives: no
//! images, fonts, shaders, blur layers or background timers. Palette values
//! follow the Open Design proposal "三张纸，一抹松青": three solid themes
//! (松烟 / 月白 / 宣纸) with a shared 松青 accent. Values are opaque HEX
//! tokens, so no blur layers or extra allocations are needed to paint them.

use eframe::egui::{
    self, Align, Color32, FontFamily, FontId, Pos2, Rect, Response, RichText, Sense,
    Stroke, StrokeKind, Ui, Vec2,
};
use eframe::egui::text::{LayoutJob, TextWrapping};

use super::ThemeChoice;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AvatarColors {
    pub bg: Color32,
    pub fg: Color32,
}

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
        // 松烟 · 深色. The warm off-white text sits on green-black paper;
        // the shared 松青 accent becomes a light celadon for dark surfaces.
        ThemeChoice::Dark => Palette {
            bg: hex(0x0B100E),
            sidebar: hex(0x101613),
            topbar: hex(0x0E1512),
            surface: hex(0x16201C),
            surface_alt: hex(0x1C2823),
            surface_hover: hex(0x22312B),
            surface_active: hex(0x293B34),
            border: hex(0x24332D),
            border_strong: hex(0x3A5046),
            text: hex(0xF3EFE4),
            muted: hex(0xB4C0B7),
            faint: hex(0x8FA096),
            accent: hex(0x8EC5B8),
            accent_hover: hex(0xA3D5C9),
            accent_pressed: hex(0x73A99D),
            accent_text: hex(0x0A1A16),
            accent_soft: hex(0x1F4038),
            ok: hex(0x82D0A2),
            ok_soft: hex(0x1C352B),
            warn: hex(0xE5B56D),
            warn_soft: hex(0x3A2F1F),
            danger: hex(0xE9968D),
            danger_text: hex(0x2B0F10),
            danger_soft: hex(0x3A2523),
            input_bg: hex(0x0D1411),
            input_border: hex(0x2A3A33),
            bubble_in: hex(0x17221D),
            bubble_out: hex(0x215C55),
            bubble_out_text: hex(0xF4F1E6),
            bubble_out_muted: hex(0xB9D3CA),
            overlay: hex(0x18241F),
            titlebar_bg: hex(0x090D0C),
            titlebar_text: hex(0x98AAA1),
            avatars: [
                av(0x1A443E, 0x9CD8CC),
                av(0x203D56, 0xA9CBE8),
                av(0x46351F, 0xEFCB92),
                av(0x482B29, 0xF1B6A6),
                av(0x2E4228, 0xBDD6A0),
                av(0x3B2E4A, 0xD5BCE8),
                av(0x42381E, 0xEAD391),
                av(0x2B3D42, 0xBCCED4),
            ],
        },
        // 月白 · 冷白. Deep pine-teal ink on cool paper; high-contrast
        // light text is reserved for filled accents and outgoing bubbles.
        ThemeChoice::Light => Palette {
            bg: hex(0xEDF2F0),
            sidebar: hex(0xE5ECE9),
            topbar: hex(0xE5ECE9),
            surface: hex(0xFBFCFA),
            surface_alt: hex(0xE9EFEC),
            surface_hover: hex(0xD5E2DC),
            surface_active: hex(0xC8DBD6),
            border: hex(0xD3DEDA),
            border_strong: hex(0xB1C4BD),
            text: hex(0x162420),
            muted: hex(0x455953),
            faint: hex(0x4F665F),
            accent: hex(0x0E6764),
            accent_hover: hex(0x0A5654),
            accent_pressed: hex(0x084846),
            accent_text: hex(0xF7FBF9),
            accent_soft: hex(0xCBE4DE),
            ok: hex(0x1A7652),
            ok_soft: hex(0xDDF0E5),
            warn: hex(0x945C10),
            warn_soft: hex(0xF6EAD3),
            danger: hex(0xAE3F4B),
            danger_text: hex(0xFFF9F2),
            danger_soft: hex(0xF7E2E1),
            input_bg: hex(0xFFFFFF),
            input_border: hex(0xC3D3CD),
            bubble_in: hex(0xFCFDFB),
            bubble_out: hex(0x14615D),
            bubble_out_text: hex(0xF7F5EB),
            bubble_out_muted: hex(0xC4DEDA),
            overlay: hex(0xF8FAF8),
            titlebar_bg: hex(0xE1EAE7),
            titlebar_text: hex(0x3D524C),
            avatars: [
                av(0xC9E8DF, 0x0B5C55),
                av(0xCDE2F3, 0x184B77),
                av(0xF3DDBB, 0x754812),
                av(0xF6D5CD, 0x91392E),
                av(0xDDEAC9, 0x405B1B),
                av(0xE8D6EF, 0x653A7D),
                av(0xF1E4B9, 0x6B5410),
                av(0xD5E3E8, 0x355663),
            ],
        },
        // 宣纸 · 米白. Warm paper with a deeper jade accent; muted text is
        // darkened relative to the old palette to stay legible on cream.
        ThemeChoice::Paper => Palette {
            bg: hex(0xF1ECE2),
            sidebar: hex(0xEAE3D6),
            topbar: hex(0xEAE3D6),
            surface: hex(0xFBF8F1),
            surface_alt: hex(0xEDE6D9),
            surface_hover: hex(0xE5DCCB),
            surface_active: hex(0xD7CBB8),
            border: hex(0xDCD1BF),
            border_strong: hex(0xBFB19B),
            text: hex(0x271F18),
            muted: hex(0x625445),
            faint: hex(0x6B5D4D),
            accent: hex(0x1D5E55),
            accent_hover: hex(0x164D45),
            accent_pressed: hex(0x113F39),
            accent_text: hex(0xFCF7EB),
            accent_soft: hex(0xC9DDCC),
            ok: hex(0x2B6B4D),
            ok_soft: hex(0xE3EBDD),
            warn: hex(0x8C5B12),
            warn_soft: hex(0xF3E6CD),
            danger: hex(0xA23E45),
            danger_text: hex(0xFFF9F0),
            danger_soft: hex(0xF4E0DB),
            input_bg: hex(0xFEFCF8),
            input_border: hex(0xCDBFAB),
            bubble_in: hex(0xFCF9F2),
            bubble_out: hex(0x225C50),
            bubble_out_text: hex(0xFCF5E8),
            bubble_out_muted: hex(0xC8D9CE),
            overlay: hex(0xF8F4EB),
            titlebar_bg: hex(0xE6DED0),
            titlebar_text: hex(0x514538),
            avatars: [
                av(0xCBE5D9, 0x145247),
                av(0xD0E1E9, 0x234F68),
                av(0xEFD7B5, 0x6E4414),
                av(0xF1D0C3, 0x893A2D),
                av(0xE0E5C2, 0x4A591B),
                av(0xE8D3DB, 0x6A3B53),
                av(0xEFE0A9, 0x655010),
                av(0xE3D6C4, 0x524638),
            ],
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
    Calendar,
    ChevronDown,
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
                p.accent_pressed
            } else if hovered {
                p.accent_hover
            } else {
                p.accent
            },
            Stroke::NONE,
            p.accent_text,
        ),
        ButtonKind::Secondary => (
            if pressed {
                p.surface_active
            } else if hovered {
                p.surface_hover
            } else {
                p.surface
            },
            Stroke::new(1.0, if hovered || pressed { p.border_strong } else { p.border }),
            p.text,
        ),
        ButtonKind::Danger => (
            if pressed {
                p.danger.gamma_multiply(0.88)
            } else if hovered {
                p.danger.gamma_multiply(1.1)
            } else {
                p.danger
            },
            Stroke::NONE,
            p.danger_text,
        ),
        ButtonKind::Ghost => (
            if pressed {
                p.surface_active
            } else if hovered {
                p.surface_hover
            } else {
                Color32::TRANSPARENT
            },
            Stroke::NONE,
            p.text,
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
    let start_x = if matches!(kind, ButtonKind::Ghost) {
        rect.left() + _pad
    } else {
        rect.center().x - content_w * 0.5
    };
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
    pill_inner(ui, p, label, selected, None)
}

pub fn pill_width(ui: &Ui, label: &str, swatch: bool) -> f32 {
    let extra = if swatch { 16.0 } else { 0.0 };
    (text_width(ui, label, 12.5) + 24.0 + extra).ceil().max(48.0)
}

/// Pill with a small colour swatch, used for theme selection.
pub fn theme_pill(ui: &mut Ui, p: &Palette, label: &str, selected: bool, swatch: Color32) -> Response {
    pill_inner(ui, p, label, selected, Some(swatch))
}

fn pill_inner(
    ui: &mut Ui,
    p: &Palette,
    label: &str,
    selected: bool,
    swatch: Option<Color32>,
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
            ui.painter()
                .circle_stroke(c, 4.0, Stroke::new(1.0, p.accent_text));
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
    let pressed = response.is_pointer_button_down_on();
    let track = if on {
        if pressed {
            p.accent_pressed
        } else if hovered {
            p.accent_hover
        } else {
            p.accent
        }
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
    fn palettes_match_open_design_solid_tokens() {
        let dark = palette(ThemeChoice::Dark);
        let light = palette(ThemeChoice::Light);
        let paper = palette(ThemeChoice::Paper);
        assert_tokens!(
            dark,
            bg => 0x0B100E,
            topbar => 0x0E1512,
            sidebar => 0x101613,
            surface => 0x16201C,
            surface_alt => 0x1C2823,
            surface_hover => 0x22312B,
            surface_active => 0x293B34,
            overlay => 0x18241F,
            input_bg => 0x0D1411,
            input_border => 0x2A3A33,
            border => 0x24332D,
            border_strong => 0x3A5046,
            titlebar_bg => 0x090D0C,
            titlebar_text => 0x98AAA1,
            text => 0xF3EFE4,
            muted => 0xB4C0B7,
            faint => 0x8FA096,
            accent_text => 0x0A1A16,
            danger_text => 0x2B0F10,
            accent => 0x8EC5B8,
            accent_hover => 0xA3D5C9,
            accent_pressed => 0x73A99D,
            accent_soft => 0x1F4038,
            bubble_in => 0x17221D,
            bubble_out => 0x215C55,
            bubble_out_text => 0xF4F1E6,
            bubble_out_muted => 0xB9D3CA,
            ok => 0x82D0A2,
            ok_soft => 0x1C352B,
            warn => 0xE5B56D,
            warn_soft => 0x3A2F1F,
            danger => 0xE9968D,
            danger_soft => 0x3A2523,
        );
        assert_tokens!(
            light,
            bg => 0xEDF2F0,
            topbar => 0xE5ECE9,
            sidebar => 0xE5ECE9,
            surface => 0xFBFCFA,
            surface_alt => 0xE9EFEC,
            surface_hover => 0xD5E2DC,
            surface_active => 0xC8DBD6,
            overlay => 0xF8FAF8,
            input_bg => 0xFFFFFF,
            input_border => 0xC3D3CD,
            border => 0xD3DEDA,
            border_strong => 0xB1C4BD,
            titlebar_bg => 0xE1EAE7,
            titlebar_text => 0x3D524C,
            text => 0x162420,
            muted => 0x455953,
            faint => 0x4F665F,
            accent_text => 0xF7FBF9,
            danger_text => 0xFFF9F2,
            accent => 0x0E6764,
            accent_hover => 0x0A5654,
            accent_pressed => 0x084846,
            accent_soft => 0xCBE4DE,
            bubble_in => 0xFCFDFB,
            bubble_out => 0x14615D,
            bubble_out_text => 0xF7F5EB,
            bubble_out_muted => 0xC4DEDA,
            ok => 0x1A7652,
            ok_soft => 0xDDF0E5,
            warn => 0x945C10,
            warn_soft => 0xF6EAD3,
            danger => 0xAE3F4B,
            danger_soft => 0xF7E2E1,
        );
        assert_tokens!(
            paper,
            bg => 0xF1ECE2,
            topbar => 0xEAE3D6,
            sidebar => 0xEAE3D6,
            surface => 0xFBF8F1,
            surface_alt => 0xEDE6D9,
            surface_hover => 0xE5DCCB,
            surface_active => 0xD7CBB8,
            overlay => 0xF8F4EB,
            input_bg => 0xFEFCF8,
            input_border => 0xCDBFAB,
            border => 0xDCD1BF,
            border_strong => 0xBFB19B,
            titlebar_bg => 0xE6DED0,
            titlebar_text => 0x514538,
            text => 0x271F18,
            muted => 0x625445,
            faint => 0x6B5D4D,
            accent_text => 0xFCF7EB,
            danger_text => 0xFFF9F0,
            accent => 0x1D5E55,
            accent_hover => 0x164D45,
            accent_pressed => 0x113F39,
            accent_soft => 0xC9DDCC,
            bubble_in => 0xFCF9F2,
            bubble_out => 0x225C50,
            bubble_out_text => 0xFCF5E8,
            bubble_out_muted => 0xC8D9CE,
            ok => 0x2B6B4D,
            ok_soft => 0xE3EBDD,
            warn => 0x8C5B12,
            warn_soft => 0xF3E6CD,
            danger => 0xA23E45,
            danger_soft => 0xF4E0DB,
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
            (dark, [(0x1A443E, 0x9CD8CC), (0x203D56, 0xA9CBE8), (0x46351F, 0xEFCB92), (0x482B29, 0xF1B6A6), (0x2E4228, 0xBDD6A0), (0x3B2E4A, 0xD5BCE8), (0x42381E, 0xEAD391), (0x2B3D42, 0xBCCED4)]),
            (light, [(0xC9E8DF, 0x0B5C55), (0xCDE2F3, 0x184B77), (0xF3DDBB, 0x754812), (0xF6D5CD, 0x91392E), (0xDDEAC9, 0x405B1B), (0xE8D6EF, 0x653A7D), (0xF1E4B9, 0x6B5410), (0xD5E3E8, 0x355663)]),
            (paper, [(0xCBE5D9, 0x145247), (0xD0E1E9, 0x234F68), (0xEFD7B5, 0x6E4414), (0xF1D0C3, 0x893A2D), (0xE0E5C2, 0x4A591B), (0xE8D3DB, 0x6A3B53), (0xEFE0A9, 0x655010), (0xE3D6C4, 0x524638)]),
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
    fn light_highlight_states_stay_distinct_from_normal_surfaces() {
        let p = palette(ThemeChoice::Light);
        assert_ne!(p.surface_hover, p.surface_alt);
        assert_ne!(p.surface_active, p.surface_hover);
        assert!(relative_luminance(p.surface_hover) < relative_luminance(p.surface_alt));
        assert!(relative_luminance(p.surface_active) < relative_luminance(p.surface_hover));
    }
}
