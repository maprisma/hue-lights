use egui::{Color32, Frame, Margin, RichText, Rounding, Stroke, Ui};
use serde_json::{json, Value};

use crate::i18n::{set_language, system_language_name, tr, LANGUAGES};
use crate::model::{Config, Snapshot};
use crate::tray::AppTray;
use crate::tray_autostart::{has_run_entry, is_autostart_enabled, set_autostart_enabled};
use crate::ui::theme::{apply_visuals, SkinPalette, SKIN_OPTIONS};

pub const RUN_VALUE: &str = "Maprisma Lights";

pub struct SettingsState {
    pub autostart_in_tray: bool,
    pub tray_error: Option<String>,
    pub prov_kind: String,
    pub prov_name: String,
    pub prov_host: String,
    pub prov_port: String,
    pub prov_token: String,
    pub prov_room: String,
    pub prov_https: bool,
    pub bridge_ip: String,
}

impl Default for SettingsState {
    fn default() -> Self {
        Self {
            autostart_in_tray: is_autostart_enabled(RUN_VALUE),
            tray_error: None,
            prov_kind: "wled".into(),
            prov_name: String::new(),
            prov_host: String::new(),
            prov_port: "80".into(),
            prov_token: String::new(),
            prov_room: String::new(),
            prov_https: false,
            bridge_ip: String::new(),
        }
    }
}

const PROVIDER_KINDS: [(&str, &str, u16, bool); 8] = [
    ("home_assistant", "Home Assistant", 8123, true),
    ("wled", "WLED", 80, false),
    ("wiz", "WiZ", 38899, false),
    ("lifx", "LIFX", 56700, false),
    ("govee", "Govee LAN", 4003, false),
    ("nanoleaf", "Nanoleaf", 16021, true),
    ("shelly", "Shelly", 80, false),
    ("dirigera", "IKEA DIRIGERA", 8443, true),
];

pub fn render_settings_panel(
    ui: &mut Ui,
    ctx: &egui::Context,
    pal: &SkinPalette,
    snap: &Snapshot,
    config: &mut Config,
    tray: &mut Option<AppTray>,
    state: &mut SettingsState,
    send: &dyn Fn(Value),
    close_settings: &mut bool,
) {
    let mut changed = false;

    egui::ScrollArea::vertical().id_salt("settings_scroll").show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.heading(RichText::new(tr("Settings")).color(pal.text_pri));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(tr("Back")).clicked() {
                    *close_settings = true;
                }
            });
        });

        ui.add_space(8.0);

        // 1. Windows System Tray & Autostart (mandatory Windows rule)
        Frame::none()
            .fill(pal.card)
            .stroke(Stroke::new(1.0, pal.border))
            .rounding(Rounding::same(8.0))
            .inner_margin(Margin::same(12.0))
            .show(ui, |ui| {
                ui.label(RichText::new(tr("System Tray & Startup")).strong().color(pal.text_pri));
                ui.add_space(6.0);

                let mut permanent = config.permanent_tray;
                if ui.checkbox(&mut permanent, tr("Permanent tray icon")).changed() {
                    state.tray_error = None;
                    if permanent {
                        if tray.is_none() {
                            *tray = AppTray::new();
                        }
                        if tray.is_some() {
                            config.permanent_tray = true;
                            changed = true;
                        } else {
                            state.tray_error = Some(tr("Could not create the system tray icon."));
                        }
                    } else {
                        let had_run = has_run_entry(RUN_VALUE);
                        if had_run && set_autostart_enabled(RUN_VALUE, false).is_err() {
                            state.tray_error = Some(tr("Could not remove the startup entry."));
                        } else {
                            state.autostart_in_tray = false;
                            config.permanent_tray = false;
                            *tray = None;
                            changed = true;
                        }
                    }
                }
                ui.label(
                    RichText::new(tr("Keep the app icon in the system tray when closing the window."))
                        .size(11.0)
                        .color(pal.text_dim),
                );

                ui.add_space(4.0);
                let mut autostart = state.autostart_in_tray;
                if ui.checkbox(&mut autostart, tr("Autostart as tray icon")).changed() {
                    state.tray_error = None;
                    if autostart {
                        if tray.is_none() {
                            *tray = AppTray::new();
                        }
                        if tray.is_none() {
                            state.tray_error = Some(tr("Could not create the system tray icon."));
                        } else if set_autostart_enabled(RUN_VALUE, true).is_err() {
                            if !config.permanent_tray {
                                *tray = None;
                            }
                            state.tray_error = Some(tr("Could not update Windows startup setting."));
                        } else {
                            state.autostart_in_tray = true;
                            if !config.permanent_tray {
                                config.permanent_tray = true;
                                changed = true;
                            }
                        }
                    } else if set_autostart_enabled(RUN_VALUE, false).is_err() {
                        state.tray_error = Some(tr("Could not update Windows startup setting."));
                    } else {
                        state.autostart_in_tray = false;
                    }
                }
                ui.label(
                    RichText::new(tr("Start silently in the system tray when signing in to Windows (--tray)."))
                        .size(11.0)
                        .color(pal.text_dim),
                );

                if let Some(ref err) = state.tray_error {
                    ui.add_space(4.0);
                    ui.label(RichText::new(err).color(pal.err).size(11.5));
                }

                ui.add_space(4.0);
                if ui.checkbox(&mut config.confirm_all_on, tr("Confirm before turning All On")).changed() {
                    changed = true;
                }
            });

        ui.add_space(8.0);

        // 2. Appearance & Language
        Frame::none()
            .fill(pal.card)
            .stroke(Stroke::new(1.0, pal.border))
            .rounding(Rounding::same(8.0))
            .inner_margin(Margin::same(12.0))
            .show(ui, |ui| {
                ui.label(RichText::new(tr("Appearance & Language")).strong().color(pal.text_pri));
                ui.add_space(6.0);

                ui.horizontal(|ui| {
                    ui.label(tr("Language:"));
                    let current_lang_label = if config.language == "auto" {
                        format!("System ({})", system_language_name())
                    } else {
                        LANGUAGES
                            .iter()
                            .find(|(c, _)| *c == config.language)
                            .map_or("English".to_string(), |(_, n)| (*n).to_string())
                    };
                    egui::ComboBox::from_id_salt("lang_select")
                        .selected_text(current_lang_label)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_value(
                                    &mut config.language,
                                    "auto".to_string(),
                                    format!("System ({})", system_language_name()),
                                )
                                .changed()
                            {
                                changed = true;
                            }
                            for &(code, name) in &LANGUAGES {
                                if ui.selectable_value(&mut config.language, code.to_string(), name).changed() {
                                    changed = true;
                                }
                            }
                        });
                });

                ui.horizontal_wrapped(|ui| {
                    ui.label(tr("App Skin:"));
                    for &(id, label) in &SKIN_OPTIONS {
                        if ui.selectable_label(config.skin == id, label).clicked() {
                            config.skin = id.to_string();
                            changed = true;
                        }
                    }
                });

                ui.horizontal(|ui| {
                    ui.label(tr("Text Size:"));
                    for fs in ["small", "normal", "large"] {
                        if ui.selectable_label(config.font_scale == fs, fs).clicked() {
                            config.font_scale = fs.to_string();
                            changed = true;
                        }
                    }
                });
            });

        ui.add_space(8.0);

        // 3. Ask AI (Opt-in, Off by Default)
        Frame::none()
            .fill(pal.card)
            .stroke(Stroke::new(1.0, pal.border))
            .rounding(Rounding::same(8.0))
            .inner_margin(Margin::same(12.0))
            .show(ui, |ui| {
                ui.label(RichText::new(tr("Ask AI (Optional)")).strong().color(pal.text_pri));
                if ui.checkbox(&mut config.ask_ai, tr("Enable Ask AI bar (offline + optional local Ollama)")).changed() {
                    changed = true;
                }
                if config.ask_ai {
                    ui.horizontal(|ui| {
                        ui.label(tr("Ollama URL (localhost only):"));
                        if ui.text_edit_singleline(&mut config.ollama_url).changed() {
                            changed = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(tr("Ollama Model (optional):"));
                        if ui.text_edit_singleline(&mut config.ollama_model).changed() {
                            changed = true;
                        }
                    });
                }
            });

        ui.add_space(8.0);

        // 4. Bridges & Local Providers
        Frame::none()
            .fill(pal.card)
            .stroke(Stroke::new(1.0, pal.border))
            .rounding(Rounding::same(8.0))
            .inner_margin(Margin::same(12.0))
            .show(ui, |ui| {
                ui.label(RichText::new(tr("Philips Hue Bridge & Local Brands")).strong().color(pal.text_pri));
                ui.add_space(4.0);

                if snap.hue_paired {
                    ui.horizontal(|ui| {
                        ui.label(format!(
                            "Hue Bridge: {} ({}) {}",
                            snap.bridge.name, snap.bridge.ip, snap.bridge.model
                        ));
                        if ui
                            .add(egui::Button::new(RichText::new(tr("Unpair Bridge")).color(Color32::WHITE)).fill(pal.err))
                            .clicked()
                        {
                            send(json!({"cmd": "unpair"}));
                        }
                    });
                } else {
                    ui.horizontal(|ui| {
                        ui.label(tr("Hue Bridge IP:"));
                        ui.add(egui::TextEdit::singleline(&mut state.bridge_ip).desired_width(140.0).hint_text("192.168.178.50"));
                        if ui.button(tr("Pair")).clicked() && !state.bridge_ip.trim().is_empty() {
                            send(json!({"cmd": "pair", "ip": state.bridge_ip.trim()}));
                        }
                        if ui.button(tr("Discover")).clicked() {
                            send(json!({"cmd": "discover"}));
                        }
                    });
                }

                ui.add_space(8.0);
                ui.separator();
                ui.add_space(6.0);

                ui.horizontal(|ui| {
                    ui.label(RichText::new(tr("Additional Local Lighting Providers")).strong().color(pal.text_pri));
                    if ui.button(tr("Scan LAN (WiZ/LIFX/mDNS)")).clicked() {
                        send(json!({"cmd": "discover_providers"}));
                    }
                    if snap.discovering_providers {
                        ui.spinner();
                    }
                });

                if !snap.discovered_providers.is_empty() {
                    for d in &snap.discovered_providers {
                        ui.horizontal(|ui| {
                            ui.label(format!("[{}] {} — {}:{}", d.badge, d.name, d.host, d.port));
                            if ui.small_button(tr("Fill")).clicked() {
                                let new_https = d.kind == "dirigera" || (d.kind == "home_assistant" && (d.port == 8443 || d.port == 443));
                                if state.prov_kind != d.kind
                                    || state.prov_host != d.host
                                    || state.prov_port != d.port.to_string()
                                    || state.prov_https != new_https
                                {
                                    state.prov_token.clear();
                                    state.prov_room.clear();
                                }
                                state.prov_kind = d.kind.clone();
                                state.prov_name = d.name.clone();
                                state.prov_host = d.host.clone();
                                state.prov_port = d.port.to_string();
                                state.prov_https = new_https;
                            }
                        });
                    }
                }

                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    egui::ComboBox::from_id_salt("prov_kind_sel")
                        .selected_text(&state.prov_kind)
                        .show_ui(ui, |ui| {
                            for &(kid, kname, def_port, _) in &PROVIDER_KINDS {
                                if ui.selectable_label(state.prov_kind == kid, kname).clicked() && state.prov_kind != kid {
                                    state.prov_token.clear();
                                    state.prov_room.clear();
                                    state.prov_kind = kid.to_string();
                                    state.prov_port = def_port.to_string();
                                    state.prov_https = kid == "dirigera";
                                }
                            }
                        });
                    ui.add(egui::TextEdit::singleline(&mut state.prov_name).desired_width(110.0).hint_text(tr("Name")));
                    if ui.add(egui::TextEdit::singleline(&mut state.prov_host).desired_width(120.0).hint_text("192.168.178.x")).changed() {
                        state.prov_token.clear();
                    }
                    if ui.add(egui::TextEdit::singleline(&mut state.prov_port).desired_width(50.0).hint_text("port")).changed() {
                        state.prov_token.clear();
                    }
                    if state.prov_kind == "home_assistant"
                        && ui.checkbox(&mut state.prov_https, tr("HTTPS")).changed()
                    {
                        state.prov_token.clear();
                    }
                    let needs_token = PROVIDER_KINDS
                        .iter()
                        .find(|(k, _, _, _)| *k == state.prov_kind)
                        .is_some_and(|(_, _, _, tok)| *tok);
                    if needs_token {
                        ui.add(
                            egui::TextEdit::singleline(&mut state.prov_token)
                                .password(true)
                                .desired_width(120.0)
                                .hint_text(tr("Token (if needed)")),
                        );
                    }
                });

                let parsed_port = state.prov_port.trim().parse::<u16>().ok().filter(|&p| p >= 1);
                let can_submit = !state.prov_host.trim().is_empty() && parsed_port.is_some();
                ui.horizontal(|ui| {
                    if ui.add_enabled(can_submit, egui::Button::new(tr("Test Connection"))).clicked() {
                        if let Some(port) = parsed_port {
                            send(json!({
                                "cmd": "test_provider",
                                "provider": {
                                    "kind": state.prov_kind,
                                    "host": state.prov_host.trim(),
                                    "port": port,
                                    "token": state.prov_token.trim(),
                                    "use_https": state.prov_https,
                                }
                            }));
                        }
                    }
                    if matches!(state.prov_kind.as_str(), "nanoleaf" | "dirigera")
                        && ui.add_enabled(can_submit, egui::Button::new(tr("Button Pair"))).clicked()
                    {
                        if let Some(port) = parsed_port {
                            send(json!({
                                "cmd": "pair_provider",
                                "kind": state.prov_kind,
                                "host": state.prov_host.trim(),
                                "port": port,
                            }));
                        }
                    }
                    if ui.add_enabled(can_submit, egui::Button::new(tr("Add / Save Provider"))).clicked() {
                        if let Some(port) = parsed_port {
                            let pair_id = if !snap.provider_action.pair_id.is_empty() {
                                Some(snap.provider_action.pair_id.clone())
                            } else {
                                None
                            };
                            send(json!({
                                "cmd": "save_provider",
                                "provider": {
                                    "kind": state.prov_kind,
                                    "name": if state.prov_name.trim().is_empty() { &state.prov_kind } else { state.prov_name.trim() },
                                    "host": state.prov_host.trim(),
                                    "port": port,
                                    "token": state.prov_token.trim(),
                                    "room_name": state.prov_room.trim(),
                                    "use_https": state.prov_https,
                                    "pair_id": pair_id,
                                    "enabled": true,
                                }
                            }));
                            state.prov_token.clear();
                            state.prov_room.clear();
                        }
                    }
                });

                if !snap.provider_action.message.is_empty() {
                    let col = if snap.provider_action.ok { pal.ok } else { pal.err };
                    ui.label(RichText::new(&snap.provider_action.message).color(col).size(11.5));
                }

                for p in &snap.providers {
                    ui.horizontal(|ui| {
                        let mut en = p.enabled;
                        if ui.checkbox(&mut en, "").changed() {
                            send(json!({"cmd": "toggle_provider", "id": p.id, "enabled": en}));
                        }
                        ui.label(format!("[{}] {} ({}:{}) — {} lights", p.badge, p.name, p.host, p.port, p.light_count));
                        if p.cert_rotated && ui.small_button(tr("Trust New Cert")).clicked() {
                            send(json!({"cmd": "trust_provider_cert", "id": p.id}));
                        }
                        if ui.small_button(tr("Remove")).clicked() {
                            send(json!({"cmd": "remove_provider", "id": p.id}));
                        }
                    });
                }
            });
    });

    if changed {
        set_language(&config.language);
        apply_visuals(ctx, &config.skin, &config.font_scale);
        if let Some(ref mut t) = *tray {
            t.refresh_labels();
        }
        let _ = config.save();
    }
}
