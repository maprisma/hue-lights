pub mod ask_ai;
pub mod help;
pub mod lights;
pub mod map;
pub mod rules;
pub mod schedules;
pub mod settings;
pub mod synth;
pub mod theme;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use egui::{Color32, Frame, Margin, RichText, Rounding, Stroke, ViewportCommand};
use serde_json::{json, Value};

use crate::demo::demo_snapshot;
use crate::helper::HelperHandle;
use crate::i18n::{error_text, set_language, tr};
use crate::model::{toggle_all_on_payload, Config, MainTab, Snapshot};
use crate::tray::{AppTray, TrayAction, TrayVisualState};
use crate::tray_autostart::{is_autostart_enabled, poll_show_requested};

use ask_ai::{render_ask_ai_bar, AskAiState};
use help::render_help_panel;
use lights::{render_lights_tab, LightsTabState};
use map::{render_map_tab, MapTabState};
use rules::{render_rules_tab, RulesTabState};
use schedules::{render_schedules_tab, SchedulesTabState};
use settings::{render_settings_panel, SettingsState, RUN_VALUE};
use synth::render_synth_tab;
use theme::{apply_visuals, enable_dark_titlebar, palette_for_skin};

pub struct LightsApp {
    config: Config,
    shared: Arc<Mutex<Snapshot>>,
    runtime_error: Arc<Mutex<Option<String>>>,
    helper: Option<HelperHandle>,
    tray: Option<AppTray>,
    demo_mode: bool,
    demo_snap: Snapshot,
    tab: MainTab,
    show_settings: bool,
    show_help: bool,
    confirm_all_on_open: bool,
    window_visible: bool,
    hide_pending_frames: u8,
    allow_close: bool,
    lights_state: LightsTabState,
    map_state: MapTabState,
    schedules_state: SchedulesTabState,
    rules_state: RulesTabState,
    settings_state: SettingsState,
    ask_ai_state: AskAiState,
}

impl LightsApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        mut config: Config,
        shared: Arc<Mutex<Snapshot>>,
        runtime_error: Arc<Mutex<Option<String>>>,
        helper: Option<HelperHandle>,
        start_in_tray: bool,
        demo_mode: bool,
        initial_tab: MainTab,
    ) -> Self {
        set_language(&config.language);
        apply_visuals(&cc.egui_ctx, &config.skin, &config.font_scale);
        enable_dark_titlebar(cc);

        let autostart_in_tray = is_autostart_enabled(RUN_VALUE);
        if autostart_in_tray && !config.permanent_tray {
            config.permanent_tray = true;
            let _ = config.save();
        }
        let tray = if (config.permanent_tray || start_in_tray) && !demo_mode {
            AppTray::new()
        } else {
            None
        };
        let window_visible = !(start_in_tray && tray.is_some());
        if !window_visible {
            if let Some(ref h) = helper {
                h.send(json!({"cmd": "closed"}));
            }
        } else if start_in_tray {
            cc.egui_ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        }

        let mut settings_state = SettingsState::default();
        settings_state.autostart_in_tray = autostart_in_tray;

        Self {
            config,
            shared,
            runtime_error,
            helper,
            tray,
            demo_mode,
            demo_snap: demo_snapshot(),
            tab: initial_tab,
            show_settings: false,
            show_help: false,
            confirm_all_on_open: false,
            window_visible,
            hide_pending_frames: if window_visible { 0 } else { 2 },
            allow_close: false,
            lights_state: LightsTabState::default(),
            map_state: MapTabState::default(),
            schedules_state: SchedulesTabState::default(),
            rules_state: RulesTabState::default(),
            settings_state,
            ask_ai_state: AskAiState::default(),
        }
    }

    fn send_cmd(&self, cmd: Value) {
        if self.demo_mode {
            return;
        }
        if let Some(ref h) = self.helper {
            h.send(cmd);
        }
    }

    fn show_window(&mut self, ctx: &egui::Context) {
        self.hide_pending_frames = 0;
        self.window_visible = true;
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
        self.send_cmd(json!({"cmd": "open"}));
    }

    fn hide_to_tray(&mut self, ctx: &egui::Context) {
        self.hide_pending_frames = 0;
        self.window_visible = false;
        ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        self.send_cmd(json!({"cmd": "closed"}));
    }

    fn handle_tray(&mut self, ctx: &egui::Context, snap: &Snapshot) {
        let actions = self.tray.as_ref().map(|t| t.poll_actions()).unwrap_or_default();
        for act in actions {
            match act {
                TrayAction::ToggleWindow => {
                    if self.window_visible {
                        self.hide_to_tray(ctx);
                    } else {
                        self.show_window(ctx);
                    }
                }
                TrayAction::AllOn => {
                    if self.config.confirm_all_on {
                        self.confirm_all_on_open = true;
                        self.show_window(ctx);
                    } else {
                        self.send_cmd(toggle_all_on_payload(&self.config.exclude_all_on));
                    }
                }
                TrayAction::AllOff => self.send_cmd(json!({"cmd": "all_off"})),
                TrayAction::Refresh => self.send_cmd(json!({"cmd": "refresh"})),
                TrayAction::OpenSettings => {
                    self.show_settings = true;
                    self.show_help = false;
                    self.show_window(ctx);
                }
                TrayAction::Quit => {
                    self.allow_close = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }
        if let Some(ref mut t) = self.tray {
            let vstate = if !snap.pair_ip.is_empty() {
                TrayVisualState::Pairing
            } else if !snap.error.is_empty() {
                TrayVisualState::Error
            } else if snap.on_count > 0 {
                TrayVisualState::Lit
            } else {
                TrayVisualState::Off
            };
            let tooltip = if self.config.show_count {
                format!("Maprisma Lights — {}/{} on", snap.on_count, snap.light_count)
            } else {
                "Maprisma Lights".to_string()
            };
            t.update(vstate, &tooltip);
        }
    }
}

fn send_cmd_opt(helper: &Option<HelperHandle>, demo_mode: bool, cmd: Value) {
    if demo_mode {
        return;
    }
    if let Some(ref h) = *helper {
        h.send(cmd);
    }
}

impl eframe::App for LightsApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.hide_pending_frames > 0 {
            self.hide_pending_frames -= 1;
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        }

        let (show_req, tab_idx) = poll_show_requested();
        if let Some(idx) = tab_idx {
            self.tab = match idx {
                1 => MainTab::Map,
                2 => MainTab::Schedules,
                3 => MainTab::Rules,
                4 => MainTab::Synth,
                _ => MainTab::Lights,
            };
        }
        if show_req {
            self.show_settings = false;
            self.show_window(ctx);
        }

        let snap = if self.demo_mode {
            self.demo_snap.clone()
        } else {
            self.shared.lock().map(|g| g.clone()).unwrap_or_default()
        };
        let rt_err = self.runtime_error.lock().ok().and_then(|g| g.clone());

        self.handle_tray(ctx, &snap);

        if ctx.input(|i| i.viewport().close_requested()) {
            let keep_hidden = self.config.permanent_tray && self.tray.is_some();
            if !self.allow_close && keep_hidden {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.hide_to_tray(ctx);
            }
        }

        // Persist resized window geometry cleanly
        if let Some(inner) = ctx.input(|i| i.viewport().inner_rect) {
            let w = inner.width();
            let h = inner.height();
            if (w - self.config.window_w).abs() > 24.0 || (h - self.config.window_h).abs() > 24.0 {
                self.config.window_w = w;
                self.config.window_h = h;
                let _ = self.config.save();
            }
        }

        ctx.request_repaint_after(Duration::from_millis(if self.window_visible {
            if snap.synth.running { 80 } else { 400 }
        } else {
            1000
        }));

        let pal = palette_for_skin(&self.config.skin);

        egui::CentralPanel::default()
            .frame(Frame::none().fill(pal.bg).inner_margin(Margin::same(12.0)))
            .show(ctx, |ui| {
                // Header strip
                ui.horizontal(|ui| {
                    let (bulb_rect, _) = ui.allocate_exact_size(egui::Vec2::splat(18.0), egui::Sense::hover());
                    crate::ui::theme::draw_lamp_glyph(
                        ui.painter(),
                        bulb_rect.center(),
                        7.5,
                        "bulb",
                        pal.accent,
                        snap.on_count > 0,
                    );
                    ui.label(RichText::new("Maprisma Lights").strong().size(16.0).color(pal.text_pri));
                    if snap.light_count > 0 {
                        ui.label(
                            RichText::new(format!("{}/{} on", snap.on_count, snap.light_count))
                                .size(12.0)
                                .color(if snap.on_count > 0 { pal.accent } else { pal.text_dim }),
                        );
                    }
                    if self.demo_mode {
                        ui.label(RichText::new("[PREVIEW]").size(10.5).color(pal.accent));
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let gear_btn = egui::Button::new(RichText::new("⚙").size(14.0))
                            .fill(if self.show_settings { pal.accent } else { pal.card });
                        if ui.add(gear_btn).clicked() {
                            self.show_settings = !self.show_settings;
                            self.show_help = false;
                        }

                        let help_btn = egui::Button::new(RichText::new("?").size(13.5))
                            .fill(if self.show_help { pal.accent } else { pal.card });
                        if ui.add(help_btn).clicked() {
                            self.show_help = !self.show_help;
                            self.show_settings = false;
                        }

                        if ui.button("↻").on_hover_text(tr("Refresh")).clicked() {
                            self.send_cmd(json!({"cmd": "refresh"}));
                        }

                        if !snap.rooms.is_empty() {
                            if ui
                                .add(egui::Button::new(RichText::new(tr("All Off")).size(12.0)).fill(pal.card))
                                .clicked()
                            {
                                self.send_cmd(json!({"cmd": "all_off"}));
                            }
                            if ui
                                .add(
                                    egui::Button::new(RichText::new(tr("All On")).size(12.0).color(Color32::BLACK))
                                        .fill(pal.accent),
                                )
                                .clicked()
                            {
                                if self.config.confirm_all_on {
                                    self.confirm_all_on_open = true;
                                } else {
                                    self.send_cmd(toggle_all_on_payload(&self.config.exclude_all_on));
                                }
                            }
                        }
                    });
                });

                if self.confirm_all_on_open {
                    ui.add_space(6.0);
                    Frame::none()
                        .fill(pal.warn.linear_multiply(0.16))
                        .stroke(Stroke::new(1.0, pal.warn))
                        .rounding(Rounding::same(8.0))
                        .inner_margin(Margin::same(8.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(tr("Turn all included rooms on?"));
                                if ui.button(tr("Confirm")).clicked() {
                                    self.confirm_all_on_open = false;
                                    self.send_cmd(toggle_all_on_payload(&self.config.exclude_all_on));
                                }
                                if ui.button(tr("Cancel")).clicked() {
                                    self.confirm_all_on_open = false;
                                }
                            });
                        });
                }

                // Runtime / backend errors
                if let Some(ref rerr) = rt_err {
                    ui.add_space(6.0);
                    Frame::none()
                        .fill(pal.err.linear_multiply(0.15))
                        .stroke(Stroke::new(1.0, pal.err))
                        .rounding(Rounding::same(8.0))
                        .inner_margin(Margin::same(8.0))
                        .show(ui, |ui| {
                            ui.label(RichText::new(rerr).color(pal.err));
                        });
                } else if !snap.error.is_empty() {
                    let msg = error_text(&snap.error_code, &snap.error_args, &snap.error);
                    if !msg.is_empty() {
                        ui.add_space(6.0);
                        Frame::none()
                            .fill(pal.err.linear_multiply(0.14))
                            .stroke(Stroke::new(1.0, pal.err))
                            .rounding(Rounding::same(8.0))
                            .inner_margin(Margin::same(8.0))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(msg).color(pal.err));
                                    if ui.small_button(tr("Retry")).clicked() {
                                        self.send_cmd(json!({"cmd": "refresh"}));
                                    }
                                });
                            });
                    }
                }

                ui.add_space(8.0);

                if self.config.ask_ai && !self.show_settings && !self.show_help {
                    let helper = &self.helper;
                    let demo = self.demo_mode;
                    let cmd_fn = |v| send_cmd_opt(helper, demo, v);
                    render_ask_ai_bar(ui, &pal, &snap, &self.config, &mut self.ask_ai_state, &cmd_fn);
                    ui.add_space(8.0);
                }

                if self.show_settings {
                    let mut close = false;
                    let helper = &self.helper;
                    let demo = self.demo_mode;
                    let cmd_fn = |v| send_cmd_opt(helper, demo, v);
                    render_settings_panel(
                        ui,
                        ctx,
                        &pal,
                        &snap,
                        &mut self.config,
                        &mut self.tray,
                        &mut self.settings_state,
                        &cmd_fn,
                        &mut close,
                    );
                    if close {
                        self.show_settings = false;
                    }
                    return;
                }

                if self.show_help {
                    let mut close = false;
                    render_help_panel(ui, &pal, &mut close);
                    if close {
                        self.show_help = false;
                    }
                    return;
                }

                // 5-Tab Bar: Lights | Map | Schedules | Rules | Synth
                ui.horizontal(|ui| {
                    for (t, label) in [
                        (MainTab::Lights, tr("Lights")),
                        (MainTab::Map, tr("Map")),
                        (MainTab::Schedules, tr("Schedules")),
                        (MainTab::Rules, tr("Rules")),
                        (MainTab::Synth, tr("Synth")),
                    ] {
                        let active = self.tab == t;
                        let btn = egui::Button::new(
                            RichText::new(label)
                                .strong()
                                .size(12.5)
                                .color(if active { Color32::BLACK } else { pal.text_pri }),
                        )
                        .fill(if active { pal.accent } else { pal.surface })
                        .rounding(Rounding::same(12.0));
                        if ui.add(btn).clicked() {
                            self.tab = t;
                        }
                    }
                });

                ui.add_space(8.0);
                ui.separator();
                ui.add_space(6.0);

                let helper = &self.helper;
                let demo = self.demo_mode;
                let cmd_fn = |v| send_cmd_opt(helper, demo, v);
                match self.tab {
                    MainTab::Lights => {
                        let mut open_prov = false;
                        render_lights_tab(
                            ui,
                            &pal,
                            &snap,
                            &mut self.config,
                            &mut self.lights_state,
                            &cmd_fn,
                            &mut || open_prov = true,
                        );
                        if open_prov {
                            self.show_settings = true;
                        }
                    }
                    MainTab::Map => render_map_tab(ui, &pal, &snap, &mut self.map_state, &cmd_fn),
                    MainTab::Schedules => {
                        render_schedules_tab(ui, &pal, &snap, &mut self.schedules_state, &cmd_fn)
                    }
                    MainTab::Rules => render_rules_tab(ui, &pal, &snap, &mut self.rules_state, &cmd_fn),
                    MainTab::Synth => render_synth_tab(ui, &pal, &snap, &cmd_fn),
                }
            });
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(h) = self.helper.take() {
            h.shutdown();
        }
    }
}
