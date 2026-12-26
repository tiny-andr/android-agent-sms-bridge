//! Painted pages for the native shell. Everything here talks to the same
//! controller/query API as before; only presentation changed.

use super::design::{self, ButtonKind, Icon, Palette};
use super::motion;
use super::*;
use eframe::egui::text::LayoutJob;
use eframe::egui::{
    self, Align, CornerRadius, Layout, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2,
};
use std::collections::HashMap;

/// Sliding selection pill state for one sidebar group (views, devices, SIMs).
pub(super) struct SidebarPill {
    key: String,
    from_y: f32,
    to_y: f32,
    started_at: f64,
}

impl SidebarPill {
    fn new(key: &str, y: f32) -> Self {
        Self {
            key: key.to_string(),
            from_y: y,
            to_y: y,
            started_at: f64::NEG_INFINITY,
        }
    }

    fn progress(&self, now: f64, duration: f32) -> f32 {
        if duration <= 0.0 || self.started_at <= -1.0e8 {
            return 1.0;
        }
        motion::ease_out(((now - self.started_at) as f32 / duration).clamp(0.0, 1.0))
    }

    fn value_at(&self, now: f64, duration: f32) -> f32 {
        motion::mix(self.from_y, self.to_y, self.progress(now, duration))
    }

    /// Follows `key`'s row at `target_y`: glides when the selection moves to
    /// another row, and snaps when the same row merely scrolled or resized.
    /// Returns `(top_y, still_animating)`.
    fn follow(&mut self, key: &str, target_y: f32, now: f64, duration: f32) -> (f32, bool) {
        if self.key != key {
            let current = self.value_at(now, duration);
            self.key.clear();
            self.key.push_str(key);
            self.from_y = current;
            self.to_y = target_y;
            self.started_at = now;
        } else if duration <= 0.0 || (self.to_y - target_y).abs() > 0.01 {
            self.from_y = target_y;
            self.to_y = target_y;
            self.started_at = f64::NEG_INFINITY;
        }
        let progress = self.progress(now, duration);
        let y = motion::mix(self.from_y, self.to_y, progress);
        (y, progress < 1.0)
    }
}

/// Per-frame sidebar geometry: row rectangles keyed by selection key, plus
/// the three animated pills.
#[derive(Default)]
pub(super) struct SidebarMotion {
    rows: HashMap<String, Rect>,
    pills: HashMap<&'static str, SidebarPill>,
}

const SIDEBAR_ROW_HEIGHT: f32 = 38.0;
const SIDEBAR_ROW_HEIGHT_COMPACT: f32 = 40.0;
const SIDEBAR_WIDTH_MIN: f32 = 200.0;
const SIDEBAR_WIDTH_MAX: f32 = 340.0;

#[derive(Debug, Clone, Copy, PartialEq)]
struct SidebarSizing {
    resizable: bool,
    width: f32,
    min: f32,
    max: f32,
}

fn sidebar_sizing(compact: bool) -> SidebarSizing {
    if compact {
        // The icon-only rail has a fixed width; it is not a resize handle.
        let width = design::sidebar_width(true);
        SidebarSizing {
            resizable: false,
            width,
            min: width,
            max: width,
        }
    } else {
        SidebarSizing {
            resizable: true,
            width: design::sidebar_width(false),
            min: SIDEBAR_WIDTH_MIN,
            max: SIDEBAR_WIDTH_MAX,
        }
    }
}

fn sidebar_panel(compact: bool) -> egui::Panel {
    let sizing = sidebar_sizing(compact);
    let panel = egui::Panel::left("native-sidebar").resizable(sizing.resizable);
    if compact {
        panel.exact_size(sizing.width)
    } else {
        panel
            .default_size(sizing.width)
            .size_range(sizing.min..=sizing.max)
    }
}

impl NativeApp {
    pub(super) fn header(&mut self, ui: &mut Ui, action: &mut Option<UiAction>) {
        let p = self.palette();
        let compact = design::compact_shell(ui.ctx().viewport_rect().width());
        let version = self
            .snapshot
            .pointer("/app/version")
            .and_then(Value::as_str)
            .unwrap_or(env!("CARGO_PKG_VERSION"))
            .to_string();
        let mut appearance_rect: Option<Rect> = None;
        let mut toggle_appearance = false;

        let bar = egui::Panel::top("native-header")
            .exact_size(56.0)
            .frame(
                egui::Frame::new()
                    .fill(p.topbar)
                    .inner_margin(egui::Margin::symmetric(if compact { 12 } else { 18 }, 0)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;

                    let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
                    ui.painter().rect_filled(icon_rect, 9.0, p.accent);
                    design::paint_icon(
                        ui.painter(),
                        Rect::from_center_size(icon_rect.center(), Vec2::splat(17.0)),
                        Icon::Message,
                        p.accent_text,
                        1.7,
                    );
                    ui.add(egui::Label::new(
                        RichText::new(WINDOW_TITLE).size(15.5).color(p.text),
                    ));

                    if !compact {
                        let _ = version_badge(ui, &p, &version);
                        ui.add_space(4.0);
                        let (divider, _) =
                            ui.allocate_exact_size(Vec2::new(1.0, 18.0), Sense::hover());
                        ui.painter().rect_filled(divider, 0.0, p.border);
                        ui.add_space(4.0);

                        let sync = &self.snapshot["sync"];
                        if sync["running"].as_bool().unwrap_or(false) {
                            ui.add(egui::Spinner::new().size(13.0).color(p.accent));
                            ui.add(egui::Label::new(
                                RichText::new(tr("同步中…")).size(12.0).color(p.muted),
                            ));
                        } else {
                            let last_at = sync["lastAt"].as_i64().unwrap_or(0);
                            let (dot_area, _) =
                                ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                            ui.painter().circle_filled(
                                dot_area.center(),
                                3.5,
                                if last_at > 0 { p.ok } else { p.faint },
                            );
                            let text = if last_at > 0 {
                                format!("{} {}", tr("上次同步"), short_time(last_at))
                            } else {
                                tr("尚未同步")
                            };
                            ui.add(egui::Label::new(
                                RichText::new(text).size(12.0).color(p.muted),
                            ));
                        }
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if design::button_with_icon(
                            ui,
                            &p,
                            Icon::Plus,
                            &tr("配对手机"),
                            ButtonKind::Primary,
                        )
                        .clicked()
                        {
                            *action = Some(UiAction::OpenAddPhone);
                        }
                        let sync_tip = tr("立即同步全部");
                        if compact {
                            if design::icon_button(ui, &p, Icon::Sync, &sync_tip, false).clicked() {
                                *action = Some(UiAction::SyncAll);
                            }
                            let palette_tip = tr("外观主题");
                            let response = design::icon_button(
                                ui,
                                &p,
                                Icon::Palette,
                                &palette_tip,
                                self.appearance_open,
                            );
                            appearance_rect = Some(response.rect);
                            if response.clicked() {
                                toggle_appearance = true;
                            }
                        } else {
                            if design::button_with_icon(
                                ui,
                                &p,
                                Icon::Sync,
                                &sync_tip,
                                ButtonKind::Secondary,
                            )
                            .clicked()
                            {
                                *action = Some(UiAction::SyncAll);
                            }
                            let appearance_label =
                                tl("外观", "Appearance", "外観");
                            let response = design::button_with_icon(
                                ui,
                                &p,
                                Icon::Palette,
                                &appearance_label,
                                ButtonKind::Secondary,
                            );
                            appearance_rect = Some(response.rect);
                            if response.clicked() {
                                toggle_appearance = true;
                            }
                        }
                    });
                });
            });

        let bar_rect = bar.response.rect;
        ui.painter().line_segment(
            [
                Pos2::new(bar_rect.left(), bar_rect.bottom() - 0.5),
                Pos2::new(bar_rect.right(), bar_rect.bottom() - 0.5),
            ],
            Stroke::new(1.0, p.border),
        );

        if toggle_appearance {
            self.appearance_open = !self.appearance_open;
        }
        // Called every frame so the popover also animates out when closing.
        let appear = ui.ctx().animate_bool_with_time_and_easing(
            egui::Id::unique("native-appearance-motion"),
            self.appearance_open,
            motion::t(motion::BASE),
            motion::ease_out,
        );
        if appear <= 0.001 {
            return;
        }
        let close = appearance_popover(
            ui.ctx(),
            appearance_rect.unwrap_or(bar_rect),
            &p,
            self.theme,
            self.ui_scale,
            appear,
            self.appearance_open,
            action,
        );
        if close {
            self.appearance_open = false;
        }
    }

    pub(super) fn sidebar(&mut self, ui: &mut Ui, action: &mut Option<UiAction>) {
        let p = self.palette();
        let compact = design::compact_shell(ui.ctx().viewport_rect().width());
        let phones = phone_entries(&self.snapshot);
        let mode_selected = format!("mode:{}", self.filter.mode.key());
        let device_selected = self
            .filter
            .phone_id
            .as_deref()
            .map(|id| format!("phone:{id}"))
            .unwrap_or_else(|| "phone:all".to_string());
        let sim_selected = self
            .filter
            .sim
            .as_deref()
            .map(|key| format!("sim:{key}"))
            .unwrap_or_else(|| "sim:all".to_string());
        let panel = sidebar_panel(compact)
            .frame(
                egui::Frame::new()
                    .fill(p.sidebar)
                    .inner_margin(egui::Margin::symmetric(if compact { 8 } else { 12 }, 10)),
            )
            .show(ui, |ui| {
                // Reserve the footer from its real content height (rows plus
                // any wrapped error feedback), so a long message cannot push
                // navigation actions below the panel edge.
                egui::Panel::bottom("native-sidebar-footer")
                    .frame(egui::Frame::NONE)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.add_space(4.0);
                        let (line, _) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 1.0),
                            Sense::hover(),
                        );
                        ui.painter().rect_filled(line, 0.0, p.border);
                        ui.add_space(6.0);
                        let mut footer_rows = HashMap::new();
                        for (icon, label, nav_action) in [
                            (Icon::Settings, tr("设置"), UiAction::OpenSettings),
                            (Icon::Devices, tr("设备管理"), UiAction::OpenDevices),
                        ] {
                            if sidebar_row(
                                ui,
                                &p,
                                icon,
                                &label,
                                None,
                                false,
                                compact,
                                &label,
                                None,
                                &mut footer_rows,
                            ) {
                                *action = Some(nav_action);
                            }
                        }

                        if let Some(error) = &self.last_error {
                            ui.add_space(4.0);
                            if compact {
                                let (area, _) = ui.allocate_exact_size(
                                    Vec2::splat(30.0),
                                    Sense::hover(),
                                );
                                design::paint_icon(
                                    ui.painter(),
                                    Rect::from_center_size(area.center(), Vec2::splat(16.0)),
                                    Icon::Warn,
                                    p.danger,
                                    1.6,
                                );
                                let warning = ui.interact(
                                    area,
                                    ui.scope_id().with("native-sidebar-warning"),
                                    Sense::hover(),
                                );
                                warning.widget_info(|| {
                                    egui::WidgetInfo::labeled(egui::Role::Alert, true, error)
                                });
                                design::mark_live(ui, warning.id, true);
                                warning.on_hover_text(error);
                            } else {
                                egui::Frame::new()
                                    .fill(p.danger_soft)
                                    .corner_radius(9.0)
                                    .inner_margin(egui::Margin::symmetric(10, 8))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width().max(60.0));
                                        let error_label =
                                            design::wrapped_label(ui, &p, error, 11.5, p.danger);
                                        design::mark_live(ui, error_label.id, true);
                                    });
                            }
                        }
                    });

                self.sidebar_motion.rows.clear();
                egui::ScrollArea::vertical()
                    .id_salt("native-sidebar-body")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        // Reserve the selection pills behind the rows: each
                        // placeholder is filled in after the rows are laid out,
                        // so the pill uses this frame's geometry while still
                        // painting underneath the row content.
                        let mut pill_slots: Vec<(egui::layers::ShapeIdx, &'static str, &str)> =
                            Vec::new();
                        for (group, key) in [
                            ("mode", mode_selected.as_str()),
                            ("device", device_selected.as_str()),
                            ("sim", sim_selected.as_str()),
                        ] {
                            pill_slots.push((ui.painter().add(egui::Shape::Noop), group, key));
                        }

                        if !compact {
                            sidebar_section_label(ui, &p, &tr("视图"));
                        }
                        for mode in ViewMode::ALL_MODES {
                            let label = i18n::t(mode_label(mode), &[]);
                            let count = self.counts.for_mode(mode).to_string();
                            let tip = format!("{label} · {count}");
                            let key = format!("mode:{}", mode.key());
                            if sidebar_row(
                                ui,
                                &p,
                                mode_icon(mode),
                                &label,
                                Some(&count),
                                self.filter.mode == mode,
                                compact,
                                &tip,
                                Some(&key),
                                &mut self.sidebar_motion.rows,
                            ) {
                                *action = Some(UiAction::SetMode(mode));
                            }
                        }

                        if compact {
                            sidebar_compact_gap(ui, &p);
                        } else {
                            ui.add_space(2.0);
                            sidebar_section_label(ui, &p, &tr("设备"));
                        }
                        let all_devices = tr("全部设备");
                        if sidebar_row(
                            ui,
                            &p,
                            Icon::Devices,
                            &all_devices,
                            None,
                            self.filter.phone_id.is_none(),
                            compact,
                            &all_devices,
                            Some("phone:all"),
                            &mut self.sidebar_motion.rows,
                        ) {
                            *action = Some(UiAction::SetPhone(None));
                        }
                        for (id, name) in &phones {
                            let selected = self.filter.phone_id.as_deref() == Some(id.as_str());
                            let key = format!("phone:{id}");
                            if sidebar_row(
                                ui,
                                &p,
                                Icon::Phone,
                                name,
                                None,
                                selected,
                                compact,
                                name,
                                Some(&key),
                                &mut self.sidebar_motion.rows,
                            ) {
                                *action = Some(UiAction::SetPhone(Some(id.clone())));
                            }
                        }

                        if compact {
                            sidebar_compact_gap(ui, &p);
                        } else {
                            ui.add_space(2.0);
                            sidebar_section_label(
                                ui,
                                &p,
                                &tl("SIM 卡", "SIM cards", "SIM カード"),
                            );
                        }
                        let all_sims = tr("全部卡");
                        if sidebar_row(
                            ui,
                            &p,
                            Icon::Sim,
                            &all_sims,
                            None,
                            self.filter.sim.is_none(),
                            compact,
                            &all_sims,
                            Some("sim:all"),
                            &mut self.sidebar_motion.rows,
                        ) {
                            *action = Some(UiAction::SetSim(None));
                        }
                        for sim in &self.sims {
                            let label = sim_label(sim);
                            let selected = self.filter.sim.as_deref() == Some(sim.key.as_str());
                            let key = format!("sim:{}", sim.key);
                            if sidebar_row(
                                ui,
                                &p,
                                Icon::Sim,
                                &label,
                                None,
                                selected,
                                compact,
                                &label,
                                Some(&key),
                                &mut self.sidebar_motion.rows,
                            ) {
                                *action = Some(UiAction::SetSim(Some(sim.key.clone())));
                            }
                        }

                        // Fill the reserved pill slots with the current
                        // selection rectangles, gliding between rows.
                        let now = ui.ctx().input(|i| i.time);
                        let duration = motion::t(motion::BASE);
                        for (slot, group, key) in pill_slots {
                            let Some(target) =
                                self.sidebar_motion.rows.get(key).copied()
                            else {
                                continue;
                            };
                            let pill = self
                                .sidebar_motion
                                .pills
                                .entry(group)
                                .or_insert_with(|| SidebarPill::new(key, target.top()));
                            let (y, animating) = pill.follow(key, target.top(), now, duration);
                            if animating {
                                ui.ctx().request_repaint();
                            }
                            let pill_rect =
                                Rect::from_min_size(Pos2::new(target.left(), y), target.size());
                            ui.painter().set(
                                slot,
                                egui::Shape::rect_filled(pill_rect, 10.0, p.accent_soft),
                            );
                        }
                    });
            });

        let rect = panel.response.rect;
        ui.painter().rect_filled(
            Rect::from_min_max(
                Pos2::new(rect.right() - 1.0, rect.top()),
                Pos2::new(rect.right(), rect.bottom()),
            ),
            0.0,
            p.border,
        );
    }

    pub(super) fn central(
        &mut self,
        ui: &mut Ui,
        action: &mut Option<UiAction>,
        from_dx: f32,
    ) {
        if let Some(address) = self.filter.address.clone() {
            self.detail_ui(ui, &address, action);
        } else {
            self.conversation_list_ui(ui, action, from_dx);
        }
    }

    pub(super) fn conversation_list_ui(
        &mut self,
        ui: &mut Ui,
        action: &mut Option<UiAction>,
        from_dx: f32,
    ) {
        let p = self.palette();
        let available = ui.available_width();
        let selected_range = self.filter.date_range;
        let range_open = self.date_range_open;
        let range_width = date_range_button_width(ui);
        let meta = conversation_counts(
            selected_range,
            self.conversation_total,
            self.counts.for_mode(self.filter.mode),
        );
        let meta_width = design::text_width(ui, &meta, 12.0);
        let range_gap = 10.0;
        // Keep room for the search floor, the date selector and the summary;
        // drop the summary first on a narrow shell, never the controls.
        let meta_block = 20.0 + meta_width + 8.0;
        let show_meta = available
            >= 20.0 + 180.0 + range_gap + range_width + meta_block;
        let search_width = (available
            - 20.0
            - range_gap
            - range_width
            - if show_meta { meta_block } else { 0.0 })
            .clamp(180.0, 420.0);
        let mut toggle_date_range = false;
        let mut date_anchor = None;
        let range_motion = ui.ctx().animate_bool_with_time_and_easing(
            egui::Id::unique("native-date-range-motion"),
            range_open,
            motion::t(motion::BASE),
            motion::ease_out,
        );

        let bar = ui.allocate_ui_with_layout(
            Vec2::new(available, 64.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(20.0);
                let (changed, cleared) = search_field(ui, &p, &mut self.query_text, search_width);
                if changed {
                    *action = Some(UiAction::SetQuery(self.query_text.trim().to_string()));
                }
                if cleared {
                    *action = Some(UiAction::SetQuery(String::new()));
                }
                ui.add_space(range_gap);
                let picker = date_range_button(
                    ui,
                    &p,
                    selected_range,
                    range_open,
                    range_width,
                    range_motion,
                );
                date_anchor = Some(picker.rect);
                if picker.clicked() {
                    toggle_date_range = true;
                }
                if show_meta {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(20.0);
                        ui.add(egui::Label::new(
                            RichText::new(&meta).size(12.0).color(p.muted),
                        ));
                    });
                }
            },
        );
        let bar_rect = bar.response.rect;
        ui.painter().line_segment(
            [
                Pos2::new(bar_rect.left(), bar_rect.bottom() - 0.5),
                Pos2::new(bar_rect.right(), bar_rect.bottom() - 0.5),
            ],
            Stroke::new(1.0, p.border),
        );
        if toggle_date_range {
            self.date_range_open = !self.date_range_open;
        }
        if range_motion > 0.001 {
            if let Some(anchor) = date_anchor {
                if date_range_popover(
                    ui.ctx(),
                    anchor,
                    &p,
                    selected_range,
                    range_motion,
                    self.date_range_open,
                    action,
                ) {
                    self.date_range_open = false;
                }
            }
        }

        if self.conversation_total == 0 {
            if self.filter.date_range != DateRange::All {
                let mut wider = self.filter.clone();
                wider.date_range = DateRange::All;
                if self.controller.query_page(&wider, 0, 0).total > 0 {
                    self.scroll_top = false;
                    if let Some(chosen) =
                        paint_date_range_empty(ui, &p, self.filter.date_range)
                    {
                        *action = Some(chosen);
                    }
                    return;
                }
            }
            paint_empty_state(ui, &p, Icon::Inbox, &tr("没有匹配的短信"));
            return;
        }

        let rows = &self.conversations;
        let count = rows.len().min(self.conversation_total);
        let note = if self.conversation_total > rows.len() {
            Some(truncation_note(rows.len(), self.conversation_total))
        } else {
            None
        };
        if let Some(note) = &note {
            // Anchor the truncation note to the bottom edge before the list
            // takes the remaining height; no fixed reserve to guess.
            egui::Panel::bottom("native-conversations-note")
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.add_space(16.0);
                        ui.add(egui::Label::new(
                            RichText::new(note).size(11.5).color(p.faint),
                        ));
                    });
                });
        }
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt("native-conversations")
            .auto_shrink([false, false]);
        if self.scroll_top {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        let arrived_at = self.central_started_at;
        scroll.show_rows(ui, CONVERSATION_ROW_HEIGHT, count, |ui, range| {
            let now = ui.ctx().input(|i| i.time);
            let duration = motion::t(motion::SLOW);
            for index in range.clone() {
                let row = &rows[index];
                let (rect, response) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), CONVERSATION_ROW_HEIGHT),
                    Sense::click(),
                );
                let hover = ui.ctx().animate_bool_with_time_and_easing(
                    response.id.with("hover"),
                    response.hovered(),
                    motion::t(motion::FAST),
                    motion::ease_out,
                );
                let order = index.saturating_sub(range.start);
                let arrive =
                    motion::item_eased(now, arrived_at, duration, order, motion::ease_out_quint);
                paint_conversation_row(
                    ui,
                    &p,
                    row,
                    rect,
                    hover,
                    from_dx * (1.0 - arrive),
                    arrive,
                );
                // Each row opens one conversation. Expose the sender as the
                // button name and the visible preview/time/unread badge as its
                // description instead of leaving the painted row anonymous.
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::Role::Button,
                        ui.is_enabled(),
                        &row.address,
                    )
                });
                let time = short_time(row.last_date);
                let preview = preview(&row.last_body, 180);
                let mut description = time;
                if row.unread > 0 {
                    description.push_str(&format!(" · {} {}", row.unread, tr("未读")));
                }
                if !preview.is_empty() {
                    description.push_str(" · ");
                    description.push_str(&preview);
                }
                ui.ctx()
                    .accesskit_node_builder(response.id, |node| {
                        node.set_description(description.as_str());
                    });
                if response.has_focus() {
                    design::paint_focus_ring(ui, rect.shrink(2.0), 12.0, p.accent);
                }
                let clicked = response.clicked();
                if clicked {
                    response.request_focus();
                }
                let _ = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                if clicked {
                    *action = Some(UiAction::OpenConversation(row.address.clone()));
                }
            }
        });
        self.scroll_top = false;
    }

    pub(super) fn detail_ui(
        &mut self,
        ui: &mut Ui,
        address: &str,
        action: &mut Option<UiAction>,
    ) {
        let p = self.palette();
        let bar = ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), 68.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.add_space(18.0);
                let back_label = tl("返回", "Back", "戻る");
                if design::button_with_icon(
                    ui,
                    &p,
                    Icon::Back,
                    &back_label,
                    ButtonKind::Secondary,
                )
                .clicked()
                {
                    *action = Some(UiAction::BackToList);
                }
                let (avatar_rect, _) =
                    ui.allocate_exact_size(Vec2::splat(38.0), Sense::hover());
            design::avatar(ui.painter(), &p, avatar_rect.center(), 19.0, address);
                let hint = tr("右键可复制短信");
                let hint_width = design::text_width(ui, &hint, 11.5);
                let remaining = (ui.available_width() - 18.0 - hint_width - 16.0).max(80.0);
                let (info, _) =
                    ui.allocate_exact_size(Vec2::new(remaining, 46.0), Sense::hover());
                design::paint_text(
                    ui.painter(),
                    Rect::from_min_max(
                        Pos2::new(info.left(), info.top() + 6.0),
                        Pos2::new(info.right(), info.top() + 26.0),
                    ),
                    address,
                    15.5,
                    p.text,
                    Align::Min,
                );
                let n = self.detail_total.to_string();
                let meta = i18n::t("{n} 条", &[("n", &n)]);
                design::paint_text(
                    ui.painter(),
                    Rect::from_min_max(
                        Pos2::new(info.left(), info.top() + 25.0),
                        Pos2::new(info.right(), info.top() + 42.0),
                    ),
                    &meta,
                    12.0,
                    p.muted,
                    Align::Min,
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(18.0);
                    ui.add(egui::Label::new(
                        RichText::new(&hint).size(11.5).color(p.faint),
                    ));
                });
            },
        );
        let bar_rect = bar.response.rect;
        ui.painter().line_segment(
            [
                Pos2::new(bar_rect.left(), bar_rect.bottom() - 0.5),
                Pos2::new(bar_rect.right(), bar_rect.bottom() - 0.5),
            ],
            Stroke::new(1.0, p.border),
        );

        if self.detail_total == 0 {
            self.scroll_top = false;
            paint_empty_state(ui, &p, Icon::Inbox, &tr("没有匹配的短信"));
            return;
        }

        let controller = self.controller.clone();
        let filter = self.filter.clone();
        let total = self.detail_total;
        let mut layout = std::mem::take(&mut self.message_layout);
        let reset_thread = layout.begin(message_filter_signature(&filter), total);
        if reset_thread {
            ui.memory_mut(|memory| memory.surrender_focus(ui.id()));
        }
        let mut pending: Option<UiAction> = None;
        let arrived_at = self.central_started_at;
        let mut scroll = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .max_height(ui.available_height())
            .id_salt("native-message-detail");
        if self.scroll_top {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        scroll.show_viewport(ui, |ui, viewport| {
            let row_width = ui.available_width();
            layout.retarget_width(message_width_key(row_width));
            let painter = ui.painter().clone();
            layout.fill(
                &controller,
                &filter,
                &painter,
                &p,
                row_width,
                MESSAGE_MEASURE_CHUNK,
            );
            if layout.has_pending() {
                // Keep frames coming until the width-changed rows are all
                // measured; otherwise a large thread would sit on stale
                // estimates until the next pointer or keyboard event.
                ui.ctx().request_repaint();
            }

            let (start, end, start_y) = layout.visible_range(viewport.min.y, viewport.max.y);
            ui.set_height(layout.total_height());
            if end <= start {
                return;
            }

            // Newest messages sit at the top, matching the conversation list
            // and `query_page`. One extra newer row gives the day-boundary
            // check its previous message.
            let page_offset = start.saturating_sub(1);
            let page = controller.query_page(&filter, page_offset, end - page_offset);
            let mut rows: Vec<&Value> = page.rows.iter().collect();
            let mut previous_day = None;
            if start > 0 && !rows.is_empty() {
                if let Some(newer) = rows.first() {
                    previous_day = Some(day_key(
                        newer.get("date").and_then(Value::as_i64).unwrap_or(0),
                    ));
                }
                rows.remove(0);
            }

            struct Placed<'a> {
                index: usize,
                row: &'a Value,
                date: i64,
                show_day: bool,
                height: f32,
                outgoing: bool,
                geometry: MessageRowGeometry,
            }
            let mut placed: Vec<Placed<'_>> = Vec::with_capacity(rows.len());
            for (offset, row) in rows.iter().enumerate().take(end - start) {
                let row: &Value = row;
                let date = row.get("date").and_then(Value::as_i64).unwrap_or(0);
                let today = day_key(date);
                let show_day = previous_day != Some(today);
                let outgoing = row.get("type").and_then(Value::as_str) == Some("sent");
                let body_text = message_body_text(
                    row.get("body").and_then(Value::as_str).unwrap_or(""),
                );
                let geometry = message_row_geometry(&painter, &p, row_width, &body_text, outgoing, date);
                let height = geometry.row_height(show_day);
                layout.set_height(start + offset, height);
                placed.push(Placed {
                    index: start + offset,
                    row,
                    date,
                    show_day,
                    height,
                    outgoing,
                    geometry,
                });
                previous_day = Some(today);
            }

            let top = ui.max_rect().top() + start_y;
            let bottom = top + placed.iter().map(|item| item.height).sum::<f32>();
            let rect = Rect::from_x_y_ranges(ui.max_rect().x_range(), top..=bottom);
            let now = ui.ctx().input(|i| i.time);
            let arrive_duration = motion::t(motion::SLOW);
            ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |viewport_ui| {
                viewport_ui.skip_ahead_auto_ids(start);
                for item in &placed {
                    let (row_rect, response) = viewport_ui.allocate_exact_size(
                        Vec2::new(row_width, item.height),
                        Sense::hover(),
                    );
                    // Messages arrive from their own side of the thread
                    // (incoming from the left, sent from the right) in a short
                    // stagger, so opening a conversation reads as "unfolding"
                    // rather than a hard cut.
                    let arrive = motion::item_eased(
                        now,
                        arrived_at,
                        arrive_duration,
                        item.index,
                        motion::ease_out_quint,
                    );
                    let side_dx = if item.outgoing { 10.0 } else { -10.0 };
                    let paint_rect = row_rect.translate(Vec2::new(
                        side_dx * (1.0 - arrive),
                        8.0 * (1.0 - arrive),
                    ));
                    let mut bubble_painter = viewport_ui.painter().clone();
                    bubble_painter.multiply_opacity(arrive);
                    let bubble = paint_message_row(
                        &bubble_painter,
                        &p,
                        paint_rect,
                        &item.geometry,
                        item.outgoing,
                        item.date,
                        item.show_day,
                    );
                    let base_opacity = viewport_ui.opacity();
                    viewport_ui.multiply_opacity(arrive);
                    let selection = message_body_selection(
                        viewport_ui, bubble, item.index, &item.geometry, &p,
                        item.outgoing, item.row, &response, address,
                    );
                    viewport_ui.set_opacity(base_opacity);
                    if let Some(chosen) = selection.action {
                        pending = Some(chosen);
                    }
                }
            });
        });
        if pending.is_some() && action.is_none() {
            *action = pending;
        }
        self.message_layout = layout;
        self.scroll_top = false;
    }

    pub(super) fn subpage_bar(
        &self,
        ui: &mut Ui,
        title: &str,
        action: &mut Option<UiAction>,
        appear: f32,
    ) {
        let p = self.palette();
        let bar = egui::Panel::top("native-subpage-bar")
            .exact_size(58.0)
            .frame(
                egui::Frame::new()
                    .fill(p.topbar)
                    .inner_margin(egui::Margin::symmetric(20, 0)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.set_opacity(appear);
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let back_label = tl("返回", "Back", "戻る");
                    if design::button_with_icon(
                        ui,
                        &p,
                        Icon::Back,
                        &back_label,
                        ButtonKind::Secondary,
                    )
                    .clicked()
                    {
                        *action = Some(UiAction::BackToMain);
                    }
                    ui.add(egui::Label::new(
                        RichText::new(title).size(16.5).color(p.text),
                    ));
                });
            });
        let rect = bar.response.rect;
        ui.painter().line_segment(
            [
                Pos2::new(rect.left(), rect.bottom() - 0.5),
                Pos2::new(rect.right(), rect.bottom() - 0.5),
            ],
            Stroke::new(1.0, p.border),
        );
    }

    pub(super) fn settings_page(
        &mut self,
        ui: &mut Ui,
        action: &mut Option<UiAction>,
        appear: f32,
    ) {
        self.subpage_bar(ui, &tr("设置"), action, appear);
        let p = self.palette();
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
        let version = self
            .snapshot
            .pointer("/app/version")
            .and_then(Value::as_str)
            .unwrap_or(env!("CARGO_PKG_VERSION"))
            .to_string();
        let update = self.snapshot["app"]["update"].clone();
        let confirm_clear_motion = ui.ctx().animate_bool_with_time_and_easing(
            egui::Id::unique("native-confirm-clear"),
            confirm_clear,
            motion::t(motion::BASE),
            motion::ease_out,
        );

        subpage_scroll(ui, &p, 920.0, appear, |ui| {
            // Appearance: theme and display scale.
            design::card_frame(&p, 18).show(ui, |ui| {
                ui.set_width(ui.available_width());
                design::section_header(ui, &p, Icon::Palette, &tr("外观主题"));
                ui.add_space(12.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                    for choice in ThemeChoice::ALL {
                        if design::theme_pill(
                            ui,
                            &p,
                            &i18n::t(choice.label(), &[]),
                            theme == choice,
                            choice.palette().accent,
                        )
                        .clicked()
                        {
                            *action = Some(UiAction::SetTheme(choice));
                        }
                    }
                });
                design::divider(ui, &p);
                design::labeled_row(ui, &p, &tr("界面缩放"), 160.0, 42.0, |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let plus_tip = tl("放大界面", "Increase scale", "表示を拡大");
                    if design::icon_button(ui, &p, Icon::Plus, &plus_tip, false).clicked() {
                        *action = Some(UiAction::SetScale(ui_scale + 0.05));
                    }
                    let (rect, value_response) =
                        ui.allocate_exact_size(Vec2::new(72.0, 30.0), Sense::hover());
                    let value_text = format!("{} {:.0}%", tr("界面缩放"), ui_scale * 100.0);
                    value_response.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::Role::Label, true, value_text.as_str())
                    });
                    ui.painter().rect_filled(rect, 8.0, p.surface_alt);
                    design::paint_centered_text(
                        ui.painter(),
                        rect.center(),
                        &format!("{:.0}%", ui_scale * 100.0),
                        13.0,
                        p.text,
                    );
                    let minus_tip = tl("缩小界面", "Decrease scale", "表示を縮小");
                    if design::icon_button(ui, &p, Icon::Minus, &minus_tip, false).clicked() {
                        *action = Some(UiAction::SetScale(ui_scale - 0.05));
                    }
                });
            });

            ui.add_space(14.0);
            // Language.
            design::card_frame(&p, 18).show(ui, |ui| {
                ui.set_width(ui.available_width());
                design::section_header(ui, &p, Icon::Globe, &tr("语言"));
                ui.add_space(12.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                    for (value, label) in [
                        ("auto", tr("自动")),
                        ("zh", "简体中文".to_string()),
                        ("en", "English".to_string()),
                        ("ja", "日本語".to_string()),
                    ] {
                        if design::pill(ui, &p, &label, lang == value).clicked() {
                            *action = Some(UiAction::SetLanguage(value.to_string()));
                        }
                    }
                });
            });

            ui.add_space(14.0);
            // Behaviour toggles.
            design::card_frame(&p, 18).show(ui, |ui| {
                ui.set_width(ui.available_width());
                design::section_header(
                    ui,
                    &p,
                    Icon::Bell,
                    &tl("通知与启动", "Notifications & startup", "通知と起動"),
                );
                ui.add_space(8.0);
                for (index, (key, label)) in [
                    ("autoStart", "开机自动启动"),
                    ("startHidden", "启动后最小化"),
                    ("closeToTray", "关闭窗口时最小化到托盘"),
                    ("syncOnStart", "启动时自动同步"),
                    ("notifyNew", "新短信桌面通知"),
                ]
                .into_iter()
                .enumerate()
                {
                    if index > 0 {
                        design::divider(ui, &p);
                    }
                    let mut value = settings
                        .get(key)
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let before = value;
                    let visible_label = tr(label);
                    design::labeled_row(ui, &p, &visible_label, 64.0, 42.0, |ui| {
                        if design::toggle_switch(ui, &p, value, &visible_label).clicked() {
                            value = !value;
                        }
                    });
                    if value != before {
                        *action = Some(UiAction::SetSettingBool(key, value));
                    }
                }
            });

            ui.add_space(14.0);
            // Sync cadence and retention.
            design::card_frame(&p, 18).show(ui, |ui| {
                ui.set_width(ui.available_width());
                design::section_header(ui, &p, Icon::Clock, &tr("定时同步"));
                ui.add_space(12.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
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
                        if design::pill(ui, &p, &label, (current - value).abs() < 1e-6).clicked() {
                            *action =
                                Some(UiAction::SetSettingNumber("syncIntervalMin", value));
                        }
                    }
                });

                design::divider(ui, &p);
                ui.add(egui::Label::new(
                    RichText::new(tr("每次同步回溯")).size(13.0).color(p.text),
                ));
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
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
                        let accessible_name = format!("{}: {label}", tr("每次同步回溯"));
                        if design::pill_named(
                            ui,
                            &p,
                            &label,
                            (current - day).abs() < 1e-6,
                            &accessible_name,
                        )
                        .clicked()
                        {
                            *action = Some(UiAction::SetSettingNumber("pullDays", day));
                        }
                    }
                });
                ui.add_space(4.0);
                design::wrapped_label(
                    ui,
                    &p,
                    &tr("从手机读取最近多少天的短信（手机端上限 30 天）"),
                    12.0,
                    p.faint,
                );

                design::divider(ui, &p);
                ui.add(egui::Label::new(
                    RichText::new(tr("本地保留")).size(13.0).color(p.text),
                ));
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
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
                        let accessible_name = format!("{}: {label}", tr("本地保留"));
                        if design::pill_named(
                            ui,
                            &p,
                            &label,
                            (current - day).abs() < 1e-6,
                            &accessible_name,
                        )
                        .clicked()
                        {
                            *action = Some(UiAction::SetSettingNumber("keepDays", day));
                        }
                    }
                });
            });

            ui.add_space(14.0);
            // Local data.
            design::card_frame(&p, 18).show(ui, |ui| {
                ui.set_width(ui.available_width());
                design::section_header(
                    ui,
                    &p,
                    Icon::Storage,
                    &tl("数据与存储", "Data & storage", "データとストレージ"),
                );
                ui.add_space(12.0);
                let n = total.to_string();
                let info = i18n::t(
                    "本地消息 {n} 条 · 数据目录 {dir}",
                    &[("n", &n), ("dir", &data_dir)],
                );
                design::wrapped_label(ui, &p, &info, 12.5, p.muted);
                ui.add_space(12.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                    if design::button(ui, &p, &tr("数据目录"), ButtonKind::Secondary).clicked() {
                        *action = Some(UiAction::OpenDataDir);
                    }
                    if design::button(
                        ui,
                        &p,
                        &tl("查看配置文件", "View config file", "設定ファイルを表示"),
                        ButtonKind::Secondary,
                    )
                    .clicked()
                    {
                        *action = Some(UiAction::RevealConfig);
                    }
                    if design::button(ui, &p, &tr("导出 CSV"), ButtonKind::Secondary).clicked() {
                        *action = Some(UiAction::ExportCsv);
                    }
                    if design::button(ui, &p, &tr("清空本地缓存"), ButtonKind::DangerGhost)
                        .clicked()
                    {
                        *action = Some(UiAction::ClearMessages);
                    }
                });

                if confirm_clear {
                    ui.add_space(12.0);
                    ui.scope(|ui| {
                        ui.set_opacity(confirm_clear_motion);
                        egui::Frame::new()
                            .fill(p.danger_soft)
                            .corner_radius(10.0)
                            .inner_margin(egui::Margin::symmetric(14, 12))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                let prompt = design::wrapped_label(
                                    ui,
                                    &p,
                                    &tl(
                                        "确定要清空本地缓存吗？",
                                        "Clear the local cache?",
                                        "ローカルキャッシュを消去しますか？",
                                    ),
                                    13.0,
                                    p.danger,
                                );
                                design::mark_live(ui, prompt.id, true);
                                ui.add_space(10.0);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    if design::button(ui, &p, &tr("确认"), ButtonKind::Danger)
                                        .accessible_name(tl(
                                            "确认清空本地缓存",
                                            "Confirm clearing local cache",
                                            "ローカルキャッシュを消去する",
                                        ))
                                        .clicked()
                                    {
                                        *action = Some(UiAction::ConfirmClear);
                                    }
                                    if design::button(ui, &p, &tr("取消"), ButtonKind::Secondary)
                                        .accessible_name(tl(
                                            "取消清空本地缓存",
                                            "Cancel clearing local cache",
                                            "ローカルキャッシュの消去をキャンセル",
                                        ))
                                        .clicked()
                                    {
                                        *action = Some(UiAction::Reload);
                                    }
                                });
                            });
                    });
                }
            });

            ui.add_space(14.0);
            // About: the app identity card used to live on its own page.
            design::card_frame(&p, 22).show(ui, |ui| {
                ui.set_width(ui.available_width());
                design::section_header(ui, &p, Icon::Info, &tr("关于"));
                ui.add_space(12.0);
                let row_width = ui.available_width();
                ui.allocate_ui_with_layout(
                    Vec2::new(row_width, 58.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        let (icon_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(48.0), Sense::hover());
                        ui.painter().rect_filled(icon_rect, 14.0, p.accent);
                        design::paint_icon(
                            ui.painter(),
                            Rect::from_center_size(icon_rect.center(), Vec2::splat(26.0)),
                            Icon::Message,
                            p.accent_text,
                            1.7,
                        );
                        let remaining = (ui.available_width() - 18.0).max(80.0);
                        let (info, _) = ui.allocate_exact_size(
                            Vec2::new(remaining, 52.0),
                            Sense::hover(),
                        );
                        design::paint_text(
                            ui.painter(),
                            Rect::from_min_max(
                                Pos2::new(info.left(), info.top() + 2.0),
                                Pos2::new(info.right(), info.top() + 26.0),
                            ),
                            WINDOW_TITLE,
                            19.0,
                            p.text,
                            Align::Min,
                        );
                        let label = format!("v{version}");
                        let chip_width = design::text_width(ui, &label, 11.0) + 18.0;
                        let chip = Rect::from_min_size(
                            Pos2::new(info.left(), info.top() + 31.0),
                            Vec2::new(chip_width, 20.0),
                        );
                        ui.painter().rect_filled(chip, 6.0, p.surface_alt);
                        design::paint_centered_text(
                            ui.painter(),
                            chip.center(),
                            &label,
                            11.0,
                            p.muted,
                        );
                    },
                );
                ui.add_space(14.0);
                design::wrapped_label(
                    ui,
                    &p,
                    &tl(
                        "Windows SMS Bridge 是 Android SMS Bridge 的原生 Windows 客户端。",
                        "Windows SMS Bridge is the native Windows client for Android SMS Bridge.",
                        "Windows SMS Bridge は Android SMS Bridge のネイティブ Windows クライアントです。",
                    ),
                    13.2,
                    p.text,
                );
                ui.add_space(6.0);
                design::wrapped_label(
                    ui,
                    &p,
                    &tl(
                        "短信在本机处理，数据目录位于 %APPDATA%\\Windows SMS Bridge。",
                        "Messages are processed locally. The data folder is %APPDATA%\\Windows SMS Bridge.",
                        "メッセージはこの PC 上で処理されます。データフォルダーは %APPDATA%\\Windows SMS Bridge です。",
                    ),
                    12.5,
                    p.muted,
                );
            });

            ui.add_space(14.0);
            design::card_frame(&p, 18).show(ui, |ui| {
                ui.set_width(ui.available_width());
                update_card(ui, &p, &update, action);
            });
        });
    }

    pub(super) fn devices_page(
        &mut self,
        ui: &mut Ui,
        action: &mut Option<UiAction>,
        appear: f32,
    ) {
        self.subpage_bar(ui, &tr("设备管理"), action, appear);
        let p = self.palette();
        let phones = self.snapshot["phones"].clone();
        let rename_id = self.rename_id.clone();
        let confirm_delete = self.confirm_delete.clone();
        let mut rename_text = self.rename_text.clone();
        let mut focus_rename = self.focus_rename;
        let mut manual_add = false;
        let rename_label = tl("手机名称", "Phone name", "電話の名前");

        subpage_scroll(ui, &p, 920.0, appear, |ui| {
            let header_width = ui.available_width();
            ui.allocate_ui_with_layout(
                Vec2::new(header_width, 44.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.add(egui::Label::new(
                        RichText::new(tr("设备管理")).size(18.0).color(p.text),
                    ));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if design::button_with_icon(
                            ui,
                            &p,
                            Icon::Plus,
                            &tr("配对手机"),
                            ButtonKind::Primary,
                        )
                        .clicked()
                        {
                            manual_add = true;
                        }
                    });
                },
            );
            ui.add_space(10.0);

            let list = phones.as_array().cloned().unwrap_or_default();
            if list.is_empty() {
                design::card_frame(&p, 24).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.vertical_centered(|ui| {
                        ui.add_space(6.0);
                        design::badge(ui, &p, Icon::Phone, 48.0, 16.0);
                        ui.add_space(8.0);
                        ui.add(egui::Label::new(
                            RichText::new(tl(
                                "还没有配对手机",
                                "No phone paired yet",
                                "まだ携帯電話がペアリングされていません",
                            ))
                            .size(14.0)
                            .color(p.muted),
                        ));
                        ui.add_space(6.0);
                        if design::button_with_icon(
                            ui,
                            &p,
                            Icon::Plus,
                            &tr("配对手机"),
                            ButtonKind::Primary,
                        )
                        .clicked()
                        {
                            manual_add = true;
                        }
                        ui.add_space(6.0);
                    });
                });
            }

            for (index, phone) in list.iter().enumerate() {
                if index > 0 {
                    ui.add_space(14.0);
                }
                let id = phone["id"].as_str().unwrap_or("").to_string();
                let name = phone["name"].as_str().unwrap_or("").to_string();
                let url = phone["url"].as_str().unwrap_or("").to_string();
                let confirm = confirm_delete.as_deref() == Some(id.as_str());
                let confirm_motion = ui.ctx().animate_bool_with_time_and_easing(
                    egui::Id::unique(("native-confirm-delete", id.as_str())),
                    confirm,
                    motion::t(motion::BASE),
                    motion::ease_out,
                );
                design::card_frame(&p, 18).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let row_width = ui.available_width();
                    ui.allocate_ui_with_layout(
                        Vec2::new(row_width, 44.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.spacing_mut().item_spacing.x = 12.0;
                            let (badge_rect, _) =
                                ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
                            ui.painter().rect_filled(badge_rect, 12.0, p.accent_soft);
                            design::paint_icon(
                                ui.painter(),
                                Rect::from_center_size(badge_rect.center(), Vec2::splat(22.0)),
                                Icon::Phone,
                                p.accent,
                                1.7,
                            );
                            if rename_id.as_deref() == Some(id.as_str()) {
                                let input_width =
                                    (ui.available_width() - 160.0).clamp(120.0, 320.0);
                                let edit_response = design::text_input(
                                    ui,
                                    &p,
                                    &mut rename_text,
                                    input_width,
                                    "",
                                    &rename_label,
                                );
                                if focus_rename {
                                    edit_response.request_focus();
                                    focus_rename = false;
                                }
                                if design::button(
                                    ui,
                                    &p,
                                    &tl("保存", "Save", "保存"),
                                    ButtonKind::Primary,
                                )
                                .accessible_name(tl(
                                    "保存手机名称",
                                    "Save phone name",
                                    "電話の名前を保存",
                                ))
                                .clicked()
                                {
                                    *action = Some(UiAction::RenameCommit);
                                }
                                if design::button(
                                    ui,
                                    &p,
                                    &tr("取消"),
                                    ButtonKind::Secondary,
                                )
                                .accessible_name(tl(
                                    "取消重命名",
                                    "Cancel renaming",
                                    "名前の変更をキャンセル",
                                ))
                                .clicked()
                                {
                                    *action = Some(UiAction::RenameCancel);
                                }
                            } else {
                                let remaining = (ui.available_width() - 18.0).max(60.0);
                                let (info, info_response) = ui.allocate_exact_size(
                                    Vec2::new(remaining, 40.0),
                                    Sense::hover(),
                                );
                                let identity = format!("{name} · {url}");
                                info_response.widget_info(|| {
                                    egui::WidgetInfo::labeled(
                                        egui::Role::Label,
                                        true,
                                        identity.as_str(),
                                    )
                                });
                                design::paint_text(
                                    ui.painter(),
                                    Rect::from_min_max(
                                        Pos2::new(info.left(), info.top() + 2.0),
                                        Pos2::new(info.right(), info.top() + 22.0),
                                    ),
                                    &name,
                                    15.5,
                                    p.text,
                                    Align::Min,
                                );
                                design::paint_text(
                                    ui.painter(),
                                    Rect::from_min_max(
                                        Pos2::new(info.left(), info.top() + 22.0),
                                        Pos2::new(info.right(), info.top() + 40.0),
                                    ),
                                    &url,
                                    12.3,
                                    p.muted,
                                    Align::Min,
                                );
                            }
                        },
                    );

                    if let Some(error) = phone["lastError"].as_str() {
                        if !error.is_empty() {
                            ui.add_space(10.0);
                            egui::Frame::new()
                                .fill(p.danger_soft)
                                .corner_radius(9.0)
                                .inner_margin(egui::Margin::symmetric(10, 8))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        let (icon_rect, _) = ui.allocate_exact_size(
                                            Vec2::new(16.0, 18.0),
                                            Sense::hover(),
                                        );
                                        design::paint_icon(
                                            ui.painter(),
                                            Rect::from_center_size(
                                                icon_rect.center(),
                                                Vec2::splat(16.0),
                                            ),
                                            Icon::Warn,
                                            p.danger,
                                            1.5,
                                        );
                                        let error_label =
                                            design::wrapped_label(ui, &p, error, 12.2, p.danger);
                                        design::mark_live(ui, error_label.id, true);
                                    });
                                });
                        }
                    }

                    ui.add_space(12.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                        // Per-device actions repeat for every card; append the
                        // visible device name so AT can tell the buttons apart.
                        if design::button_with_icon(
                            ui,
                            &p,
                            Icon::Sync,
                            &tr("立即同步"),
                            ButtonKind::Primary,
                        )
                        .accessible_name(format!("{}: {name}", tr("立即同步")))
                        .clicked()
                        {
                            *action = Some(UiAction::SyncPhone(id.clone()));
                        }
                        if design::button(ui, &p, &tr("重命名"), ButtonKind::Secondary)
                            .accessible_name(format!("{}: {name}", tr("重命名")))
                            .clicked()
                        {
                            *action = Some(UiAction::RenameStart(id.clone()));
                        }
                        if design::button(ui, &p, &tr("测试连接"), ButtonKind::Secondary)
                            .accessible_name(format!("{}: {name}", tr("测试连接")))
                            .clicked()
                        {
                            *action = Some(UiAction::HealthCheck(id.clone()));
                        }
                        if design::button(ui, &p, &tr("重新配对"), ButtonKind::Secondary)
                            .accessible_name(format!("{}: {name}", tr("重新配对")))
                            .clicked()
                        {
                            *action = Some(UiAction::StartRepair(id.clone()));
                        }
                        if design::button(ui, &p, &tr("删除这台手机"), ButtonKind::DangerGhost)
                            .accessible_name(format!("{}: {name}", tr("删除这台手机")))
                            .clicked()
                        {
                            *action = Some(UiAction::DeletePhone(id.clone()));
                        }
                    });

                    if confirm {
                        ui.add_space(10.0);
                        ui.scope(|ui| {
                            ui.set_opacity(confirm_motion);
                            egui::Frame::new()
                                .fill(p.danger_soft)
                                .corner_radius(10.0)
                                .inner_margin(egui::Margin::symmetric(12, 10))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    let row_width = ui.available_width();
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(row_width, 34.0),
                                        Layout::left_to_right(Align::Center),
                                        |ui| {
                                            let prompt = ui.add(egui::Label::new(
                                                RichText::new(tl(
                                                    "确认删除这台手机？",
                                                    "Remove this phone?",
                                                    "この携帯電話を削除しますか？",
                                                ))
                                                .size(13.0)
                                                .color(p.danger),
                                            ));
                                            design::mark_live(ui, prompt.id, true);
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    ui.spacing_mut().item_spacing.x = 8.0;
                                                    if design::button(
                                                        ui,
                                                        &p,
                                                        &tr("取消"),
                                                        ButtonKind::Secondary,
                                                    )
                                                    .accessible_name(format!(
                                                        "{}: {name}",
                                                        tl(
                                                            "取消删除",
                                                            "Cancel removal",
                                                            "削除をキャンセル",
                                                        )
                                                    ))
                                                    .clicked()
                                                    {
                                                        *action = Some(UiAction::CancelDelete);
                                                    }
                                                    if design::button(
                                                        ui,
                                                        &p,
                                                        &tr("确认"),
                                                        ButtonKind::Danger,
                                                    )
                                                    .accessible_name(format!(
                                                        "{}: {name}",
                                                        tl(
                                                            "确认删除手机",
                                                            "Confirm removing phone",
                                                            "携帯電話の削除を確認",
                                                        )
                                                    ))
                                                    .clicked()
                                                    {
                                                        *action = Some(UiAction::ConfirmDelete);
                                                    }
                                                },
                                            );
                                        },
                                    );
                                });
                        });
                    }
                });
            }
        });

        self.rename_text = rename_text;
        self.focus_rename = focus_rename;
        if manual_add {
            self.reset_add();
            self.page = Page::AddPhone;
        }
    }

    pub(super) fn add_phone_page(
        &mut self,
        ui: &mut Ui,
        action: &mut Option<UiAction>,
        appear: f32,
    ) {
        let repairing = self.add.repairing.is_some();
        let title = if repairing {
            tr("重新配对")
        } else {
            tr("配对手机")
        };
        self.subpage_bar(ui, &title, action, appear);
        let p = self.palette();
        let hint_motion = ui.ctx().animate_bool_with_time_and_easing(
            egui::Id::unique("native-add-hint"),
            self.add.hint.is_some(),
            motion::t(motion::BASE),
            motion::ease_out,
        );

        subpage_scroll(ui, &p, 720.0, appear, |ui| {
            design::card_frame(&p, 20).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if !repairing {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                        for tab in [AddTab::Code, AddTab::Import] {
                            let label = if tab == AddTab::Code {
                                tr("配对码")
                            } else {
                                tr("已有凭据")
                            };
                            if design::pill(ui, &p, &label, self.add.tab == tab).clicked() {
                                *action = Some(UiAction::SetAddTab(tab));
                            }
                        }
                    });
                    ui.add_space(14.0);
                }

                let field_width = (ui.available_width() - 16.0).clamp(180.0, 520.0);
                let name_label = tl("名称", "Name", "名前");
                ui.add(egui::Label::new(
                    RichText::new(&name_label).size(12.3).color(p.muted),
                ));
                ui.add_space(4.0);
                let _ = design::text_input(
                    ui,
                    &p,
                    &mut self.add.name,
                    field_width,
                    "",
                    &name_label,
                );
                ui.add_space(12.0);

                let address_label = tl("地址", "Address", "アドレス");
                ui.add(egui::Label::new(
                    RichText::new(&address_label).size(12.3).color(p.muted),
                ));
                ui.add_space(4.0);
                let _ = design::text_input(
                    ui,
                    &p,
                    &mut self.add.url,
                    field_width,
                    "",
                    &address_label,
                );
                ui.add_space(12.0);

                match self.add.tab {
                    AddTab::Code => {
                        let code_label = tr("6 位配对码（5 分钟内有效）");
                        ui.add(egui::Label::new(
                            RichText::new(&code_label).size(12.3).color(p.muted),
                        ));
                        ui.add_space(4.0);
                        let _ = design::text_input(
                            ui,
                            &p,
                            &mut self.add.code,
                            200.0,
                            "123456",
                            &code_label,
                        );
                    }
                    AddTab::Import => {
                        let client_label = "client_id".to_string();
                        ui.add(egui::Label::new(
                            RichText::new(&client_label).size(12.3).color(p.muted),
                        ));
                        ui.add_space(4.0);
                        let _ = design::text_input(
                            ui,
                            &p,
                            &mut self.add.client_id,
                            field_width,
                            "",
                            &client_label,
                        );
                        ui.add_space(12.0);
                        let token_label = "token".to_string();
                        ui.add(egui::Label::new(
                            RichText::new(&token_label).size(12.3).color(p.muted),
                        ));
                        ui.add_space(4.0);
                        let _ = design::text_input(
                            ui,
                            &p,
                            &mut self.add.token,
                            field_width,
                            "",
                            &token_label,
                        );
                    }
                }

                ui.add_space(18.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if design::button(ui, &p, &tr("测试连接"), ButtonKind::Secondary).clicked() {
                        *action = Some(UiAction::ProbeAddPhone);
                    }
                    let submit = if repairing || self.add.tab == AddTab::Code {
                        tr("配对并同步")
                    } else {
                        tr("导入并同步")
                    };
                    if design::button_with_icon(
                        ui,
                        &p,
                        Icon::Check,
                        &submit,
                        ButtonKind::Primary,
                    )
                    .clicked()
                    {
                        *action = Some(UiAction::SubmitAddPhone);
                    }
                });

                if let Some((ok, hint)) = &self.add.hint {
                    let (background, foreground, icon) = if *ok {
                        (p.ok_soft, p.ok, Icon::Check)
                    } else {
                        (p.danger_soft, p.danger, Icon::Warn)
                    };
                    ui.add_space(12.0);
                    ui.scope(|ui| {
                        ui.set_opacity(hint_motion);
                        egui::Frame::new()
                            .fill(background)
                            .corner_radius(9.0)
                            .inner_margin(egui::Margin::symmetric(10, 8))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let (icon_rect, _) = ui.allocate_exact_size(
                                        Vec2::new(16.0, 18.0),
                                        Sense::hover(),
                                    );
                                    design::paint_icon(
                                        ui.painter(),
                                        Rect::from_center_size(
                                            icon_rect.center(),
                                            Vec2::splat(16.0),
                                        ),
                                        icon,
                                        foreground,
                                        1.5,
                                    );
                                    let feedback = design::wrapped_label(
                                        ui, &p, hint, 12.2, foreground,
                                    );
                                    design::mark_live(ui, feedback.id, !*ok);
                                });
                            });
                    });
                }
            });
        });
    }

}

/// Floating appearance panel anchored below the header button. Painted in an
/// `Area` so it never shifts the layout of the main shell.
#[allow(clippy::too_many_arguments)]
fn appearance_popover(
    ctx: &egui::Context,
    anchor: Rect,
    p: &Palette,
    theme: ThemeChoice,
    ui_scale: f64,
    appear: f32,
    open: bool,
    action: &mut Option<UiAction>,
) -> bool {
    const WIDTH: f32 = 276.0;
    let screen = ctx.viewport_rect();
    let max_x = (screen.right() - WIDTH - 12.0).max(screen.left() + 12.0);
    let x = (anchor.right() - WIDTH).clamp(screen.left() + 12.0, max_x);
    let y = (anchor.bottom() + 8.0).min((screen.bottom() - 210.0).max(screen.top() + 8.0))
        - (1.0 - appear) * 6.0;

    let area = egui::Area::new(egui::Id::unique("native-appearance-popover"))
        .order(egui::Order::Foreground)
        .role(egui::Role::Group)
        .accessible_name(tl("外观设置", "Appearance settings", "外観設定"))
        .interactable(open)
        .fixed_pos(Pos2::new(x, y))
        .show(ctx, |ui| {
            ui.set_opacity(appear);
            egui::Frame::new()
                .fill(p.surface)
                .stroke(Stroke::new(1.0, p.border_strong))
                .corner_radius(14.0)
                .inner_margin(egui::Margin::same(14))
                .show(ui, |ui| {
                    ui.set_width(WIDTH - 28.0);
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                    ui.add(egui::Label::new(
                        RichText::new(tr("外观主题")).size(11.5).color(p.muted),
                    ));
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                        for choice in [ThemeChoice::Dark, ThemeChoice::Light, ThemeChoice::Paper]
                        {
                            if design::theme_pill(
                                ui,
                                p,
                                &i18n::t(choice.label(), &[]),
                                theme == choice,
                                choice.palette().accent,
                            )
                            .clicked()
                            {
                                *action = Some(UiAction::SetTheme(choice));
                            }
                        }
                    });
                    design::divider(ui, p);
                    ui.add(egui::Label::new(
                        RichText::new(tr("界面缩放")).size(11.5).color(p.muted),
                    ));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let minus_tip = tl("缩小界面", "Decrease scale", "表示を縮小");
                        if design::icon_button(ui, p, Icon::Minus, &minus_tip, false).clicked() {
                            *action = Some(UiAction::SetScale(ui_scale - 0.05));
                        }
                        let (rect, value_response) =
                            ui.allocate_exact_size(Vec2::new(74.0, 32.0), Sense::hover());
                        let value_text =
                            format!("{} {:.0}%", tr("界面缩放"), ui_scale * 100.0);
                        value_response.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::Role::Label,
                                true,
                                value_text.as_str(),
                            )
                        });
                        ui.painter().rect_filled(rect, 8.0, p.surface_alt);
                        design::paint_centered_text(
                            ui.painter(),
                            rect.center(),
                            &format!("{:.0}%", ui_scale * 100.0),
                            13.0,
                            p.text,
                        );
                        let plus_tip = tl("放大界面", "Increase scale", "表示を拡大");
                        if design::icon_button(ui, p, Icon::Plus, &plus_tip, false).clicked() {
                            *action = Some(UiAction::SetScale(ui_scale + 0.05));
                        }
                    });
                });
        });

    if !open {
        return false;
    }
    let rect = area.response.rect;
    let pointer = ctx.input(|i| i.pointer.interact_pos());
    let clicked = ctx.input(|i| i.pointer.any_click());
    let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let outside_click = clicked
        && pointer
            .map(|position| !rect.contains(position) && !anchor.contains(position))
            .unwrap_or(false);
    escape || outside_click
}

fn subpage_scroll(
    ui: &mut Ui,
    p: &Palette,
    max_width: f32,
    appear: f32,
    add: impl FnOnce(&mut Ui),
) {
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(p.bg))
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("native-subpage-scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    // Fresh subpages settle up by a few pixels as they fade in
                    // while the panel background stays fully opaque.
                    ui.add_space(22.0 + (1.0 - appear) * 10.0);
                    ui.set_opacity(appear);
                    content_column(ui, max_width, add);
                    ui.set_opacity(1.0);
                    ui.add_space(28.0);
                });
        });
}

fn content_column(ui: &mut Ui, max_width: f32, add: impl FnOnce(&mut Ui)) {
    let available = ui.available_width();
    let pad = if available > max_width + 48.0 {
        ((available - max_width) * 0.5).max(24.0)
    } else {
        24.0
    };
    let width = (available - pad * 2.0).max(200.0).min(max_width);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(pad);
        ui.vertical(|ui| {
            ui.set_width(width);
            ui.set_max_width(width);
            add(ui);
        });
    });
}

/// Small version tag in the header. Allocated explicitly because a plain
/// `Frame` inside `horizontal_centered` stretches to the full 56 px bar
/// height and reads as a stray dark/light block.
fn version_badge(ui: &mut Ui, p: &Palette, version: &str) -> Rect {
    let text = format!("v{version}");
    let width = design::text_width(ui, &text, 11.0).ceil() + 14.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 22.0), Sense::hover());
    ui.painter().rect_filled(rect, 6.0, p.surface_alt);
    design::paint_centered_text(ui.painter(), rect.center(), &text, 11.0, p.muted);
    rect
}

fn mode_icon(mode: ViewMode) -> Icon {
    match mode {
        ViewMode::All => Icon::Message,
        ViewMode::Inbox => Icon::Inbox,
        ViewMode::Sent => Icon::Sent,
        ViewMode::Unread => Icon::Unread,
    }
}

fn sidebar_section_label(ui: &mut Ui, p: &Palette, label: &str) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.add_space(6.0);
        ui.add(egui::Label::new(
            RichText::new(label).size(11.2).color(p.faint),
        ));
    });
    ui.add_space(1.0);
}

fn sidebar_compact_gap(ui: &mut Ui, p: &Palette) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width() - 16.0, 1.0),
            Sense::hover(),
        );
        ui.painter().rect_filled(rect, 0.0, p.border);
    });
    ui.add_space(6.0);
}

#[allow(clippy::too_many_arguments)]
fn sidebar_row(
    ui: &mut Ui,
    p: &Palette,
    icon: Icon,
    label: &str,
    trailing: Option<&str>,
    selected: bool,
    compact: bool,
    tooltip: &str,
    key: Option<&str>,
    rows: &mut HashMap<String, Rect>,
) -> bool {
    let height = if compact {
        SIDEBAR_ROW_HEIGHT_COMPACT
    } else {
        SIDEBAR_ROW_HEIGHT
    };
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    if let Some(key) = key {
        rows.insert(key.to_string(), rect);
    }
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
    // The selected surface itself is the sliding pill painted underneath.
    // Rows only add a hover veil that eases in and out.
    if hover_t > 0.0 {
        let hover_fill = if selected {
            motion::lerp_color(Color32::TRANSPARENT, p.surface_active, hover_t * 0.55)
        } else {
            motion::lerp_color(Color32::TRANSPARENT, p.surface_hover, hover_t)
        };
        if hover_fill.a() > 0 {
            ui.painter().rect_filled(rect, 10.0, hover_fill);
        }
    }
    let icon_color = motion::lerp_color(
        motion::lerp_color(p.muted, p.text, hover_t),
        p.accent,
        select_t,
    );
    if compact {
        design::paint_icon(
            ui.painter(),
            Rect::from_center_size(rect.center(), Vec2::splat(18.0)),
            icon,
            icon_color,
            1.6,
        );
    } else {
        design::paint_icon(
            ui.painter(),
            Rect::from_min_size(
                Pos2::new(rect.left() + 12.0, rect.center().y - 8.5),
                Vec2::splat(17.0),
            ),
            icon,
            icon_color,
            1.6,
        );
        let trailing_width = trailing
            .map(|text| design::text_width(ui, text, 11.0) + 16.0)
            .unwrap_or(0.0);
        let text_right = rect.right() - 10.0 - trailing_width - 8.0;
        let text_rect = Rect::from_min_max(
            Pos2::new(rect.left() + 38.0, rect.top()),
            Pos2::new(text_right.max(rect.left() + 40.0), rect.bottom()),
        );
        let label_color = motion::lerp_color(p.text, p.accent, select_t);
        design::paint_text(ui.painter(), text_rect, label, 13.2, label_color, Align::Min);
        if let Some(text) = trailing {
            let badge = Rect::from_min_size(
                Pos2::new(rect.right() - 10.0 - trailing_width, rect.center().y - 10.0),
                Vec2::new(trailing_width, 20.0),
            );
            ui.painter().rect_filled(
                badge,
                10.0,
                motion::lerp_color(p.surface_alt, p.accent, select_t),
            );
            design::paint_centered_text(
                ui.painter(),
                badge.center(),
                text,
                11.0,
                motion::lerp_color(p.muted, p.accent_text, select_t),
            );
        }
    }
    if key.is_some() {
        // Sidebar filters are mutually exclusive, persistent choices. The
        // visible label names them; the existing tooltip carries the count as
        // the accessible description.
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::Role::RadioButton,
                ui.is_enabled(),
                selected,
                label,
            )
        });
    } else {
        // Footer entries (Settings, Devices) navigate to another page.
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label)
        });
    }
    if response.has_focus() {
        design::paint_focus_ring(ui, rect.shrink(1.0), 9.0, p.accent);
    }
    if response.clicked() {
        response.request_focus();
    }
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tooltip)
        .clicked()
}

/// Width of the date-range selector: wide enough for the longest option in
/// the current language, fixed across all options so switching never shifts
/// the toolbar.
fn date_range_button_width(ui: &Ui) -> f32 {
    let widest = DateRange::OPTIONS
        .iter()
        .map(|range| design::text_width(ui, &date_range_label(*range), 13.0))
        .fold(0.0f32, f32::max);
    (12.0 + 16.0 + 7.0 + widest + 8.0 + 14.0 + 12.0)
        .ceil()
        .max(132.0)
}

fn date_range_button(
    ui: &mut Ui,
    p: &Palette,
    range: DateRange,
    _open: bool,
    width: f32,
    open_t: f32,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 36.0), Sense::click());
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
    // Rest → hover → press → open, each step mixed so the control never snaps.
    let step = |rest: Color32, hover: Color32, press: Color32, active: Color32| {
        let color = motion::lerp_color(rest, hover, hover_t);
        let color = motion::lerp_color(color, press, press_t);
        motion::lerp_color(color, active, open_t)
    };
    let fill = step(p.input_bg, p.surface_hover, p.surface_active, p.accent_soft);
    let edge = step(p.input_border, p.border_strong, p.border_strong, p.accent);
    let ink = step(p.text, p.text, p.text, p.accent);
    let muted = motion::lerp_color(p.muted, p.accent, open_t);
    ui.painter().rect_filled(rect, 10.0, fill);
    ui.painter()
        .rect_stroke(rect, 10.0, Stroke::new(1.0, edge), StrokeKind::Inside);
    let icon_rect = Rect::from_center_size(
        Pos2::new(rect.left() + 12.0 + 8.0, rect.center().y),
        Vec2::splat(16.0),
    );
    design::paint_icon(ui.painter(), icon_rect, Icon::Calendar, muted, 1.6);
    let label = date_range_label(range);
    // The current range is the visible label; the existing tooltip becomes the
    // accessible description ("Filter by date"). Opening the popover is a
    // plain Invoke, so keep it a Button instead of exposing a fake combo box.
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &label)
    });
    if response.has_focus() {
        design::paint_focus_ring(ui, rect, 10.0, p.accent);
    }
    if response.clicked() {
        response.request_focus();
    }
    let galley = ui
        .painter()
        .layout_no_wrap(label, design::font(13.0), ink);
    let text_pos = Pos2::new(
        rect.left() + 12.0 + 16.0 + 7.0,
        rect.center().y - galley.size().y * 0.5,
    );
    ui.painter().galley(text_pos, galley, ink);
    let chevron = Rect::from_center_size(
        Pos2::new(rect.right() - 12.0 - 7.0, rect.center().y),
        Vec2::splat(14.0),
    );
    // The chevron turns over as the picker opens, echoing the popover drop.
    design::paint_icon_rotated(
        ui.painter(),
        chevron,
        Icon::ChevronDown,
        muted,
        1.6,
        open_t * std::f32::consts::PI,
    );
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tr("按日期筛选"))
}

fn date_range_popover(
    ctx: &egui::Context,
    anchor: Rect,
    p: &Palette,
    current: DateRange,
    appear: f32,
    open: bool,
    action: &mut Option<UiAction>,
) -> bool {
    const ROW_HEIGHT: f32 = 32.0;
    const ROW_GAP: f32 = 2.0;
    const PAD: f32 = 6.0;
    let width = anchor.width().max(176.0);
    let height = PAD * 2.0
        + ROW_HEIGHT * DateRange::OPTIONS.len() as f32
        + ROW_GAP * (DateRange::OPTIONS.len().saturating_sub(1)) as f32;
    let screen = ctx.viewport_rect();
    let max_x = (screen.right() - width - 8.0).max(screen.left() + 8.0);
    let x = anchor.left().clamp(screen.left() + 8.0, max_x);
    let y = (anchor.bottom() + 6.0).min((screen.bottom() - height - 8.0).max(screen.top() + 8.0))
        - (1.0 - appear) * 6.0;
    let inner_width = width - PAD * 2.0;
    let mut chosen = None;
    let area = egui::Area::new(egui::Id::unique("native-date-range-popover"))
        .order(egui::Order::Foreground)
        .role(egui::Role::Group)
        .accessible_name(tr("按日期筛选"))
        .interactable(open)
        .fixed_pos(Pos2::new(x, y))
        .show(ctx, |ui| {
            ui.set_opacity(appear);
            egui::Frame::new()
                .fill(p.surface)
                .stroke(Stroke::new(1.0, p.border_strong))
                .corner_radius(12.0)
                .inner_margin(egui::Margin::same(PAD as i8))
                .show(ui, |ui| {
                    ui.set_width(inner_width);
                    ui.spacing_mut().item_spacing = Vec2::new(0.0, ROW_GAP);
                    for option in DateRange::OPTIONS {
                        let selected = option == current;
                        let (rect, response) =
                            ui.allocate_exact_size(Vec2::new(inner_width, ROW_HEIGHT), Sense::click());
                        let hover_t = ui.ctx().animate_bool_with_time_and_easing(
                            response.id.with("hover"),
                            response.hovered(),
                            motion::t(motion::FAST),
                            motion::ease_out,
                        );
                        let hover_fill =
                            motion::lerp_color(Color32::TRANSPARENT, p.surface_hover, hover_t);
                        if selected {
                            ui.painter().rect_filled(rect, 8.0, p.accent_soft);
                        } else if hover_fill.a() > 0 {
                            ui.painter().rect_filled(rect, 8.0, hover_fill);
                        }
                        let label = date_range_label(option);
                        let ink = if selected { p.accent } else { p.text };
                        let galley = ui
                            .painter()
                            .layout_no_wrap(label.clone(), design::font(13.0), ink);
                        ui.painter().galley(
                            Pos2::new(rect.left() + 12.0, rect.center().y - galley.size().y * 0.5),
                            galley,
                            ink,
                        );
                        if selected {
                            let check = Rect::from_center_size(
                                Pos2::new(rect.right() - 18.0, rect.center().y),
                                Vec2::splat(15.0),
                            );
                            design::paint_icon(ui.painter(), check, Icon::Check, p.accent, 1.8);
                        }
                        response.widget_info(|| {
                            egui::WidgetInfo::selected(
                                egui::Role::RadioButton,
                                ui.is_enabled(),
                                selected,
                                &label,
                            )
                        });
                        if response.has_focus() {
                            design::paint_focus_ring(ui, rect, 8.0, p.accent);
                        }
                        if response.clicked() {
                            response.request_focus();
                        }
                        if response
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            chosen = Some(option);
                        }
                    }
                });
        });

    if let Some(option) = chosen {
        *action = Some(UiAction::SetDateRange(option));
        return true;
    }
    if !open {
        return false;
    }
    let rect = area.response.rect;
    let pointer = ctx.input(|i| i.pointer.interact_pos());
    let clicked = ctx.input(|i| i.pointer.any_click());
    let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let outside_click = clicked
        && pointer
            .map(|position| !rect.contains(position) && !anchor.contains(position))
            .unwrap_or(false);
    escape || outside_click
}

/// Empty conversation list caused only by the active date window: explain
/// which window is empty and offer a one-click return to all dates.
fn paint_date_range_empty(
    ui: &mut Ui,
    p: &Palette,
    range: DateRange,
) -> Option<UiAction> {
    let width = ui.available_width().max(1.0);
    let height = ui.available_height().max(1.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let center = rect.center();
    let box_rect = Rect::from_center_size(Pos2::new(center.x, center.y - 42.0), Vec2::splat(56.0));
    ui.painter().rect_filled(box_rect, 16.0, p.surface_alt);
    ui.painter().rect_stroke(
        box_rect,
        16.0,
        Stroke::new(1.0, p.border),
        StrokeKind::Inside,
    );
    design::paint_icon(
        ui.painter(),
        Rect::from_center_size(box_rect.center(), Vec2::splat(26.0)),
        Icon::Calendar,
        p.muted,
        1.5,
    );
    let range_text = date_range_label(range);
    let title = i18n::t("{range}没有短信", &[("range", &range_text)]);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Label, true, title.as_str())
    });
    design::mark_live(ui, response.id, false);
    design::paint_centered_text(
        ui.painter(),
        Pos2::new(center.x, center.y + 6.0),
        &title,
        13.5,
        p.muted,
    );
    let label = tr("查看全部日期");
    let button_width = (design::text_width(ui, &label, 13.0) + 30.0).ceil();
    let button_rect = Rect::from_center_size(
        Pos2::new(center.x, center.y + 48.0),
        Vec2::new(button_width, 34.0),
    );
    let clicked = ui
        .scope_builder(egui::UiBuilder::new().max_rect(button_rect), |ui| {
            design::button(ui, p, &label, ButtonKind::Secondary)
        })
        .inner
        .clicked();
    clicked.then_some(UiAction::SetDateRange(DateRange::All))
}

/// Search box with a painted search glyph, hint and a clear affordance.
fn search_field(ui: &mut Ui, p: &Palette, text: &mut String, width: f32) -> (bool, bool) {
    let has_text = !text.is_empty();
    let mut changed = false;
    let mut cleared = false;
    let mut edit_response: Option<egui::Response> = None;
    let frame = egui::Frame::new()
        .fill(p.input_bg)
        .corner_radius(10.0)
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width((width - 20.0).max(80.0));
            ui.allocate_ui_with_layout(
                Vec2::new((width - 20.0).max(80.0), 24.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (icon_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(15.0), Sense::hover());
                    design::paint_icon(ui.painter(), icon_rect, Icon::Search, p.muted, 1.6);
                    let clear_space = if has_text { 28.0 } else { 0.0 };
                    let edit_width = (ui.available_width() - clear_space).max(30.0);
                    let search_label = tr("搜索号码或内容");
                    let response = ui.add_sized(
                        [edit_width, 20.0],
                        egui::TextEdit::singleline(text)
                            .frame(egui::Frame::NONE)
                            .hint_text(
                                RichText::new(&search_label)
                                    .size(13.0)
                                    .color(p.faint),
                            )
                            .font(design::font(13.0))
                            .text_color(p.text)
                            .margin(egui::Margin::same(0))
                            .desired_width(edit_width),
                    );
                    // The glyph and hint are painted decoration; the real
                    // TextEdit node gets the same visible hint as its name so
                    // UIA reads "Search number or text" with the current value.
                    let response = response.accessible_name(search_label);
                    changed = response.changed();
                    edit_response = Some(response);
                    if has_text {
                        let clear_tip = tl("清空", "Clear", "クリア");
                        if design::icon_button_size(ui, p, Icon::Close, 22.0, &clear_tip, false)
                            .clicked()
                        {
                            text.clear();
                            cleared = true;
                        }
                    }
                },
            );
        });
    let focused = edit_response.as_ref().map(|r| r.has_focus()).unwrap_or(false);
    let hover_t = ui.ctx().animate_bool_with_time_and_easing(
        frame.response.id.with("hover"),
        frame.response.hovered(),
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
    ui.painter().rect_stroke(
        frame.response.rect,
        10.0,
        Stroke::new(if focused { 2.0 } else { 1.0 }, border),
        StrokeKind::Inside,
    );
    if cleared {
        // The clear button disappears with the text; hand focus back to the
        // field instead of dropping it on a removed widget.
        if let Some(edit) = edit_response.as_ref() {
            edit.request_focus();
        }
    }
    (changed, cleared)
}

fn paint_empty_state(ui: &mut Ui, p: &Palette, icon: Icon, text: &str) {
    let width = ui.available_width().max(1.0);
    let height = ui.available_height().max(1.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
    design::mark_live(ui, response.id, false);
    let center = rect.center();
    let box_rect = Rect::from_center_size(Pos2::new(center.x, center.y - 18.0), Vec2::splat(56.0));
    ui.painter().rect_filled(box_rect, 16.0, p.surface_alt);
    ui.painter().rect_stroke(
        box_rect,
        16.0,
        Stroke::new(1.0, p.border),
        StrokeKind::Inside,
    );
    design::paint_icon(
        ui.painter(),
        Rect::from_center_size(box_rect.center(), Vec2::splat(26.0)),
        icon,
        p.muted,
        1.5,
    );
    design::paint_centered_text(
        ui.painter(),
        Pos2::new(center.x, center.y + 28.0),
        text,
        13.5,
        p.muted,
    );
}

fn paint_conversation_row(
    ui: &Ui,
    p: &Palette,
    row: &ConversationSummary,
    full_rect: Rect,
    hover: f32,
    slide_dx: f32,
    reveal: f32,
) {
    let mut row_painter = ui.painter().clone();
    row_painter.multiply_opacity(reveal);
    let painter = &row_painter;
    let rect = full_rect
        .shrink2(Vec2::new(10.0, 4.0))
        .translate(Vec2::new(slide_dx, 0.0));
    let hover_fill = motion::lerp_color(Color32::TRANSPARENT, p.surface_hover, hover);
    if hover_fill.a() > 0 {
        painter.rect_filled(rect, 12.0, hover_fill);
    }
    let avatar_center = Pos2::new(rect.left() + 27.0, rect.center().y);
    design::avatar(painter, p, avatar_center, 21.0, &row.address);

    let text_left = rect.left() + 62.0;
    let text_right = rect.right() - 10.0;
    let time = short_time(row.last_date);
    let time_width = design::text_width(ui, &time, 11.0).min(160.0);
    let time_rect = Rect::from_min_max(
        Pos2::new(text_right - time_width, rect.top() + 11.0),
        Pos2::new(text_right, rect.top() + 29.0),
    );
    design::paint_text(painter, time_rect, &time, 11.0, p.faint, Align::Max);

    let mut address_right = time_rect.left() - 10.0;
    if row.unread > 0 {
        let label = if row.unread > 999 {
            "999+".to_string()
        } else {
            row.unread.to_string()
        };
        let badge_width = (design::text_width(ui, &label, 10.8) + 14.0).max(22.0);
        let badge_rect = Rect::from_min_size(
            Pos2::new(time_rect.left() - 8.0 - badge_width, rect.top() + 16.0),
            Vec2::new(badge_width, 18.0),
        );
        painter.rect_filled(badge_rect, 9.0, p.accent);
        design::paint_centered_text(painter, badge_rect.center(), &label, 10.8, p.accent_text);
        address_right = badge_rect.left() - 8.0;
    }
    let address_rect = Rect::from_min_max(
        Pos2::new(text_left, rect.top() + 10.0),
        Pos2::new(address_right.max(text_left + 20.0), rect.top() + 31.0),
    );
    design::paint_text(
        painter,
        address_rect,
        &row.address,
        13.8,
        p.text,
        Align::Min,
    );

    let raw_preview = preview(&row.last_body, 180);
    let body_label = if raw_preview.is_empty() {
        tl("（空短信）", "(empty message)", "（空メッセージ）")
    } else {
        raw_preview
    };
    let preview_rect = Rect::from_min_max(
        Pos2::new(text_left, rect.top() + 33.0),
        Pos2::new(text_right, rect.top() + 54.0),
    );
    design::paint_text(painter, preview_rect, &body_label, 12.3, p.muted, Align::Min);

    painter.line_segment(
        [
            Pos2::new(text_left, full_rect.bottom() - 0.5),
            Pos2::new(text_right, full_rect.bottom() - 0.5),
        ],
        Stroke::new(1.0, design::alpha(p.border, 150)),
    );
}

fn clock_time(ms: i64) -> String {
    if ms <= 0 {
        return String::new();
    }
    use chrono::TimeZone;
    chrono::Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|time| time.format("%H:%M").to_string())
        .unwrap_or_default()
}

fn message_date_pill(full_rect: Rect, label_width: f32) -> Rect {
    Rect::from_center_size(
        Pos2::new(
            full_rect.center().x,
            full_rect.top() + MESSAGE_DATE_TOP + MESSAGE_DATE_HEIGHT * 0.5,
        ),
        Vec2::new(
            (label_width + 24.0).clamp(56.0, 240.0),
            MESSAGE_DATE_HEIGHT,
        ),
    )
}

/// Two fine horizontal rules flanking the day pill, on the pill's optical
/// center line, with breathing room before the pill and the panel edges.
fn message_date_separators(full_rect: Rect, pill: Rect) -> [(Pos2, Pos2); 2] {
    let y = pill.center().y.round() + 0.5;
    [
        (
            Pos2::new(full_rect.left() + 20.0, y),
            Pos2::new(pill.left() - 10.0, y),
        ),
        (
            Pos2::new(pill.right() + 10.0, y),
            Pos2::new(full_rect.right() - 20.0, y),
        ),
    ]
}

/// Widest bubble a row may use. The 74% cap keeps long messages readable
/// without letting them span the whole pane.
pub(super) fn message_bubble_max_width(row_width: f32) -> f32 {
    let available = (row_width - 40.0).max(120.0);
    (available * 0.74).clamp(220.0, 680.0).min(available)
}

/// Body text as painted in the thread: the full message body, with a label
/// for an empty one. Only list rows and toast previews are shortened.
fn message_body_text(raw_body: &str) -> String {
    if raw_body.trim().is_empty() {
        tl("（空短信）", "(empty message)", "（空メッセージ）")
    } else {
        raw_body.to_string()
    }
}

/// Measured geometry of one message row. The height cache and the painter
/// share it, so a reserved row can never be shorter than the bubble drawn
/// into it.
struct MessageRowGeometry {
    body: Arc<egui::Galley>,
    stamp: Option<Arc<egui::Galley>>,
    body_size: Vec2,
    gap: f32,
    pad: f32,
    bubble_width: f32,
    bubble_height: f32,
}

impl MessageRowGeometry {
    /// Band above the bubble: the day pill, or just the row gap.
    fn top_band(show_day: bool) -> f32 {
        if show_day {
            MESSAGE_BUBBLE_TOP
        } else {
            MESSAGE_BUBBLE_TOP_PLAIN
        }
    }

    fn row_height(&self, show_day: bool) -> f32 {
        Self::top_band(show_day) + self.bubble_height + MESSAGE_BOTTOM_PAD
    }
}

fn message_row_geometry(
    painter: &egui::Painter,
    p: &Palette,
    row_width: f32,
    body_text: &str,
    outgoing: bool,
    date: i64,
) -> MessageRowGeometry {
    let max_bubble_width = message_bubble_max_width(row_width);
    let text_color = if outgoing {
        p.bubble_out_text
    } else {
        p.text
    };
    let job = LayoutJob::simple(
        body_text.to_string(),
        design::font(13.0),
        text_color,
        (max_bubble_width - 24.0).max(40.0),
    );
    let body = painter.layout_job(job);
    let body_size = body.size();

    let stamp = clock_time(date);
    let stamp_text = if outgoing {
        if stamp.is_empty() {
            tr("已发送")
        } else {
            format!("{} · {}", stamp, tr("已发送"))
        }
    } else {
        stamp
    };
    let stamp_color = if outgoing {
        p.bubble_out_muted
    } else {
        p.faint
    };
    let stamp = if stamp_text.is_empty() {
        None
    } else {
        Some(painter.layout_no_wrap(stamp_text, design::font(10.8), stamp_color))
    };
    let stamp_size = stamp
        .as_ref()
        .map(|galley| galley.size())
        .unwrap_or(Vec2::ZERO);
    let gap = if stamp.is_some() { 2.0 } else { 0.0 };
    let pad = 6.0;
    let bubble_width = (body_size.x + 24.0)
        .max(stamp_size.x + 24.0)
        .max(62.0)
        .min(max_bubble_width);
    let bubble_height = pad * 2.0 + body_size.y + gap + stamp_size.y;
    MessageRowGeometry {
        body,
        stamp,
        body_size,
        gap,
        pad,
        bubble_width,
        bubble_height,
    }
}

/// Height one row needs for the given message. The height cache measures rows
/// it never paints, so this stays the single source of truth for what
/// [`paint_message_row`] draws.
pub(super) fn measure_message_row(
    painter: &egui::Painter,
    p: &Palette,
    row_width: f32,
    raw_body: &str,
    outgoing: bool,
    date: i64,
    show_day: bool,
) -> f32 {
    let body_text = message_body_text(raw_body);
    message_row_geometry(painter, p, row_width, &body_text, outgoing, date).row_height(show_day)
}

#[derive(Default)]
struct MessageSelection {
    action: Option<UiAction>,
}

fn selectable_body(
    ui: &mut Ui,
    body: &str,
    geometry: &MessageRowGeometry,
    text_color: Color32,
    accessible_name: &str,
) -> egui::Response {
    let width = (geometry.body_size.x + 4.0).max(1.0);
    let height = geometry.body_size.y.max(1.0);
    let wrap_width = (geometry.body_size.x + 4.0).max(1.0);
    let font = design::font(13.0);
    let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, _wrap_width: f32| {
        let job = LayoutJob::simple(
            text.as_str().to_owned(),
            font.clone(),
            text_color,
            wrap_width,
        );
        ui.fonts_mut(|fonts| fonts.layout_job(job))
    };
    let mut filter = egui::EventFilter::default();
    filter.horizontal_arrows = true;
    filter.tab = false;
    egui::TextEdit::multiline(&mut &*body)
        .id_salt("message-body")
        .event_filter(filter)
        .frame(egui::Frame::NONE)
        .margin(egui::Margin::ZERO)
        .text_color(text_color)
        .char_limit(body.chars().count())
        .desired_width(width)
        .min_size(Vec2::new(width, height))
        .layouter(&mut layouter)
        .show(ui)
        .response
        .response
        .accessible_name(accessible_name)
}

fn message_body_selection(
    ui: &mut Ui,
    bubble: Rect,
    index: usize,
    geometry: &MessageRowGeometry,
    p: &Palette,
    outgoing: bool,
    row: &Value,
    row_response: &egui::Response,
    address: &str,
) -> MessageSelection {
    let body = row.get("body").and_then(Value::as_str).unwrap_or("");
    let text_color = if outgoing { p.bubble_out_text } else { p.text };
    let rect = Rect::from_min_size(
        Pos2::new(bubble.left() + 12.0, bubble.top() + geometry.pad),
        Vec2::new(geometry.body_size.x + 4.0, geometry.body_size.y.max(1.0)),
    )
    .intersect(ui.clip_rect());
    let mut result = MessageSelection::default();
    // Create text widgets strictly for visible rows. The viewport also lays
    // out overscanned rows, which should not allocate a TextEditState/undoer.
    let visible = rect.is_positive() && ui.clip_rect().intersects(rect);
    if !body.is_empty() && visible {
    if body.chars().count() > 1 {
        let stamp = clock_time(row.get("date").and_then(Value::as_i64).unwrap_or(0));
        let accessible_name = if outgoing {
            format!("{} · {} · {}", tr("已发送"), stamp, address)
        } else {
            format!("{address} · {stamp}")
        };
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            ui.set_clip_rect(rect);
            ui.push_id(index, |ui| {
                let response =
                    selectable_body(ui, body, geometry, text_color, &accessible_name);
                let response = response.interact(Sense::click());
                let selected = message_edit_selection(ui, &response, body);
                if let Some(selected) = selected {
                    if ui.input(|i| i.events.iter().any(|event| matches!(event, egui::Event::Copy))) {
                        result.action = Some(UiAction::CopyText { text: selected.to_string(), selected: true });
                    }
                }
                if response.secondary_clicked() {
                    let selected = message_edit_selection(ui, &response, body).map(str::to_string);
                    result.action = message_row_menu(row_response, body, address, p, selected.as_deref());
                }
            });
        });
    }
    }
    result
}

fn message_edit_selection<'a>(ui: &egui::Ui, response: &egui::Response, body: &'a str) -> Option<&'a str> {
    let state = egui::TextEdit::load_state(ui.ctx(), response.id)?;
    let range = state.cursor.char_range()?;
    if range.is_empty() {
        return None;
    }
    let indices = range.as_sorted_char_range();
    let total = body.chars().count();
    if indices.start.0 >= indices.end.0 || indices.end.0 > total {
        return None;
    }
    Some(range.slice_str(body))
}

/// Right-click menu for one message row. Returns the action for the entry the
/// user picked, if any.
pub(crate) fn message_row_menu(
    row_response: &egui::Response,
    body: &str,
    address: &str,
    p: &Palette,
    selected: Option<&str>,
) -> Option<UiAction> {
    let mut chosen = None;
    let body = body.to_string();
    let address = address.to_string();
    let selected = selected.map(str::to_string);
    let p = *p;
    row_response.context_menu(|ui| {
        ui.set_style(egui::style::Style {
            visuals: super::ThemeChoice::visuals_for_palette(&p),
            ..ui.style().as_ref().clone()
        });
        chosen = message_row_menu_ui(ui, &body, &address, &p, selected.as_deref());
    });
    chosen
}

pub(crate) fn message_row_menu_ui(ui: &mut Ui, body: &str, address: &str, p: &Palette, selected: Option<&str>) -> Option<UiAction> {
    ui.set_min_width(148.0);
    ui.spacing_mut().item_spacing.y = 4.0;
    let mut chosen = None;
    let (copy_label, copy_body, count) = match selected {
        Some(selection) if !selection.is_empty() => ("复制所选内容", selection, true),
        _ => ("复制短信内容", body, false),
    };
    if design::button(ui, p, &super::i18n::t(copy_label, &[]), ButtonKind::Ghost).clicked() {
        chosen = Some(UiAction::CopyText { text: copy_body.to_string(), selected: count });
        ui.close();
    }
    if design::button(ui, p, &super::i18n::t("复制号码", &[]), ButtonKind::Ghost).clicked() {
        chosen = Some(UiAction::CopyAddress(address.to_string()));
        ui.close();
    }
    ui.add_enabled(false, egui::Label::new(
        RichText::new(super::i18n::t("右键可复制短信", &[])).size(10.5).color(p.muted),
    ));
    chosen
}

fn paint_message_row(
    painter: &egui::Painter,
    p: &Palette,
    full_rect: Rect,
    geometry: &MessageRowGeometry,
    outgoing: bool,
    date: i64,
    show_day: bool,
) -> Rect {
    if show_day {
        let label = day_label(date);
        let mut day_job = LayoutJob::simple_singleline(label, design::font(11.0), p.muted);
        day_job.halign = Align::Center;
        day_job.justify = false;
        let day_galley = painter.layout_job(day_job);
        let pill = message_date_pill(full_rect, day_galley.size().x);
        for (start, end) in message_date_separators(full_rect, pill) {
            if end.x > start.x {
                painter.line_segment([start, end], Stroke::new(1.0, p.border_strong));
            }
        }
        painter.rect_filled(pill, 10.0, p.surface_alt);
        painter.rect_stroke(
            pill,
            10.0,
            Stroke::new(1.0, p.border),
            StrokeKind::Inside,
        );
        let day_pos = pill.center() - day_galley.rect.center().to_vec2();
        painter.galley(day_pos, day_galley, p.muted);
    }

    let top = full_rect.top() + MessageRowGeometry::top_band(show_day);
    let left_limit = full_rect.left() + 20.0;
    let right_limit = full_rect.right() - 20.0;
    // The row is painted with its current-width geometry. Rows that still
    // carry the previous width's height as an estimate are re-measured in
    // chunks while the cache catches up; the clamp keeps the bubble inside
    // the row until then.
    let max_height = (full_rect.bottom() - MESSAGE_BOTTOM_PAD - top).max(24.0);
    let bubble_height = geometry.bubble_height.min(max_height);
    let bubble_left = if outgoing {
        right_limit - geometry.bubble_width
    } else {
        left_limit
    };
    let bubble = Rect::from_min_size(
        Pos2::new(bubble_left, top),
        Vec2::new(geometry.bubble_width, bubble_height),
    );
    let radius = if outgoing {
        CornerRadius {
            nw: 14,
            ne: 14,
            sw: 14,
            se: 4,
        }
    } else {
        CornerRadius {
            nw: 14,
            ne: 14,
            sw: 4,
            se: 14,
        }
    };
    painter.rect_filled(
        bubble,
        radius,
        if outgoing { p.bubble_out } else { p.bubble_in },
    );
    if !outgoing {
        painter.rect_stroke(
            bubble,
            radius,
            Stroke::new(1.0, p.border),
            StrokeKind::Inside,
        );
    }
    if let Some(galley) = &geometry.stamp {
        let stamp_color = if outgoing {
            p.bubble_out_muted
        } else {
            p.faint
        };
        painter.galley(
            Pos2::new(
                bubble.left() + 12.0,
                bubble.top() + geometry.pad + geometry.body_size.y + geometry.gap,
            ),
            galley.clone(),
            stamp_color,
        );
    }
    bubble
}

fn update_card(ui: &mut Ui, p: &Palette, update: &Value, action: &mut Option<UiAction>) {
    design::section_header(
        ui,
        p,
        Icon::Refresh,
        &tl("检查更新", "Check for updates", "アップデートを確認"),
    );
    ui.add_space(12.0);
    let checking = update["checking"].as_bool().unwrap_or(false);
    let applying = update["applying"].as_bool().unwrap_or(false);
    let installing = update["installing"].as_bool().unwrap_or(false);
    let busy = checking || applying || installing;
    let update_error = update["error"]
        .as_str()
        .unwrap_or("")
        .trim()
        .to_string();
    let (done, total) = update["progress"]
        .as_object()
        .map(|progress| {
            (
                progress.get("done").and_then(Value::as_u64).unwrap_or(0),
                progress.get("total").and_then(Value::as_u64).unwrap_or(0),
            )
        })
        .unwrap_or((0, 0));

    if checking {
        update_status_row(
            ui,
            p,
            &tl(
                "正在检查更新…",
                "Checking for updates…",
                "アップデートを確認中…",
            ),
            None,
        );
    } else if applying {
        let detail = update_progress_label(done, total);
        update_status_row(ui, p, &tr("正在下载更新…"), Some(&detail));
        ui.add_space(8.0);
        update_progress_bar(ui, p, update_progress_fraction(done, total));
    } else if installing {
        update_status_row(
            ui,
            p,
            &tr("更新已下载，正在安装并重启…"),
            None,
        );
    } else if design::button_with_icon(
        ui,
        p,
        Icon::Refresh,
        &tl("检查更新", "Check for updates", "アップデートを確認"),
        ButtonKind::Secondary,
    )
    .clicked()
    {
        *action = Some(UiAction::CheckUpdate);
    }

    if update["available"].as_bool().unwrap_or(false) {
        ui.add_space(12.0);
        design::divider(ui, p);
        let v = update["version"].as_str().unwrap_or("").to_string();
        ui.add_space(4.0);
        ui.add(egui::Label::new(
            RichText::new(i18n::t("发现新版本 {v}", &[("v", &v)]))
                .size(14.0)
                .color(p.text),
        ));
        if let Some(notes) = update["notes"].as_str() {
            if !notes.is_empty() {
                ui.add_space(6.0);
                design::wrapped_label(ui, p, notes, 12.5, p.muted);
            }
        }
        if !update_error.is_empty() && !busy {
            ui.add_space(8.0);
            let error_text = i18n::t("更新失败：{msg}", &[("msg", &update_error)]);
            design::wrapped_label(ui, p, &error_text, 12.5, p.danger);
        }
        if !busy {
            ui.add_space(10.0);
            let apply_label = if update_error.is_empty() {
                i18n::t("更新到 {v}", &[("v", &v)])
            } else {
                tr("重试更新")
            };
            if design::button_with_icon(
                ui,
                p,
                Icon::Check,
                &apply_label,
                ButtonKind::Primary,
            )
            .clicked()
            {
                *action = Some(UiAction::ApplyUpdate);
            }
        }
    } else if !update_error.is_empty() && !busy {
        ui.add_space(10.0);
        let error_text = i18n::t("检查更新失败：{msg}", &[("msg", &update_error)]);
        design::wrapped_label(ui, p, &error_text, 12.5, p.danger);
    }
}

fn update_progress_fraction(done: u64, total: u64) -> f32 {
    if total == 0 {
        return 0.0;
    }
    (done as f64 / total as f64).clamp(0.0, 1.0) as f32
}

fn update_progress_label(done: u64, total: u64) -> String {
    let done_mb = done as f64 / 1_048_576.0;
    if total > 0 {
        let total_mb = total as f64 / 1_048_576.0;
        let percent = update_progress_fraction(done, total) * 100.0;
        format!("{percent:.0}% · {done_mb:.1} / {total_mb:.1} MB")
    } else {
        format!("{done_mb:.1} MB")
    }
}

fn update_status_row(ui: &mut Ui, p: &Palette, label: &str, detail: Option<&str>) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.add(egui::Spinner::new().size(14.0).color(p.accent));
        ui.add(egui::Label::new(
            RichText::new(label).size(13.0).color(p.muted),
        ));
        if let Some(detail) = detail {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add(egui::Label::new(
                    RichText::new(detail).size(12.0).color(p.muted),
                ));
            });
        }
    });
}

fn update_progress_bar(ui: &mut Ui, p: &Palette, fraction: f32) {
    let (rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 8.0), Sense::hover());
    ui.painter().rect_filled(rect, 4.0, p.surface_alt);
    let fraction = if fraction.is_finite() {
        fraction.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if fraction > 0.0 {
        let width = (rect.width() * fraction).max(4.0).min(rect.width());
        let fill = Rect::from_min_size(rect.min, Vec2::new(width, rect.height()));
        ui.painter().rect_filled(fill, 4.0, p.accent);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_progress_text_and_fraction_handle_edges() {
        assert_eq!(update_progress_fraction(0, 1024), 0.0);
        assert!((update_progress_fraction(512, 1024) - 0.5).abs() < 1e-6);
        assert_eq!(update_progress_fraction(2048, 1024), 1.0);
        assert_eq!(update_progress_fraction(10, 0), 0.0);
        assert_eq!(update_progress_label(0, 0), "0.0 MB");
        assert!(update_progress_label(1_048_576, 2_097_152).contains("50%"));
        assert!(update_progress_label(1_048_576, 2_097_152).contains("1.0 / 2.0 MB"));
        assert!(update_progress_label(0, 1_048_576).contains("0%"));
        assert!(update_progress_label(2_097_152, 1_048_576).contains("100%"));
    }

    #[test]
    fn update_card_renders_every_state_and_theme() {
        let notes = "This release fixes the update button feedback. ".repeat(6);
        let cases = [
            json!({}),
            json!({ "checking": true }),
            json!({
                "available": true,
                "version": "2.2.5",
                "notes": notes,
            }),
            json!({
                "available": true,
                "version": "2.2.5",
                "notes": notes,
                "applying": true,
                "progress": { "done": 1_048_576u64, "total": 2_494_493u64 },
            }),
            json!({
                "available": true,
                "version": "2.2.5",
                "installing": true,
            }),
            json!({
                "available": true,
                "version": "2.2.5",
                "error": "HTTP 404",
            }),
            json!({ "error": "更新清单缺少 asset" }),
        ];
        for theme in ThemeChoice::ALL {
            let p = design::palette(theme);
            let ctx = egui::Context::default();
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    Pos2::ZERO,
                    Vec2::new(700.0, 2000.0),
                )),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                for case in &cases {
                    let mut action = None;
                    design::card_frame(&p, 18).show(ui, |ui| {
                        ui.set_width(600.0);
                        update_card(ui, &p, case, &mut action);
                    });
                    assert!(action.is_none(), "render-only pass should not click");
                }
            });
            output.textures_delta.clear();
        }
    }

    #[test]
    fn version_badge_stays_a_compact_pill_inside_the_header_row() {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            for theme in ThemeChoice::ALL {
                let p = design::palette(theme);
                let mut measured = None;
                ui.allocate_ui_with_layout(
                    Vec2::new(900.0, 56.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.horizontal_centered(|ui| {
                            measured = Some(version_badge(ui, &p, "2.2.3"));
                        });
                    },
                );
                let badge = measured.expect("version badge should be laid out");
                assert_eq!(badge.height(), 22.0, "theme {theme:?}");
                assert!(badge.width() >= 40.0 && badge.width() < 80.0);
                assert_ne!(p.surface_alt, p.topbar);
            }
        });
        output.textures_delta.clear();
    }

    #[test]
    fn day_pills_and_rules_stay_clear_of_message_bubbles() {
        for width in [420.0, 620.0, 900.0] {
            let row_height = MESSAGE_BUBBLE_TOP + 48.0 + MESSAGE_BOTTOM_PAD;
            let full_rect = Rect::from_min_size(
                Pos2::new(20.0, 120.0),
                Vec2::new(width, row_height),
            );
            for label_width in [20.0, 32.0, 64.0, 120.0, 220.0] {
                let pill = message_date_pill(full_rect, label_width);
                assert!(full_rect.contains_rect(pill), "pill escaped its row");
                assert_eq!(pill.height(), MESSAGE_DATE_HEIGHT);
                assert_eq!(
                    pill.top(),
                    full_rect.top() + MESSAGE_DATE_TOP,
                    "day pill must keep its reserved top band"
                );
                let bubble_top = full_rect.top() + MESSAGE_BUBBLE_TOP;
                assert!(
                    bubble_top - pill.bottom() >= 8.0,
                    "pill bottom {} should leave a gap above bubble top {bubble_top}",
                    pill.bottom()
                );

                let rules = message_date_separators(full_rect, pill);
                let line_y = pill.center().y.round() + 0.5;
                assert_eq!(rules[0].0.y, line_y);
                assert_eq!(rules[0].1.y, line_y);
                assert_eq!(rules[1].0.y, line_y);
                assert_eq!(rules[1].1.y, line_y);
                assert_eq!(rules[0].0.x, full_rect.left() + 20.0);
                assert_eq!(rules[0].1.x, pill.left() - 10.0);
                assert_eq!(rules[1].0.x, pill.right() + 10.0);
                assert_eq!(rules[1].1.x, full_rect.right() - 20.0);
                assert!(rules[0].1.x > rules[0].0.x, "left rule should be visible");
                assert!(rules[1].1.x > rules[1].0.x, "right rule should be visible");
            }
        }
    }

    #[test]
    fn same_day_rows_tighten_and_measured_rows_fit_their_bubbles() {
        let ctx = egui::Context::default();
        let p = ThemeChoice::Dark.palette();
        let long = "这是一条需要换行展示的较长短信内容。".repeat(4);
        let date = 1_700_000_000_000;
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let painter = ui.painter();
            let short = measure_message_row(painter, &p, 620.0, "你好", false, date, false);
            let dated = measure_message_row(painter, &p, 620.0, "你好", false, date, true);
            let wrapped = measure_message_row(painter, &p, 620.0, &long, false, date, false);

            // Two same-day bubbles are separated by the plain band plus the
            // bottom pad, which is the whole point of measuring per row.
            let same_day_gap = MessageRowGeometry::top_band(false) + MESSAGE_BOTTOM_PAD;
            assert!(
                same_day_gap <= 12.0,
                "same-day bubbles should sit close together, gap is {same_day_gap}"
            );
            // A day pill only costs the extra band, nothing else.
            assert_eq!(dated - short, MESSAGE_BUBBLE_TOP - MESSAGE_BUBBLE_TOP_PLAIN);
            assert!(
                MessageRowGeometry::top_band(true)
                    >= MESSAGE_DATE_TOP + MESSAGE_DATE_HEIGHT + 8.0,
                "the day pill needs its own band above the bubble"
            );
            assert!(
                wrapped > short,
                "a message that wraps to two lines needs more height ({wrapped} vs {short})"
            );

            // The painter draws exactly what the measurement reserved.
            let geometry = message_row_geometry(painter, &p, 620.0, "你好", false, date);
            assert_eq!(geometry.row_height(false), short);
            let row = Rect::from_min_size(Pos2::new(20.0, 120.0), Vec2::new(620.0, short));
            let bubble_top = row.top() + MessageRowGeometry::top_band(false);
            assert!(
                bubble_top + geometry.bubble_height + MESSAGE_BOTTOM_PAD <= row.bottom(),
                "the bubble must fit inside the row it was measured for"
            );
        });
        output.textures_delta.clear();
    }

    #[test]
    fn sidebar_pill_glides_to_a_new_row_and_snaps_when_its_row_moves() {
        let duration = 0.18f32;
        let mut pill = SidebarPill::new("mode:all", 10.0);
        assert_eq!(pill.follow("mode:all", 10.0, 1.0, duration), (10.0, false));

        // Selection moves to another row: it starts at the old y and eases
        // across to the new row.
        let (start_y, animating) = pill.follow("mode:unread", 100.0, 2.0, duration);
        assert_eq!(start_y, 10.0);
        assert!(animating);
        let (mid_y, animating) = pill.follow("mode:unread", 100.0, 2.0 + duration as f64 * 0.5, duration);
        assert!(animating);
        assert!(mid_y > 10.0 && mid_y < 100.0, "mid_y={mid_y}");
        let (end_y, animating) = pill.follow("mode:unread", 100.0, 2.5, duration);
        assert_eq!(end_y, 100.0);
        assert!(!animating);

        // Same selection scrolled elsewhere follows immediately (no lag).
        let (snapped, animating) = pill.follow("mode:unread", 140.0, 2.6, duration);
        assert_eq!(snapped, 140.0);
        assert!(!animating);

        // Reversing mid-flight starts from the current on-screen position.
        pill.follow("mode:all", 10.0, 3.0, duration);
        let t_mid = 3.0 + duration as f64 * 0.5;
        let (mid_y, _) = pill.follow("mode:all", 10.0, t_mid, duration);
        let (reversed_y, animating) = pill.follow("mode:unread", 100.0, t_mid, duration);
        assert!(
            (reversed_y - mid_y).abs() < 0.01,
            "must not jump: {reversed_y} vs {mid_y}"
        );
        assert!(animating);

        // Reduced motion (zero duration) jumps straight to the new row.
        let (instant_y, animating) = pill.follow("mode:all", 10.0, 4.0, 0.0);
        assert_eq!(instant_y, 10.0);
        assert!(!animating);
    }

    #[test]
    fn expanded_sidebar_is_resizable_while_compact_rail_stays_fixed() {
        assert_eq!(
            sidebar_sizing(false),
            SidebarSizing {
                resizable: true,
                width: 236.0,
                min: 200.0,
                max: 340.0,
            }
        );
        assert_eq!(
            sidebar_sizing(true),
            SidebarSizing {
                resizable: false,
                width: 64.0,
                min: 64.0,
                max: 64.0,
            }
        );
        assert!(MIN_WIDTH - SIDEBAR_WIDTH_MAX >= 560.0);
    }

    fn run_sidebar_frame(
        ctx: &egui::Context,
        time: f64,
        events: Vec<egui::Event>,
    ) -> f32 {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                Vec2::new(1002.0, 807.0),
            )),
            time: Some(time),
            events,
            ..Default::default()
        };
        let mut width = 0.0;
        let mut output = ctx.run_ui(raw, |ui| {
            let panel = sidebar_panel(false).show(ui, |ui| {
                // A panel's outer width is driven by its content: fill the
                // available width the way the real sidebar rows do.
                ui.allocate_space(Vec2::new(ui.available_width(), 600.0));
            });
            width = panel.response.rect.width();
            egui::CentralPanel::default().show(ui, |ui| {
                ui.allocate_space(Vec2::new(400.0, 600.0));
            });
        });
        output.textures_delta.clear();
        width
    }

    #[test]
    fn dragging_the_expanded_sidebar_handle_actually_resizes_it() {
        let ctx = egui::Context::default();
        let initial = run_sidebar_frame(&ctx, 0.0, vec![]);
        let start = Pos2::new(236.0, 300.0);
        let pressed = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        run_sidebar_frame(
            &ctx,
            0.1,
            vec![egui::Event::PointerMoved(start), pressed(start, true)],
        );
        let mut widest = initial;
        for (index, x) in [250.0_f32, 270.0, 290.0, 310.0].into_iter().enumerate() {
            let pos = Pos2::new(x, 300.0);
            let width = run_sidebar_frame(
                &ctx,
                0.2 + index as f64 * 0.1,
                vec![egui::Event::PointerMoved(pos)],
            );
            assert!(
                width > initial && width >= widest,
                "drag move to {x} should widen the sidebar; initial={initial}, widest={widest}, width={width}"
            );
            widest = width;
        }
        assert!(
            widest > initial + 20.0,
            "the sidebar should follow the full drag; initial={initial}, widest={widest}"
        );
        let end = Pos2::new(310.0, 300.0);
        let resized = run_sidebar_frame(
            &ctx,
            0.7,
            vec![pressed(end, false), egui::Event::PointerGone],
        );
        assert!(
            (200.0..=340.0).contains(&resized) && resized > initial + 20.0,
            "released sidebar should stay widened within its bounds; initial={initial}, resized={resized}"
        );
        let persisted = run_sidebar_frame(&ctx, 0.8, vec![]);
        assert!(
            (persisted - resized).abs() < 1.0,
            "sidebar width should stay put after release; resized={resized}, persisted={persisted}"
        );
    }

    #[test]
    fn selection_slices_unicode_by_character_not_byte() {
        let ctx = egui::Context::default();
        let body = "验证码 628491 🔑";
        let mut output = ctx.run_ui(Default::default(), |ui| {
            ui.label(body);
            let response = ui.response().clone();
            let state = egui::widgets::text_edit::TextEditState::default();
            let expected = [("628491", 4, 10), ("🔑", 11, 12)];
            for (want, start, end) in expected {
                let mut state = egui::TextEdit::load_state(ui.ctx(), response.id).unwrap_or_else(|| state.clone());
                state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(start),
                    egui::text::CCursor::new(end),
                )));
                egui::TextEdit::store_state(ui.ctx(), response.id, state);
                assert_eq!(message_edit_selection(ui, &response, body), Some(want));
            }
            let mut state = egui::TextEdit::load_state(ui.ctx(), response.id).unwrap_or(state);
            state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(12),
                egui::text::CCursor::new(99),
            )));
            egui::TextEdit::store_state(ui.ctx(), response.id, state);
            assert_eq!(message_edit_selection(ui, &response, body), None);
            ui.input_mut(|i| i.events.push(egui::Event::Copy));
        });
        output.textures_delta.clear();
    }

    #[test]
    fn thread_bodies_keep_full_text_and_wrap_without_elision() {
        let long = "这是一条需要完整显示的长短信，包含多段内容，不能因为窗口宽度被截断。".repeat(12);
        assert_eq!(message_body_text(&long), long);
        assert!(
            !message_body_text("   ").is_empty(),
            "empty bodies get a readable label"
        );
        let ctx = egui::Context::default();
        let p = ThemeChoice::Dark.palette();
        let long_ascii =
            "This long message body must remain complete and wrap over several rows. ".repeat(8);
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let geometry = message_row_geometry(
                ui.painter(),
                &p,
                620.0,
                &long_ascii,
                false,
                1_700_000_000_000,
            );
            assert!(!geometry.body.elided);
            assert!(geometry.body.rows.len() > 2);
            assert!(geometry.bubble_height > 48.0);
            assert_eq!(
                geometry.row_height(true),
                MessageRowGeometry::top_band(true) + geometry.bubble_height + MESSAGE_BOTTOM_PAD
            );
        });
        output.textures_delta.clear();
    }
}
