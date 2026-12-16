//! Painted pages for the native shell. Everything here talks to the same
//! controller/query API as before; only presentation changed.

use super::design::{self, ButtonKind, Icon, Palette};
use super::*;
use eframe::egui::text::LayoutJob;
use eframe::egui::{
    self, Align, CornerRadius, Layout, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2,
};

const SIDEBAR_ROW_HEIGHT: f32 = 38.0;
const SIDEBAR_ROW_HEIGHT_COMPACT: f32 = 40.0;

impl NativeApp {
    pub(super) fn header(&mut self, ui: &mut Ui, action: &mut Option<UiAction>) {
        let p = self.theme.palette();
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
                        let refresh_tip = tl("刷新", "Refresh", "更新");
                        if compact {
                            if design::icon_button(ui, &p, Icon::Sync, &sync_tip, false).clicked() {
                                *action = Some(UiAction::SyncAll);
                            }
                            if design::icon_button(ui, &p, Icon::Refresh, &refresh_tip, false)
                                .clicked()
                            {
                                *action = Some(UiAction::Reload);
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
                            if design::icon_button(ui, &p, Icon::Refresh, &refresh_tip, false)
                                .clicked()
                            {
                                *action = Some(UiAction::Reload);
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
        if !self.appearance_open {
            return;
        }
        let close = appearance_popover(
            ui.ctx(),
            appearance_rect.unwrap_or(bar_rect),
            &p,
            self.theme,
            self.ui_scale,
            action,
        );
        if close {
            self.appearance_open = false;
        }
    }

    pub(super) fn sidebar(&self, ui: &mut Ui, action: &mut Option<UiAction>) {
        let p = self.theme.palette();
        let compact = design::compact_shell(ui.ctx().viewport_rect().width());
        let phones = phone_entries(&self.snapshot);
        let footer_height = sidebar_footer_height(compact, self.last_error.is_some());

        let panel = egui::Panel::left("native-sidebar")
            .exact_size(design::sidebar_width(compact))
            .frame(
                egui::Frame::new()
                    .fill(p.sidebar)
                    .inner_margin(egui::Margin::symmetric(if compact { 8 } else { 12 }, 10)),
            )
            .show(ui, |ui| {
                let body_height = (ui.available_height() - footer_height).max(120.0);
                egui::ScrollArea::vertical()
                    .id_salt("native-sidebar-body")
                    .auto_shrink([false, false])
                    .max_height(body_height)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        if !compact {
                            sidebar_section_label(ui, &p, &tr("视图"));
                        }
                        for mode in ViewMode::ALL_MODES {
                            let label = i18n::t(mode_label(mode), &[]);
                            let count = self.counts.for_mode(mode).to_string();
                            let tip = format!("{label} · {count}");
                            if sidebar_row(
                                ui,
                                &p,
                                mode_icon(mode),
                                &label,
                                Some(&count),
                                self.filter.mode == mode,
                                compact,
                                &tip,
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
                        ) {
                            *action = Some(UiAction::SetPhone(None));
                        }
                        for (id, name) in &phones {
                            let selected = self.filter.phone_id.as_deref() == Some(id.as_str());
                            if sidebar_row(
                                ui, &p, Icon::Phone, name, None, selected, compact, name,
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
                        ) {
                            *action = Some(UiAction::SetSim(None));
                        }
                        for sim in &self.sims {
                            let label = sim_label(sim);
                            let selected = self.filter.sim.as_deref() == Some(sim.key.as_str());
                            if sidebar_row(
                                ui, &p, Icon::Sim, &label, None, selected, compact, &label,
                            ) {
                                *action = Some(UiAction::SetSim(Some(sim.key.clone())));
                            }
                        }
                    });

                ui.add_space(4.0);
                let (line, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                ui.painter().rect_filled(line, 0.0, p.border);
                ui.add_space(6.0);
                ui.spacing_mut().item_spacing.y = 2.0;
                for (icon, label, nav_action) in [
                    (Icon::Settings, tr("设置"), UiAction::OpenSettings),
                    (Icon::Devices, tr("设备"), UiAction::OpenDevices),
                    (Icon::Info, tr("关于"), UiAction::OpenAbout),
                ] {
                    if sidebar_row(ui, &p, icon, &label, None, false, compact, &label) {
                        *action = Some(nav_action);
                    }
                }

                if let Some(error) = &self.last_error {
                    ui.add_space(4.0);
                    if compact {
                        let (area, _) =
                            ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
                        design::paint_icon(
                            ui.painter(),
                            Rect::from_center_size(area.center(), Vec2::splat(16.0)),
                            Icon::Warn,
                            p.danger,
                            1.6,
                        );
                        ui.interact(
                            area,
                            ui.scope_id().with("native-sidebar-warning"),
                            Sense::hover(),
                        )
                        .on_hover_text(error);
                    } else {
                        egui::Frame::new()
                            .fill(p.danger_soft)
                            .corner_radius(9.0)
                            .inner_margin(egui::Margin::symmetric(10, 8))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width().max(60.0));
                                design::wrapped_label(
                                    ui,
                                    &p,
                                    &preview(error, 140),
                                    11.5,
                                    p.danger,
                                );
                            });
                    }
                }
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

    pub(super) fn central(&mut self, ui: &mut Ui, action: &mut Option<UiAction>) {
        if let Some(address) = self.filter.address.clone() {
            self.detail_ui(ui, &address, action);
        } else {
            self.conversation_list_ui(ui, action);
        }
    }

    pub(super) fn conversation_list_ui(
        &mut self,
        ui: &mut Ui,
        action: &mut Option<UiAction>,
    ) {
        let p = self.theme.palette();
        let available = ui.available_width();
        let meta = conversation_counts(
            self.conversation_total,
            self.counts.for_mode(self.filter.mode),
        );
        let meta_width = design::text_width(ui, &meta, 12.0);
        let show_meta = available >= 520.0;
        let search_width =
            (available - 40.0 - if show_meta { meta_width + 16.0 } else { 0.0 })
                .clamp(180.0, 420.0);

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

        if self.conversation_total == 0 {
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
        let reserve = if note.is_some() { 30.0 } else { 0.0 };
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt("native-conversations")
            .auto_shrink([false, false])
            .max_height((ui.available_height() - reserve).max(120.0));
        if self.scroll_top {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        scroll.show_rows(ui, CONVERSATION_ROW_HEIGHT, count, |ui, range| {
            for index in range {
                let row = &rows[index];
                let (rect, response) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), CONVERSATION_ROW_HEIGHT),
                    Sense::click(),
                );
                paint_conversation_row(ui, &p, row, rect, response.hovered());
                let clicked = response.clicked();
                let _ = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                if clicked {
                    *action = Some(UiAction::OpenConversation(row.address.clone()));
                }
            }
        });
        self.scroll_top = false;

        if let Some(note) = note {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_space(16.0);
                ui.add(egui::Label::new(
                    RichText::new(&note).size(11.5).color(p.faint),
                ));
            });
        }
    }

    pub(super) fn detail_ui(
        &mut self,
        ui: &mut Ui,
        address: &str,
        action: &mut Option<UiAction>,
    ) {
        let p = self.theme.palette();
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
                design::avatar(ui.painter(), avatar_rect.center(), 19.0, address);
                let remaining = (ui.available_width() - 18.0).max(80.0);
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
            paint_empty_state(ui, &p, Icon::Inbox, &tr("没有匹配的短信"));
            return;
        }

        let controller = self.controller.clone();
        let filter = self.filter.clone();
        let total = self.detail_total;
        let scroll = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .max_height(ui.available_height())
            .id_salt("native-message-detail")
            .stick_to_bottom(true);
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
                let date = row.get("date").and_then(Value::as_i64).unwrap_or(0);
                let today = day_key(date);
                let show_day = previous_day != Some(today);
                let (rect, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), MESSAGE_ROW_HEIGHT),
                    Sense::hover(),
                );
                paint_message_row(ui.painter(), &p, rect, row, date, show_day);
                previous_day = Some(today);
            }
        });
        self.scroll_top = false;
    }

    pub(super) fn subpage_bar(&self, ui: &mut Ui, title: &str, action: &mut Option<UiAction>) {
        let p = self.theme.palette();
        let bar = egui::Panel::top("native-subpage-bar")
            .exact_size(58.0)
            .frame(
                egui::Frame::new()
                    .fill(p.topbar)
                    .inner_margin(egui::Margin::symmetric(20, 0)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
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

    pub(super) fn settings_page(&mut self, ui: &mut Ui, action: &mut Option<UiAction>) {
        self.subpage_bar(ui, &tr("设置"), action);
        let p = self.theme.palette();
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

        subpage_scroll(ui, &p, 920.0, |ui| {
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
                    let (rect, _) =
                        ui.allocate_exact_size(Vec2::new(72.0, 30.0), Sense::hover());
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
                    design::labeled_row(ui, &p, &tr(label), 64.0, 42.0, |ui| {
                        if design::toggle_switch(ui, &p, value).clicked() {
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
                        if design::pill(ui, &p, &label, (current - day).abs() < 1e-6).clicked() {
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
                        if design::pill(ui, &p, &label, (current - day).abs() < 1e-6).clicked() {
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
                    egui::Frame::new()
                        .fill(p.danger_soft)
                        .corner_radius(10.0)
                        .inner_margin(egui::Margin::symmetric(14, 12))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            design::wrapped_label(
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
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                if design::button(ui, &p, &tr("确认"), ButtonKind::Danger)
                                    .clicked()
                                {
                                    *action = Some(UiAction::ConfirmClear);
                                }
                                if design::button(ui, &p, &tr("取消"), ButtonKind::Secondary)
                                    .clicked()
                                {
                                    *action = Some(UiAction::Reload);
                                }
                            });
                        });
                }
            });
        });
    }

    pub(super) fn devices_page(&mut self, ui: &mut Ui, action: &mut Option<UiAction>) {
        self.subpage_bar(ui, &tr("设备"), action);
        let p = self.theme.palette();
        let phones = self.snapshot["phones"].clone();
        let rename_id = self.rename_id.clone();
        let confirm_delete = self.confirm_delete.clone();
        let mut rename_text = self.rename_text.clone();
        let mut manual_add = false;

        subpage_scroll(ui, &p, 920.0, |ui| {
            let header_width = ui.available_width();
            ui.allocate_ui_with_layout(
                Vec2::new(header_width, 44.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.add(egui::Label::new(
                        RichText::new(tr("设备")).size(18.0).color(p.text),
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
                                let _ = design::text_input(
                                    ui,
                                    &p,
                                    &mut rename_text,
                                    input_width,
                                    "",
                                );
                                if design::button(
                                    ui,
                                    &p,
                                    &tl("保存", "Save", "保存"),
                                    ButtonKind::Primary,
                                )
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
                                .clicked()
                                {
                                    *action = Some(UiAction::RenameCancel);
                                }
                            } else {
                                let remaining = (ui.available_width() - 18.0).max(60.0);
                                let (info, _) = ui.allocate_exact_size(
                                    Vec2::new(remaining, 40.0),
                                    Sense::hover(),
                                );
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
                                        design::wrapped_label(ui, &p, error, 12.2, p.danger);
                                    });
                                });
                        }
                    }

                    ui.add_space(12.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                        if design::button_with_icon(
                            ui,
                            &p,
                            Icon::Sync,
                            &tr("立即同步"),
                            ButtonKind::Primary,
                        )
                        .clicked()
                        {
                            *action = Some(UiAction::SyncPhone(id.clone()));
                        }
                        if design::button(ui, &p, &tr("重命名"), ButtonKind::Secondary).clicked() {
                            *action = Some(UiAction::RenameStart(id.clone()));
                        }
                        if design::button(ui, &p, &tr("测试连接"), ButtonKind::Secondary).clicked()
                        {
                            *action = Some(UiAction::HealthCheck(id.clone()));
                        }
                        if design::button(ui, &p, &tr("重新配对"), ButtonKind::Secondary).clicked()
                        {
                            *action = Some(UiAction::StartRepair(id.clone()));
                        }
                        if design::button(ui, &p, &tr("删除这台手机"), ButtonKind::DangerGhost)
                            .clicked()
                        {
                            *action = Some(UiAction::DeletePhone(id.clone()));
                        }
                    });

                    if confirm_delete.as_deref() == Some(id.as_str()) {
                        ui.add_space(10.0);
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
                                        ui.add(egui::Label::new(
                                            RichText::new(tl(
                                                "确认删除这台手机？",
                                                "Remove this phone?",
                                                "この携帯電話を削除しますか？",
                                            ))
                                            .size(13.0)
                                            .color(p.danger),
                                        ));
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
                                                .clicked()
                                                {
                                                    *action = Some(UiAction::ConfirmDelete);
                                                }
                                            },
                                        );
                                    },
                                );
                            });
                    }
                });
            }
        });

        self.rename_text = rename_text;
        if manual_add {
            self.reset_add();
            self.page = Page::AddPhone;
        }
    }

    pub(super) fn add_phone_page(&mut self, ui: &mut Ui, action: &mut Option<UiAction>) {
        let repairing = self.add.repairing.is_some();
        let title = if repairing {
            tr("重新配对")
        } else {
            tr("配对手机")
        };
        self.subpage_bar(ui, &title, action);
        let p = self.theme.palette();

        subpage_scroll(ui, &p, 720.0, |ui| {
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
                ui.add(egui::Label::new(
                    RichText::new(tl("名称", "Name", "名前"))
                        .size(12.3)
                        .color(p.muted),
                ));
                ui.add_space(4.0);
                let _ = design::text_input(ui, &p, &mut self.add.name, field_width, "");
                ui.add_space(12.0);

                ui.add(egui::Label::new(
                    RichText::new(tl("地址", "Address", "アドレス"))
                        .size(12.3)
                        .color(p.muted),
                ));
                ui.add_space(4.0);
                let _ = design::text_input(ui, &p, &mut self.add.url, field_width, "");
                ui.add_space(12.0);

                match self.add.tab {
                    AddTab::Code => {
                        ui.add(egui::Label::new(
                            RichText::new(tr("6 位配对码（5 分钟内有效）"))
                                .size(12.3)
                                .color(p.muted),
                        ));
                        ui.add_space(4.0);
                        let _ =
                            design::text_input(ui, &p, &mut self.add.code, 200.0, "123456");
                    }
                    AddTab::Import => {
                        ui.add(egui::Label::new(
                            RichText::new("client_id").size(12.3).color(p.muted),
                        ));
                        ui.add_space(4.0);
                        let _ = design::text_input(
                            ui,
                            &p,
                            &mut self.add.client_id,
                            field_width,
                            "",
                        );
                        ui.add_space(12.0);
                        ui.add(egui::Label::new(
                            RichText::new("token").size(12.3).color(p.muted),
                        ));
                        ui.add_space(4.0);
                        let _ =
                            design::text_input(ui, &p, &mut self.add.token, field_width, "");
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
                                design::wrapped_label(ui, &p, hint, 12.2, foreground);
                            });
                        });
                }
            });
        });
    }

    pub(super) fn about_page(&mut self, ui: &mut Ui, action: &mut Option<UiAction>) {
        self.subpage_bar(ui, &tr("关于"), action);
        let p = self.theme.palette();
        let version = self
            .snapshot
            .pointer("/app/version")
            .and_then(Value::as_str)
            .unwrap_or(env!("CARGO_PKG_VERSION"))
            .to_string();
        let update = self.snapshot["app"]["update"].clone();

        subpage_scroll(ui, &p, 760.0, |ui| {
            design::card_frame(&p, 22).show(ui, |ui| {
                ui.set_width(ui.available_width());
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
                design::section_header(
                    ui,
                    &p,
                    Icon::Refresh,
                    &tl("检查更新", "Check for updates", "アップデートを確認"),
                );
                ui.add_space(12.0);
                let checking = update["checking"].as_bool().unwrap_or(false);
                if checking {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.add(egui::Spinner::new().size(14.0).color(p.accent));
                        ui.add(egui::Label::new(
                            RichText::new(tl(
                                "正在检查更新…",
                                "Checking for updates…",
                                "アップデートを確認中…",
                            ))
                            .size(13.0)
                            .color(p.muted),
                        ));
                    });
                } else if design::button_with_icon(
                    ui,
                    &p,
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
                    design::divider(ui, &p);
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
                            design::wrapped_label(ui, &p, notes, 12.5, p.muted);
                        }
                    }
                    ui.add_space(10.0);
                    let apply_label = i18n::t("更新到 {v}", &[("v", &v)]);
                    if design::button_with_icon(
                        ui,
                        &p,
                        Icon::Check,
                        &apply_label,
                        ButtonKind::Primary,
                    )
                    .clicked()
                    {
                        *action = Some(UiAction::ApplyUpdate);
                    }
                }
            });
        });
    }
}

/// Floating appearance panel anchored below the header button. Painted in an
/// `Area` so it never shifts the layout of the main shell.
fn appearance_popover(
    ctx: &egui::Context,
    anchor: Rect,
    p: &Palette,
    theme: ThemeChoice,
    ui_scale: f64,
    action: &mut Option<UiAction>,
) -> bool {
    const WIDTH: f32 = 276.0;
    let screen = ctx.viewport_rect();
    let max_x = (screen.right() - WIDTH - 12.0).max(screen.left() + 12.0);
    let x = (anchor.right() - WIDTH).clamp(screen.left() + 12.0, max_x);
    let y = (anchor.bottom() + 8.0).min((screen.bottom() - 210.0).max(screen.top() + 8.0));

    let area = egui::Area::new(egui::Id::unique("native-appearance-popover"))
        .order(egui::Order::Foreground)
        .fixed_pos(Pos2::new(x, y))
        .show(ctx, |ui| {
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
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::new(74.0, 32.0), Sense::hover());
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

fn subpage_scroll(ui: &mut Ui, p: &Palette, max_width: f32, add: impl FnOnce(&mut Ui)) {
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(p.bg))
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("native-subpage-scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add_space(22.0);
                    content_column(ui, max_width, add);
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

fn sidebar_footer_height(compact: bool, has_error: bool) -> f32 {
    let row = if compact {
        SIDEBAR_ROW_HEIGHT_COMPACT
    } else {
        SIDEBAR_ROW_HEIGHT
    };
    let base = row * 3.0 + 11.0;
    if !has_error {
        base
    } else if compact {
        base + 34.0
    } else {
        base + 62.0
    }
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
) -> bool {
    let height = if compact {
        SIDEBAR_ROW_HEIGHT_COMPACT
    } else {
        SIDEBAR_ROW_HEIGHT
    };
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let hovered = response.hovered();
    if selected {
        ui.painter().rect_filled(rect, 10.0, p.accent_soft);
    } else if hovered {
        ui.painter().rect_filled(rect, 10.0, p.surface_hover);
    }
    let icon_color = if selected {
        p.accent
    } else if hovered {
        p.text
    } else {
        p.muted
    };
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
        design::paint_text(
            ui.painter(),
            text_rect,
            label,
            13.2,
            if selected { p.accent } else { p.text },
            Align::Min,
        );
        if let Some(text) = trailing {
            let badge = Rect::from_min_size(
                Pos2::new(rect.right() - 10.0 - trailing_width, rect.center().y - 10.0),
                Vec2::new(trailing_width, 20.0),
            );
            ui.painter().rect_filled(
                badge,
                10.0,
                if selected { p.accent } else { p.surface_alt },
            );
            design::paint_centered_text(
                ui.painter(),
                badge.center(),
                text,
                11.0,
                if selected { p.accent_text } else { p.muted },
            );
        }
    }
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tooltip)
        .clicked()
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
                    let response = ui.add_sized(
                        [edit_width, 20.0],
                        egui::TextEdit::singleline(text)
                            .frame(egui::Frame::NONE)
                            .hint_text(
                                RichText::new(tr("搜索号码或内容"))
                                    .size(13.0)
                                    .color(p.faint),
                            )
                            .font(design::font(13.0))
                            .text_color(p.text)
                            .margin(egui::Margin::same(0))
                            .desired_width(edit_width),
                    );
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
    let focused = edit_response.map(|r| r.has_focus()).unwrap_or(false);
    let border = if focused {
        p.accent
    } else if frame.response.hovered() {
        p.border_strong
    } else {
        p.input_border
    };
    ui.painter().rect_stroke(
        frame.response.rect,
        10.0,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    (changed, cleared)
}

fn paint_empty_state(ui: &mut Ui, p: &Palette, icon: Icon, text: &str) {
    let width = ui.available_width().max(1.0);
    let height = ui.available_height().max(1.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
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
    hovered: bool,
) {
    let painter = ui.painter();
    let rect = full_rect.shrink2(Vec2::new(10.0, 4.0));
    if hovered {
        painter.rect_filled(rect, 12.0, p.surface_hover);
    }
    let avatar_center = Pos2::new(rect.left() + 27.0, rect.center().y);
    design::avatar(painter, avatar_center, 21.0, &row.address);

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

fn paint_message_row(
    painter: &egui::Painter,
    p: &Palette,
    full_rect: Rect,
    row: &Value,
    date: i64,
    show_day: bool,
) {
    if show_day {
        let label = day_label(date);
        let day_galley = painter.layout_no_wrap(label, design::font(11.0), p.muted);
        let pill = Rect::from_center_size(
            Pos2::new(full_rect.center().x, full_rect.top() + 14.0),
            Vec2::new((day_galley.size().x + 24.0).clamp(56.0, 240.0), 20.0),
        );
        painter.rect_filled(pill, 10.0, p.surface_alt);
        painter.rect_stroke(
            pill,
            10.0,
            Stroke::new(1.0, p.border),
            StrokeKind::Inside,
        );
        let position = Pos2::new(
            pill.center().x - day_galley.size().x * 0.5,
            pill.center().y - day_galley.size().y * 0.5,
        );
        painter.galley(position, day_galley, p.muted);
    }

    let top = full_rect.top() + if show_day { 24.0 } else { 8.0 };
    let left_limit = full_rect.left() + 20.0;
    let right_limit = full_rect.right() - 20.0;
    let available_width = (right_limit - left_limit).max(120.0);
    let max_bubble_width = (available_width * 0.74).clamp(220.0, 680.0).min(available_width);

    let outgoing = row.get("type").and_then(Value::as_str) == Some("sent");
    let raw_body = row.get("body").and_then(Value::as_str).unwrap_or("");
    let body = preview(raw_body, 180);
    let body_text = if body.is_empty() {
        tl("（空短信）", "(empty message)", "（空メッセージ）")
    } else {
        body
    };
    let text_color = if outgoing {
        p.bubble_out_text
    } else {
        p.text
    };
    let mut job = LayoutJob::simple(
        body_text,
        design::font(13.0),
        text_color,
        (max_bubble_width - 24.0).max(40.0),
    );
    job.wrap.max_rows = 2;
    job.wrap.overflow_character = Some('…');
    job.wrap.break_anywhere = false;
    job.break_on_newline = false;
    let body_galley = painter.layout_job(job);
    let body_size = body_galley.size();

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
    let stamp_galley = if stamp_text.is_empty() {
        None
    } else {
        Some(painter.layout_no_wrap(stamp_text, design::font(10.8), stamp_color))
    };
    let stamp_width = stamp_galley
        .as_ref()
        .map(|galley| galley.size().x)
        .unwrap_or(0.0);
    let stamp_height = stamp_galley
        .as_ref()
        .map(|galley| galley.size().y)
        .unwrap_or(0.0);
    let gap = if stamp_galley.is_some() { 2.0 } else { 0.0 };
    let pad = 6.0;
    let bubble_width = (body_size.x + 24.0)
        .max(stamp_width + 24.0)
        .max(62.0)
        .min(max_bubble_width);
    let max_height = (full_rect.bottom() - 2.0 - top).max(40.0);
    let bubble_height = (pad * 2.0 + body_size.y + gap + stamp_height).min(max_height);
    let bubble_left = if outgoing {
        right_limit - bubble_width
    } else {
        left_limit
    };
    let bubble = Rect::from_min_size(
        Pos2::new(bubble_left, top),
        Vec2::new(bubble_width, bubble_height),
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
    painter.galley(
        Pos2::new(bubble.left() + 12.0, bubble.top() + pad),
        body_galley,
        text_color,
    );
    if let Some(galley) = stamp_galley {
        painter.galley(
            Pos2::new(
                bubble.left() + 12.0,
                bubble.top() + pad + body_size.y + gap,
            ),
            galley,
            stamp_color,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_badge_stays_a_compact_pill_inside_the_header_row() {
        let ctx = egui::Context::default();
        let _ = ctx.run_ui(Default::default(), |ui| {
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
    }
}
