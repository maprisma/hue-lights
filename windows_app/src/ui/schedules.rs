use egui::{Color32, Frame, Margin, RichText, Rounding, Stroke, Ui};
use serde_json::{json, Value};

use crate::i18n::tr;
use crate::model::{ScheduleInfo, Snapshot, DAYS_ORDER};
use crate::ui::theme::SkinPalette;

pub struct SchedulesTabState {
    pub creating: bool,
    pub editing_id: Option<String>,
    pub editing_source: String,
    pub name: String,
    pub target_kind: String,
    pub target_id: String,
    pub trigger_kind: String,
    pub time: String,
    pub end_time: String,
    pub offset_min: i32,
    pub action: String,
    pub bri: Option<f32>,
    pub scene_id: String,
    pub theme_id: String,
    pub fade_min: u32,
    pub days: [bool; 7],
}

impl Default for SchedulesTabState {
    fn default() -> Self {
        Self {
            creating: false,
            editing_id: None,
            editing_source: String::new(),
            name: String::new(),
            target_kind: "room".into(),
            target_id: String::new(),
            trigger_kind: "time".into(),
            time: "19:00".into(),
            end_time: String::new(),
            offset_min: 0,
            action: "on".into(),
            bri: None,
            scene_id: String::new(),
            theme_id: String::new(),
            fade_min: 5,
            days: [true; 7],
        }
    }
}

pub fn render_schedules_tab(
    ui: &mut Ui,
    pal: &SkinPalette,
    snap: &Snapshot,
    state: &mut SchedulesTabState,
    send: &dyn Fn(Value),
) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(tr("Schedule engine:")).strong().color(pal.text_pri));
        for (m, lbl) in [
            ("bridge", tr("On Hue Bridge (24/7)")),
            ("local", tr("On this PC (multi-brand)")),
        ] {
            let active = snap.schedule_mode == m || (snap.schedule_mode.is_empty() && m == "bridge");
            if ui
                .add(
                    egui::Button::new(RichText::new(lbl).size(12.0).color(if active { Color32::BLACK } else { pal.text_pri }))
                        .fill(if active { pal.accent } else { pal.card })
                        .rounding(Rounding::same(12.0)),
                )
                .clicked()
            {
                send(json!({"cmd": "schedule_mode", "mode": m}));
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button(format!("+ {}", tr("New Schedule"))).clicked() {
                state.creating = !state.creating;
                state.editing_id = None;
                state.editing_source.clear();
                state.trigger_kind = "time".into();
                state.offset_min = 0;
                state.bri = None;
                state.scene_id.clear();
                state.theme_id.clear();
                if state.target_id.is_empty() {
                    if let Some(r) = snap.rooms.first() {
                        state.target_kind = r.kind.clone();
                        state.target_id = r.id.clone();
                    }
                }
            }
        });
    });

    ui.add_space(8.0);

    if state.creating || state.editing_id.is_some() {
        render_schedule_editor(ui, pal, snap, state, send);
        ui.add_space(8.0);
    }

    egui::ScrollArea::vertical().id_salt("schedules_scroll").show(ui, |ui| {
        if snap.schedules.is_empty() {
            Frame::none().fill(pal.card).rounding(Rounding::same(8.0)).inner_margin(Margin::same(14.0)).show(ui, |ui| {
                ui.label(RichText::new(tr("No schedules configured yet.")).color(pal.text_dim));
            });
            return;
        }
        for s in &snap.schedules {
            render_schedule_card(ui, pal, s, state, send);
            ui.add_space(6.0);
        }
    });
}

fn render_schedule_card(
    ui: &mut Ui,
    pal: &SkinPalette,
    s: &ScheduleInfo,
    state: &mut SchedulesTabState,
    send: &dyn Fn(Value),
) {
    Frame::none()
        .fill(pal.card)
        .stroke(Stroke::new(1.0, pal.border))
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::same(10.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let mut en = s.enabled;
                if ui.checkbox(&mut en, "").changed() {
                    send(json!({"cmd": "schedule_toggle", "id": s.id, "enabled": en}));
                }
                ui.label(RichText::new(&s.name).strong().color(pal.text_pri));
                let badge = if s.source == "local" { "Local" } else { "Bridge" };
                ui.label(RichText::new(format!("[{badge}]")).size(10.5).color(pal.accent));
                let span = match s.trigger_kind.as_str() {
                    "sunrise" => {
                        if s.offset_min == 0 {
                            tr("Sunrise")
                        } else {
                            format!("{} ({:+} min)", tr("Sunrise"), s.offset_min)
                        }
                    }
                    "sunset" => {
                        if s.offset_min == 0 {
                            tr("Sunset")
                        } else {
                            format!("{} ({:+} min)", tr("Sunset"), s.offset_min)
                        }
                    }
                    _ => {
                        if s.end_time.is_empty() {
                            s.time.clone()
                        } else {
                            format!("{} → {}", s.time, s.end_time)
                        }
                    }
                };
                ui.label(RichText::new(span).color(pal.text_dim));
                ui.label(RichText::new(&s.target_name).color(pal.text_dim));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button(tr("Delete")).clicked() {
                        send(json!({"cmd": "schedule_delete", "id": s.id}));
                    }
                    if ui.small_button(tr("Edit")).clicked() {
                        state.editing_id = Some(s.id.clone());
                        state.editing_source = s.source.clone();
                        state.creating = false;
                        state.name = s.name.clone();
                        state.target_kind = s.target_kind.clone();
                        state.target_id = s.target_id.clone();
                        state.trigger_kind = if s.trigger_kind.is_empty() { "time".into() } else { s.trigger_kind.clone() };
                        state.time = if s.time.is_empty() { "19:00".into() } else { s.time.clone() };
                        state.end_time = s.end_time.clone();
                        state.offset_min = s.offset_min.clamp(-120, 120);
                        state.action = if s.action.is_empty() { "on".into() } else { s.action.clone() };
                        state.bri = s.bri;
                        state.scene_id = s.scene_id.clone();
                        state.theme_id = s.theme_id.clone();
                        state.fade_min = s.fade_min;
                        for (i, d) in DAYS_ORDER.iter().enumerate() {
                            state.days[i] = s.days.is_empty() || s.days.iter().any(|sd| sd == d);
                        }
                    }
                });
            });
            if !s.days.is_empty() {
                ui.label(RichText::new(s.days.join(" · ")).size(11.0).color(pal.text_dim));
            }
        });
}

fn render_schedule_editor(
    ui: &mut Ui,
    pal: &SkinPalette,
    snap: &Snapshot,
    state: &mut SchedulesTabState,
    send: &dyn Fn(Value),
) {
    Frame::none()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0, pal.accent))
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::same(12.0))
        .show(ui, |ui| {
            ui.label(
                RichText::new(if state.editing_id.is_some() { tr("Edit Schedule") } else { tr("New Schedule") })
                    .strong()
                    .color(pal.text_pri),
            );
            let scene_is_provider = state.action == "scene" && state.scene_id.contains(':');
            let allow_solar = if scene_is_provider {
                false
            } else if state.editing_id.is_some() {
                state.editing_source != "local"
            } else {
                let engine_local = snap.schedule_mode == "local";
                let provider_target = state.target_id.contains(':');
                !engine_local && !provider_target && snap.hue_paired
            };
            if !allow_solar && state.trigger_kind != "time" {
                state.trigger_kind = "time".into();
            }

            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Name:"));
                ui.add(egui::TextEdit::singleline(&mut state.name).desired_width(140.0).hint_text("Evening"));
                if allow_solar {
                    ui.label(tr("Trigger:"));
                    for (tk, lbl) in [("time", tr("Time")), ("sunrise", tr("Sunrise")), ("sunset", tr("Sunset"))] {
                        ui.selectable_value(&mut state.trigger_kind, tk.to_string(), lbl);
                    }
                }
                if state.trigger_kind == "time" {
                    ui.label(tr("Time (HH:MM):"));
                    ui.add(egui::TextEdit::singleline(&mut state.time).desired_width(60.0));
                    ui.label(tr("End (optional):"));
                    ui.add(egui::TextEdit::singleline(&mut state.end_time).desired_width(60.0));
                } else {
                    ui.label(tr("Offset (min):"));
                    ui.add(egui::DragValue::new(&mut state.offset_min).range(-120..=120).suffix(" min"));
                }
            });

            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Target:"));
                egui::ComboBox::from_id_salt("sched_target").selected_text(&state.target_id).show_ui(ui, |ui| {
                    let mut seen_sched_lights = std::collections::HashSet::new();
                    for r in &snap.rooms {
                        if ui.selectable_label(state.target_id == r.id, format!("{} [{}]", r.name, r.kind)).clicked() {
                            state.target_kind = r.kind.clone();
                            state.target_id = r.id.clone();
                        }
                        for l in &r.lights {
                            if !seen_sched_lights.insert(l.id.as_str()) {
                                continue;
                            }
                            if ui.selectable_label(state.target_id == l.id, format!("  • {}", l.name)).clicked() {
                                state.target_kind = "light".into();
                                state.target_id = l.id.clone();
                            }
                        }
                    }
                });

                ui.label(tr("Action:"));
                for (a, lbl) in [
                    ("on", tr("Turn On")),
                    ("off", tr("Turn Off")),
                    ("scene", tr("Scene")),
                    ("theme", tr("Theme")),
                ] {
                    ui.selectable_value(&mut state.action, a.to_string(), lbl);
                }
                if state.action == "on" {
                    let mut has_bri = state.bri.is_some();
                    if ui.checkbox(&mut has_bri, tr("Brightness:")).changed() {
                        state.bri = if has_bri { Some(75.0) } else { None };
                    }
                    if let Some(ref mut b) = state.bri {
                        ui.add(egui::Slider::new(b, 1.0..=100.0).suffix("%"));
                    }
                } else if state.action == "scene" {
                    egui::ComboBox::from_id_salt("sched_scene").selected_text(&state.scene_id).show_ui(ui, |ui| {
                        for r in &snap.rooms {
                            for sc in &r.scenes {
                                if ui.selectable_label(state.scene_id == sc.id, format!("{} — {}", r.name, sc.name)).clicked() {
                                    state.scene_id = sc.id.clone();
                                }
                            }
                        }
                    });
                } else if state.action == "theme" {
                    egui::ComboBox::from_id_salt("sched_theme").selected_text(&state.theme_id).show_ui(ui, |ui| {
                        for th in &snap.themes {
                            if ui.selectable_label(state.theme_id == th.id, &th.name).clicked() {
                                state.theme_id = th.id.clone();
                            }
                        }
                    });
                }
            });

            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Days:"));
                for (i, d) in DAYS_ORDER.iter().enumerate() {
                    ui.checkbox(&mut state.days[i], *d);
                }
            });

            ui.horizontal(|ui| {
                let action_ready = match state.action.as_str() {
                    "scene" => !state.scene_id.is_empty(),
                    "theme" => !state.theme_id.is_empty(),
                    _ => true,
                };
                if ui.add_enabled(!state.target_id.is_empty() && action_ready, egui::Button::new(tr("Save Schedule"))).clicked() {
                    let days: Vec<&str> = DAYS_ORDER
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| state.days[*i])
                        .map(|(_, d)| *d)
                        .collect();
                    let name = if state.name.trim().is_empty() {
                        format!("Schedule {}", if state.trigger_kind == "time" { state.time.trim() } else { &state.trigger_kind })
                    } else {
                        state.name.trim().to_string()
                    };
                    let mut cmd = json!({
                        "cmd": if state.editing_id.is_some() { "schedule_update" } else { "schedule_create" },
                        "name": name,
                        "target_kind": state.target_kind,
                        "target_id": state.target_id,
                        "trigger_kind": state.trigger_kind,
                        "time": if state.trigger_kind == "time" { state.time.trim() } else { "" },
                        "end_time": if state.trigger_kind == "time" { state.end_time.trim() } else { "" },
                        "offset_min": if state.trigger_kind == "time" { 0 } else { state.offset_min },
                        "days": days,
                        "action": state.action,
                        "bri": if state.action == "on" { state.bri } else { None },
                        "scene_id": if state.action == "scene" { Some(state.scene_id.as_str()) } else { None },
                        "theme_id": if state.action == "theme" { Some(state.theme_id.as_str()) } else { None },
                        "fade_min": state.fade_min,
                    });
                    if let (Some(ref sid), Some(obj)) = (&state.editing_id, cmd.as_object_mut()) {
                        obj.insert("id".into(), Value::String(sid.clone()));
                    }
                    send(cmd);
                    state.creating = false;
                    state.editing_id = None;
                    state.editing_source.clear();
                }
                if ui.button(tr("Cancel")).clicked() {
                    state.creating = false;
                    state.editing_id = None;
                }
            });
        });
}
