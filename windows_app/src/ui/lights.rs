use std::collections::HashSet;

use egui::{Color32, Frame, Margin, RichText, Rounding, Sense, Stroke, Ui, Vec2};
use serde_json::{json, Value};

use crate::i18n::tr;
use crate::model::{
    color_to_xy, mirek_to_color, parse_hex_color, Config, LightInfo, RoomFilter, RoomInfo,
    Snapshot, HUE_EFFECTS,
};
use crate::ui::theme::{draw_lamp_glyph, SkinPalette};

#[derive(Default)]
pub struct LightsTabState {
    pub filter: RoomFilter,
    pub search: String,
    pub expanded_rooms: HashSet<String>,
    pub expanded_lights: HashSet<String>,
    pub manual_ip: String,
    pub renaming_light: Option<(String, String)>,
    pub new_scene_room: Option<(String, String)>,
    pub new_theme_light: Option<(String, String)>,
    pub show_sensors: bool,
}

const COLOR_SWATCHES: [&str; 10] = [
    "#ff4d4d", "#ff8a3d", "#ffd24d", "#a6ff4d", "#3dff9e",
    "#3de0ff", "#5c7cff", "#a855f7", "#ff4da6", "#ffffff",
];

const KELVIN_PRESETS: [(u32, &str); 5] = [
    (454, "2200K"),
    (370, "2700K"),
    (333, "3000K"),
    (250, "4000K"),
    (166, "6000K"),
];

pub fn render_lights_tab(
    ui: &mut Ui,
    pal: &SkinPalette,
    snap: &Snapshot,
    config: &mut Config,
    state: &mut LightsTabState,
    send: &dyn Fn(Value),
    open_providers_fn: &mut dyn FnMut(),
) {
    let no_devices = !snap.hue_paired && snap.rooms.is_empty();
    if no_devices {
        render_setup_card(ui, pal, snap, state, send, open_providers_fn);
        return;
    }

    // Pairing banner if adding/repairing a Hue Bridge while extra providers exist
    if !snap.pair_ip.is_empty() {
        render_pairing_banner(ui, pal, snap, send);
    }

    // Search + Filter pills + Quick All Controls
    ui.horizontal_wrapped(|ui| {
        for (f, label) in [
            (RoomFilter::All, tr("All")),
            (RoomFilter::On, tr("On")),
            (RoomFilter::Rooms, tr("Rooms")),
            (RoomFilter::Zones, tr("Zones")),
            (RoomFilter::Favorites, tr("Favorites")),
        ] {
            let active = state.filter == f;
            let text = RichText::new(label).size(12.0).color(if active {
                Color32::BLACK
            } else {
                pal.text_pri
            });
            let btn = egui::Button::new(text)
                .fill(if active { pal.accent } else { pal.card })
                .rounding(Rounding::same(14.0));
            if ui.add(btn).clicked() {
                state.filter = f;
            }
        }
        ui.add_space(6.0);
        ui.add(
            egui::TextEdit::singleline(&mut state.search)
                .desired_width(170.0)
                .hint_text(tr("Search rooms, lights, scenes...")),
        );
        if !state.search.is_empty() && ui.small_button("x").clicked() {
            state.search.clear();
        }
    });

    ui.add_space(6.0);

    // Pinned Favorites Strip
    if !config.favorites.is_empty() {
        render_favorites_strip(ui, pal, snap, config, send);
        ui.add_space(6.0);
    }

    let query = state.search.trim().to_ascii_lowercase();
    let rooms: Vec<&RoomInfo> = snap
        .rooms
        .iter()
        .filter(|r| match state.filter {
            RoomFilter::All => true,
            RoomFilter::On => r.any_on || r.on,
            RoomFilter::Rooms => r.kind == "room",
            RoomFilter::Zones => r.kind == "zone",
            RoomFilter::Favorites => {
                config.is_favorite("room", &r.id)
                    || r.lights.iter().any(|l| config.is_favorite("light", &l.id))
            }
        })
        .filter(|r| {
            query.is_empty()
                || r.name.to_ascii_lowercase().contains(&query)
                || r.lights
                    .iter()
                    .any(|l| l.name.to_ascii_lowercase().contains(&query))
                || r.scenes
                    .iter()
                    .any(|s| s.name.to_ascii_lowercase().contains(&query))
        })
        .collect();

    egui::ScrollArea::vertical().id_salt("lights_scroll").show(ui, |ui| {
        if rooms.is_empty() {
            Frame::none()
                .fill(pal.card)
                .rounding(Rounding::same(8.0))
                .inner_margin(Margin::same(16.0))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(tr("No matching rooms or lights."))
                            .color(pal.text_dim),
                    );
                });
        } else {
            for room in rooms {
                render_room_card(ui, pal, snap, room, config, state, send);
                ui.add_space(8.0);
            }
        }

        if !snap.sensors.is_empty() || !snap.motion_areas.is_empty() {
            ui.add_space(4.0);
            render_sensors_section(ui, pal, snap, state, send);
        }
    });
}

fn render_setup_card(
    ui: &mut Ui,
    pal: &SkinPalette,
    snap: &Snapshot,
    state: &mut LightsTabState,
    send: &dyn Fn(Value),
    open_providers_fn: &mut dyn FnMut(),
) {
    Frame::none()
        .fill(pal.card)
        .stroke(Stroke::new(1.0, pal.border))
        .rounding(Rounding::same(10.0))
        .inner_margin(Margin::same(16.0))
        .show(ui, |ui| {
            ui.heading(RichText::new(tr("Pair Bridge or Add Local Lights")).color(pal.text_pri));
            ui.add_space(4.0);
            ui.label(
                RichText::new(tr(
                    "Connect a Philips Hue Bridge over local HTTPS or add Home Assistant, WLED, WiZ, LIFX, Govee, Nanoleaf, Shelly, or IKEA DIRIGERA devices.",
                ))
                .color(pal.text_dim),
            );
            ui.add_space(10.0);

            if !snap.pair_ip.is_empty() {
                render_pairing_banner(ui, pal, snap, send);
                ui.add_space(10.0);
            }

            ui.horizontal(|ui| {
                ui.label(tr("Bridge IP:"));
                ui.add(
                    egui::TextEdit::singleline(&mut state.manual_ip)
                        .desired_width(160.0)
                        .hint_text("192.168.178.50"),
                );
                if ui.button(tr("Pair Hue Bridge")).clicked() && !state.manual_ip.trim().is_empty() {
                    send(json!({"cmd": "pair", "ip": state.manual_ip.trim()}));
                }
                if ui.button(tr("Discover on LAN")).clicked() {
                    send(json!({"cmd": "discover"}));
                }
                if ui.button(tr("Other Brands...")).clicked() {
                    open_providers_fn();
                }
            });

            if snap.discovering {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(tr("Searching local network...")).color(pal.text_dim));
                });
            }

            if !snap.candidates.is_empty() {
                ui.add_space(8.0);
                ui.label(RichText::new(tr("Discovered Hue Bridges")).strong().color(pal.text_pri));
                for c in &snap.candidates {
                    ui.horizontal(|ui| {
                        ui.label(format!("{} ({})", c.name, c.ip));
                        if ui.button(tr("Pair")).clicked() {
                            state.manual_ip = c.ip.clone();
                            send(json!({"cmd": "pair", "ip": c.ip}));
                        }
                    });
                }
            }
        });
}

fn render_pairing_banner(ui: &mut Ui, pal: &SkinPalette, snap: &Snapshot, send: &dyn Fn(Value)) {
    Frame::none()
        .fill(pal.accent.linear_multiply(0.16))
        .stroke(Stroke::new(1.0, pal.accent))
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::same(10.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(
                    RichText::new(format!(
                        "{} ({}) — {}s",
                        tr("Press the round link button on the bridge"),
                        snap.pair_ip,
                        snap.pair_remaining
                    ))
                    .strong()
                    .color(pal.text_pri),
                );
                if ui.button(tr("Cancel")).clicked() {
                    send(json!({"cmd": "cancel_pair"}));
                }
            });
        });
}

fn render_favorites_strip(
    ui: &mut Ui,
    pal: &SkinPalette,
    snap: &Snapshot,
    config: &Config,
    send: &dyn Fn(Value),
) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("★").color(pal.accent).size(13.0));
        for fav in &config.favorites {
            if fav.kind == "room" {
                if let Some(r) = snap.rooms.iter().find(|r| r.id == fav.id) {
                    let on = r.any_on || r.on;
                    let col = if on {
                        parse_hex_color(&r.color).unwrap_or(pal.accent)
                    } else {
                        pal.track
                    };
                    let btn = egui::Button::new(
                        RichText::new(format!("{} ({}%)", r.name, r.bri.round() as i32))
                            .size(11.5)
                            .color(if on { Color32::BLACK } else { pal.text_pri }),
                    )
                    .fill(if on { col } else { pal.card })
                    .rounding(Rounding::same(12.0));
                    if ui.add(btn).clicked() && !r.grouped_light.is_empty() {
                        send(json!({"cmd": "group", "id": r.grouped_light, "on": !on}));
                    }
                }
            } else if fav.kind == "light" {
                for r in &snap.rooms {
                    if let Some(l) = r.lights.iter().find(|l| l.id == fav.id) {
                        let col = if l.on {
                            parse_hex_color(&l.color).unwrap_or(pal.accent)
                        } else {
                            pal.track
                        };
                        let btn = egui::Button::new(
                            RichText::new(&l.name)
                                .size(11.5)
                                .color(if l.on { Color32::BLACK } else { pal.text_pri }),
                        )
                        .fill(if l.on { col } else { pal.card })
                        .rounding(Rounding::same(12.0));
                        if ui.add(btn).clicked() {
                            send(json!({"cmd": "light", "id": l.id, "on": !l.on}));
                        }
                        break;
                    }
                }
            }
        }
    });
}

fn render_room_card(
    ui: &mut Ui,
    pal: &SkinPalette,
    snap: &Snapshot,
    room: &RoomInfo,
    config: &mut Config,
    state: &mut LightsTabState,
    send: &dyn Fn(Value),
) {
    let is_on = room.any_on || room.on;
    let glow = parse_hex_color(&room.color).unwrap_or(pal.accent);
    let border = if is_on {
        glow.linear_multiply(0.65)
    } else {
        pal.border
    };
    let expanded = state.expanded_rooms.contains(&room.id);

    Frame::none()
        .fill(if is_on { pal.card_lit } else { pal.card })
        .stroke(Stroke::new(if is_on { 1.3 } else { 1.0 }, border))
        .rounding(Rounding::same(9.0))
        .inner_margin(Margin::symmetric(12.0, 10.0))
        .show(ui, |ui| {
            // Header row
            ui.horizontal(|ui| {
                let (dot_rect, dot_resp) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
                draw_lamp_glyph(ui.painter(), dot_rect.center(), 7.0, "bulb", glow, is_on);
                if dot_resp.clicked() && !room.grouped_light.is_empty() {
                    send(json!({"cmd": "group", "id": room.grouped_light, "on": !is_on}));
                }

                let title_resp = ui.add(
                    egui::Label::new(RichText::new(&room.name).strong().size(14.0).color(pal.text_pri))
                        .sense(Sense::click()),
                );
                if title_resp.clicked() {
                    if expanded {
                        state.expanded_rooms.remove(&room.id);
                    } else {
                        state.expanded_rooms.insert(room.id.clone());
                    }
                }

                if room.kind == "zone" {
                    ui.label(
                        RichText::new(format!("[{}]", tr("Zone")))
                            .size(11.0)
                            .color(pal.text_dim),
                    );
                }
                if !room.badge.is_empty() {
                    ui.label(RichText::new(&room.badge).size(10.5).color(pal.accent));
                }

                let lit_txt = format!("{}/{} on", room.on_count, room.lights.len());
                ui.label(RichText::new(lit_txt).size(11.5).color(pal.text_dim));

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let toggle_lbl = if is_on { tr("On") } else { tr("Off") };
                    let t_btn = egui::Button::new(
                        RichText::new(toggle_lbl)
                            .size(11.5)
                            .color(if is_on { Color32::BLACK } else { pal.text_pri }),
                    )
                    .fill(if is_on { glow } else { pal.track })
                    .rounding(Rounding::same(12.0));
                    if ui.add(t_btn).clicked() && !room.grouped_light.is_empty() {
                        send(json!({"cmd": "group", "id": room.grouped_light, "on": !is_on}));
                    }

                    let is_fav = config.is_favorite("room", &room.id);
                    let fav_lbl = if is_fav { tr("Remove from favorites") } else { tr("Add to favorites") };
                    if crate::ui::theme::star_button(ui, pal, is_fav, &fav_lbl).clicked() {
                        config.toggle_favorite("room", &room.id);
                        let _ = config.save();
                    }

                    let excl = config.exclude_all_on.contains(&room.id);
                    let excl_btn = ui
                        .small_button(if excl { tr("Skip All-On") } else { tr("All-On") })
                        .on_hover_text(tr("Include or exclude this room from All On"));
                    if excl_btn.clicked() {
                        if excl {
                            config.exclude_all_on.remove(&room.id);
                        } else {
                            config.exclude_all_on.insert(room.id.clone());
                        }
                        let _ = config.save();
                    }

                    let arrow = if expanded { "v" } else { ">" };
                    if ui.small_button(arrow).clicked() {
                        if expanded {
                            state.expanded_rooms.remove(&room.id);
                        } else {
                            state.expanded_rooms.insert(room.id.clone());
                        }
                    }
                });
            });

            // Brightness slider
            if !room.grouped_light.is_empty() {
                ui.add_space(4.0);
                let mut bri = room.bri.clamp(1.0, 100.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{}%", bri.round() as i32)).size(11.5).color(pal.text_dim));
                    let sl = egui::Slider::new(&mut bri, 1.0..=100.0)
                        .show_value(false)
                        .trailing_fill(true);
                    let resp = ui.add_sized([ui.available_width().max(120.0), 16.0], sl);
                    if resp.drag_stopped() || (resp.changed() && !ui.input(|i| i.pointer.any_down())) {
                        send(json!({"cmd": "group", "id": room.grouped_light, "bri": bri}));
                    }
                });
            }

            // Scenes strip
            if !room.scenes.is_empty() {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for sc in &room.scenes {
                        let dot_col = sc
                            .palette
                            .first()
                            .and_then(|h| parse_hex_color(h))
                            .unwrap_or(pal.accent);
                        let btn = egui::Button::new(
                            RichText::new(&sc.name)
                                .size(11.5)
                                .color(if sc.active { Color32::BLACK } else { pal.text_pri }),
                        )
                        .fill(if sc.active { dot_col } else { pal.surface })
                        .stroke(Stroke::new(1.0_f32, dot_col.linear_multiply(0.75)))
                        .rounding(Rounding::same(11.0));
                        if ui.add(btn).clicked() {
                            send(json!({"cmd": "scene", "id": sc.id}));
                        }
                    }
                });
            }

            // Expanded lights
            if expanded {
                ui.add_space(6.0);
                ui.separator();
                for light in &room.lights {
                    render_light_row(ui, pal, snap, light, config, state, send);
                    ui.add_space(4.0);
                }

                // Save room snapshot as scene (for Hue rooms)
                if room.kind == "room" && room.provider.is_empty() {
                    ui.add_space(4.0);
                    let mut clear_scene = false;
                    if let Some((ref rid, ref mut name)) = state.new_scene_room {
                        if rid == &room.id {
                            ui.horizontal(|ui| {
                                ui.add(egui::TextEdit::singleline(name).desired_width(150.0).hint_text(tr("Scene name")));
                                if ui.small_button(tr("Save")).clicked() && !name.trim().is_empty() {
                                    send(json!({"cmd": "scene_create", "room_id": room.id, "name": name.trim()}));
                                    clear_scene = true;
                                }
                                if ui.small_button(tr("Cancel")).clicked() {
                                    clear_scene = true;
                                }
                            });
                        }
                    } else if ui.small_button(format!("+ {}", tr("Save Current as Scene"))).clicked() {
                        state.new_scene_room = Some((room.id.clone(), String::new()));
                    }
                    if clear_scene {
                        state.new_scene_room = None;
                    }
                }
            }
        });
}

fn render_light_row(
    ui: &mut Ui,
    pal: &SkinPalette,
    snap: &Snapshot,
    light: &LightInfo,
    config: &mut Config,
    state: &mut LightsTabState,
    send: &dyn Fn(Value),
) {
    let col = if light.on {
        parse_hex_color(&light.color).unwrap_or(pal.accent)
    } else {
        pal.text_dim
    };
    let expanded = state.expanded_lights.contains(&light.id);

    Frame::none()
        .fill(pal.surface)
        .rounding(Rounding::same(6.0))
        .inner_margin(Margin::symmetric(10.0, 6.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (r, resp) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::click());
                draw_lamp_glyph(ui.painter(), r.center(), 6.0, "bulb", col, light.on);
                if resp.clicked() {
                    send(json!({"cmd": "light", "id": light.id, "on": !light.on}));
                }

                let lbl = ui.add(
                    egui::Label::new(RichText::new(&light.name).color(pal.text_pri).size(12.5))
                        .sense(Sense::click()),
                );
                if lbl.clicked() {
                    if expanded {
                        state.expanded_lights.remove(&light.id);
                    } else {
                        state.expanded_lights.insert(light.id.clone());
                    }
                }

                if !light.badge.is_empty() {
                    ui.label(RichText::new(&light.badge).size(10.0).color(pal.accent));
                }
                if light.motion_aware {
                    ui.label(RichText::new("MotionAware").size(10.0).color(pal.ok));
                }
                if light.reachable == Some(false) {
                    ui.label(RichText::new("Unreachable").size(10.5).color(pal.err));
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let btn = egui::Button::new(
                        RichText::new(if light.on { tr("On") } else { tr("Off") })
                            .size(11.0)
                            .color(if light.on { Color32::BLACK } else { pal.text_pri }),
                    )
                    .fill(if light.on { col } else { pal.track })
                    .rounding(Rounding::same(10.0));
                    if ui.add(btn).clicked() {
                        send(json!({"cmd": "light", "id": light.id, "on": !light.on}));
                    }
                    let is_fav = config.is_favorite("light", &light.id);
                    let fav_lbl = if is_fav { tr("Remove from favorites") } else { tr("Add to favorites") };
                    if crate::ui::theme::star_button(ui, pal, is_fav, &fav_lbl).clicked() {
                        config.toggle_favorite("light", &light.id);
                        let _ = config.save();
                    }
                    if ui.small_button(if expanded { "v" } else { ">" }).clicked() {
                        if expanded {
                            state.expanded_lights.remove(&light.id);
                        } else {
                            state.expanded_lights.insert(light.id.clone());
                        }
                    }
                });
            });

            if light.dimmable {
                let mut bri = light.bri.clamp(1.0, 100.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{}%", bri.round() as i32)).size(11.0).color(pal.text_dim));
                    let resp = ui.add(
                        egui::Slider::new(&mut bri, 1.0..=100.0)
                            .show_value(false)
                            .trailing_fill(true),
                    );
                    if resp.drag_stopped() || (resp.changed() && !ui.input(|i| i.pointer.any_down())) {
                        send(json!({"cmd": "light", "id": light.id, "bri": bri}));
                    }
                });
            }

            if expanded {
                ui.add_space(4.0);
                if light.supports_ct {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(tr("Warmth:")).size(11.0).color(pal.text_dim));
                        for (mirek, label) in KELVIN_PRESETS {
                            let c = mirek_to_color(mirek);
                            if ui
                                .add(egui::Button::new(RichText::new(label).size(10.5).color(Color32::BLACK)).fill(c))
                                .clicked()
                            {
                                send(json!({"cmd": "light", "id": light.id, "mirek": mirek}));
                            }
                        }
                    });
                }
                if light.supports_color {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(tr("Color:")).size(11.0).color(pal.text_dim));
                        for hex in COLOR_SWATCHES {
                            let sc = parse_hex_color(hex).unwrap_or(Color32::WHITE);
                            let (r, resp) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
                            ui.painter().circle_filled(r.center(), 7.0, sc);
                            if resp.clicked() {
                                let xy = color_to_xy(sc);
                                send(json!({"cmd": "light", "id": light.id, "xy": xy}));
                            }
                        }
                    });
                }
                if !light.available_effects.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(tr("Effect:")).size(11.0).color(pal.text_dim));
                        for &(eid, ename) in &HUE_EFFECTS {
                            if eid == "no_effect" || light.available_effects.iter().any(|e| e == eid) {
                                let active = light.effect == eid || (light.effect.is_empty() && eid == "no_effect");
                                if ui.selectable_label(active, ename).clicked() {
                                    send(json!({"cmd": "light", "id": light.id, "effect": eid}));
                                }
                            }
                        }
                    });
                }
                if !snap.themes.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(tr("Themes:")).size(11.0).color(pal.text_dim));
                        for th in &snap.themes {
                            let c = parse_hex_color(&th.hex).unwrap_or(pal.accent);
                            if ui
                                .add(
                                    egui::Button::new(RichText::new(&th.name).size(10.5).color(Color32::BLACK))
                                        .fill(c)
                                        .rounding(Rounding::same(10.0)),
                                )
                                .clicked()
                            {
                                send(json!({"cmd": "theme_apply", "theme_id": th.id, "light_id": light.id}));
                            }
                        }
                    });
                }
                // Rename & save custom theme controls
                ui.horizontal(|ui| {
                    if light.provider.is_empty() {
                        let mut clear_rename = false;
                        if let Some((ref lid, ref mut rname)) = state.renaming_light {
                            if lid == &light.id {
                                ui.add(egui::TextEdit::singleline(rname).desired_width(130.0));
                                if ui.small_button(tr("Save")).clicked() && !rname.trim().is_empty() {
                                    send(json!({"cmd": "light_rename", "id": light.id, "name": rname.trim()}));
                                    clear_rename = true;
                                }
                                if ui.small_button(tr("Cancel")).clicked() {
                                    clear_rename = true;
                                }
                            }
                        } else if ui.small_button(tr("Rename")).clicked() {
                            state.renaming_light = Some((light.id.clone(), light.name.clone()));
                        }
                        if clear_rename {
                            state.renaming_light = None;
                        }
                    }

                    let mut clear_theme = false;
                    if let Some((ref lid, ref mut tname)) = state.new_theme_light {
                        if lid == &light.id {
                            ui.add(egui::TextEdit::singleline(tname).desired_width(130.0).hint_text(tr("Theme name")));
                            if ui.small_button(tr("Save Theme")).clicked() && !tname.trim().is_empty() {
                                send(json!({
                                    "cmd": "theme_save",
                                    "theme": {
                                        "name": tname.trim(),
                                        "hex": if light.color.is_empty() { "#ffd27a" } else { &light.color },
                                        "mirek": light.mirek,
                                        "bri": light.bri,
                                        "effect": if light.effect.is_empty() { "no_effect" } else { &light.effect }
                                    }
                                }));
                                clear_theme = true;
                            }
                            if ui.small_button(tr("Cancel")).clicked() {
                                clear_theme = true;
                            }
                        }
                    } else if ui.small_button(tr("Save as Theme")).clicked() {
                        state.new_theme_light = Some((light.id.clone(), String::new()));
                    }
                    if clear_theme {
                        state.new_theme_light = None;
                    }
                });
            }
        });
}

fn render_sensors_section(
    ui: &mut Ui,
    pal: &SkinPalette,
    snap: &Snapshot,
    state: &mut LightsTabState,
    send: &dyn Fn(Value),
) {
    Frame::none()
        .fill(pal.card)
        .stroke(Stroke::new(1.0, pal.border))
        .rounding(Rounding::same(9.0))
        .inner_margin(Margin::same(10.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{} ({}) & MotionAware ({})",
                        tr("Sensors"),
                        snap.sensors.len(),
                        snap.motion_areas.len()
                    ))
                    .strong()
                    .color(pal.text_pri),
                );
                if ui.small_button(if state.show_sensors { tr("Hide") } else { tr("Show") }).clicked() {
                    state.show_sensors = !state.show_sensors;
                }
            });
            if state.show_sensors {
                ui.add_space(6.0);
                for s in &snap.sensors {
                    ui.horizontal(|ui| {
                        let status = if s.motion {
                            tr("Motion")
                        } else if s.open {
                            tr("Open")
                        } else if !s.last_event.is_empty() {
                            s.last_event.clone()
                        } else {
                            tr("Idle")
                        };
                        ui.label(RichText::new(format!("• {} [{}] — {}", s.name, s.kind, status)).color(pal.text_pri));
                        if let Some(t) = s.temperature {
                            ui.label(RichText::new(format!("{t:.1}°C")).size(11.0).color(pal.text_dim));
                        }
                        if let Some(b) = s.battery {
                            ui.label(RichText::new(format!("{b}%")).size(11.0).color(pal.text_dim));
                        }
                        if matches!(s.kind.as_str(), "motion" | "contact") && s.provider.is_empty() {
                            let mut en = s.enabled;
                            if ui.checkbox(&mut en, tr("Enabled")).changed() {
                                send(json!({"cmd": "sensor_toggle", "kind": s.kind, "id": s.id, "enabled": en}));
                            }
                        }
                    });
                }
                for ma in &snap.motion_areas {
                    ui.horizontal(|ui| {
                        let mut en = ma.enabled;
                        if ui.checkbox(&mut en, &ma.name).changed() {
                            send(json!({"cmd": "motion_area_update", "id": ma.id, "enabled": en}));
                        }
                        if ma.motion {
                            ui.label(RichText::new(tr("Motion detected")).color(pal.ok).size(11.5));
                        }
                    });
                }
            }
        });
}
