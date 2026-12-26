use egui::{Frame, Margin, RichText, Rounding, Stroke, Ui};
use serde_json::{json, Value};

use crate::i18n::tr;
use crate::model::{RuleInfo, Snapshot};
use crate::ui::theme::SkinPalette;

pub struct RulesTabState {
    pub creating: bool,
    pub name: String,
    pub kind: String,
    pub trigger_kind: String,
    pub trigger_id: String,
    pub trigger_state: String,
    pub target_id: String,
    pub target_action: String,
    pub mirror_off: bool,
    pub match_bri: bool,
    pub only_if_off: bool,
}

impl Default for RulesTabState {
    fn default() -> Self {
        Self {
            creating: false,
            name: String::new(),
            kind: "follow".into(),
            trigger_kind: "light".into(),
            trigger_id: String::new(),
            trigger_state: "on".into(),
            target_id: String::new(),
            target_action: "on".into(),
            mirror_off: true,
            match_bri: false,
            only_if_off: false,
        }
    }
}

fn trigger_state_choices(trigger_kind: &str) -> &'static [(&'static str, &'static str)] {
    match trigger_kind {
        "motion" | "motion_area" => &[("motion", "Motion"), ("clear", "Clear")],
        "contact" => &[("open", "Open"), ("closed", "Closed")],
        "button" => &[("press", "Press"), ("long_press", "Long Press")],
        _ => &[("on", "On"), ("off", "Off")],
    }
}

pub fn render_rules_tab(
    ui: &mut Ui,
    pal: &SkinPalette,
    snap: &Snapshot,
    state: &mut RulesTabState,
    send: &dyn Fn(Value),
) {
    ui.horizontal(|ui| {
        let mut paused = snap.rules_paused;
        if ui.checkbox(&mut paused, tr("Pause all linked rules")).changed() {
            send(json!({"cmd": "rules_pause", "paused": paused}));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button(format!("+ {}", tr("New Rule"))).clicked() {
                state.creating = !state.creating;
                if state.trigger_id.is_empty() {
                    if let Some(l) = snap.rooms.iter().flat_map(|r| r.lights.iter()).next() {
                        state.trigger_kind = "light".into();
                        state.trigger_id = l.id.clone();
                        state.trigger_state = "on".into();
                    }
                }
            }
        });
    });

    ui.add_space(6.0);
    if state.creating {
        render_rule_creator(ui, pal, snap, state, send);
        ui.add_space(8.0);
    }

    egui::ScrollArea::vertical().id_salt("rules_scroll").show(ui, |ui| {
        if snap.rules.is_empty() {
            Frame::none().fill(pal.card).rounding(Rounding::same(8.0)).inner_margin(Margin::same(14.0)).show(ui, |ui| {
                ui.label(RichText::new(tr("Link lights, rooms, or sensors so changes trigger automatically.")).color(pal.text_dim));
            });
        } else {
            for r in &snap.rules {
                render_rule_card(ui, pal, r, send);
                ui.add_space(6.0);
            }
        }
        if !snap.rule_log.is_empty() {
            ui.add_space(8.0);
            ui.label(RichText::new(tr("Recent Rule Activity")).strong().color(pal.text_pri));
            for entry in snap.rule_log.iter().rev().take(12) {
                ui.label(RichText::new(format!("• {} — {}", entry.rule_name, entry.detail)).size(11.5).color(pal.text_dim));
            }
        }
    });
}

fn render_rule_card(ui: &mut Ui, pal: &SkinPalette, r: &RuleInfo, send: &dyn Fn(Value)) {
    Frame::none()
        .fill(pal.card)
        .stroke(Stroke::new(1.0, pal.border))
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::same(10.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let mut en = r.enabled;
                if ui.checkbox(&mut en, "").changed() {
                    send(json!({"cmd": "rule_toggle", "id": r.id, "enabled": en}));
                }
                ui.label(RichText::new(&r.name).strong().color(pal.text_pri));
                ui.label(RichText::new(format!("[{}]", r.kind)).size(11.0).color(pal.accent));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button(tr("Delete")).clicked() {
                        send(json!({"cmd": "rule_delete", "id": r.id}));
                    }
                });
            });
        });
}

fn render_rule_creator(
    ui: &mut Ui,
    pal: &SkinPalette,
    snap: &Snapshot,
    state: &mut RulesTabState,
    send: &dyn Fn(Value),
) {
    Frame::none()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0, pal.accent))
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::same(12.0))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Name:"));
                ui.add(egui::TextEdit::singleline(&mut state.name).desired_width(140.0).hint_text("Follow Desk"));
                ui.label(tr("Kind:"));
                for &(k, lbl) in &[("follow", "Follow"), ("exclusive", "Exclusive"), ("companion", "Companion")] {
                    ui.selectable_value(&mut state.kind, k.to_string(), lbl);
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Trigger:"));
                egui::ComboBox::from_id_salt("rule_trig").selected_text(&state.trigger_id).show_ui(ui, |ui| {
                    let mut seen_trig = std::collections::HashSet::new();
                    for l in snap.rooms.iter().flat_map(|r| r.lights.iter()) {
                        if !seen_trig.insert(l.id.as_str()) {
                            continue;
                        }
                        if ui.selectable_label(state.trigger_id == l.id, &l.name).clicked() {
                            state.trigger_kind = "light".into();
                            state.trigger_id = l.id.clone();
                            state.trigger_state = "on".into();
                        }
                    }
                    for s in &snap.sensors {
                        if ui.selectable_label(state.trigger_id == s.id, format!("{} [{}]", s.name, s.kind)).clicked() {
                            state.trigger_kind = s.kind.clone();
                            state.trigger_id = s.id.clone();
                            state.trigger_state = trigger_state_choices(&s.kind)[0].0.to_string();
                        }
                    }
                });
                ui.label(tr("When:"));
                for &(st_val, st_lbl) in trigger_state_choices(&state.trigger_kind) {
                    ui.selectable_value(&mut state.trigger_state, st_val.to_string(), st_lbl);
                }
                ui.label(tr("Target Light:"));
                egui::ComboBox::from_id_salt("rule_targ").selected_text(&state.target_id).show_ui(ui, |ui| {
                    let mut seen_targ = std::collections::HashSet::new();
                    for l in snap.rooms.iter().flat_map(|r| r.lights.iter()) {
                        if !seen_targ.insert(l.id.as_str()) {
                            continue;
                        }
                        if ui.selectable_label(state.target_id == l.id, &l.name).clicked() {
                            state.target_id = l.id.clone();
                        }
                    }
                });
                ui.label(tr("Action:"));
                for &(act_val, act_lbl) in &[("on", "On"), ("off", "Off")] {
                    ui.selectable_value(&mut state.target_action, act_val.to_string(), act_lbl);
                }
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut state.mirror_off, tr("Mirror Off"));
                ui.checkbox(&mut state.match_bri, tr("Match Brightness"));
                ui.checkbox(&mut state.only_if_off, tr("Only if Off"));
            });
            ui.horizontal(|ui| {
                let valid = !state.trigger_id.is_empty()
                    && !state.target_id.is_empty()
                    && !(state.trigger_kind == "light" && state.trigger_id == state.target_id);
                if ui.add_enabled(valid, egui::Button::new(tr("Save Rule"))).clicked() {
                    let name = if state.name.trim().is_empty() {
                        "Linked Rule".to_string()
                    } else {
                        state.name.trim().to_string()
                    };
                    send(json!({
                        "cmd": "rule_save",
                        "rule": {
                            "name": name,
                            "enabled": true,
                            "kind": state.kind,
                            "trigger_kind": state.trigger_kind,
                            "trigger_id": state.trigger_id,
                            "trigger_state": state.trigger_state,
                            "targets": [{
                                "kind": "light",
                                "id": state.target_id,
                                "action": state.target_action,
                            }],
                            "mirror_off": state.mirror_off,
                            "match_bri": state.match_bri,
                            "only_if_off": state.only_if_off,
                        }
                    }));
                    state.creating = false;
                }
                if ui.button(tr("Cancel")).clicked() {
                    state.creating = false;
                }
            });
        });
}
