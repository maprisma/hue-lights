use std::collections::HashMap;
use std::fs;
use std::sync::{Arc, Mutex};
use std::time::UNIX_EPOCH;

use egui::{Color32, Frame, Margin, Pos2, Rect, RichText, Rounding, Sense, Stroke, TextureHandle, Ui, Vec2};
use serde_json::{json, Value};

use crate::i18n::tr;
use crate::model::{
    parse_hex_color, AmbientTime, FloorMeta, FloorplanDoc, FloorplanLamp,
    FloorplanSensorPin, FloorplanStamp, LightInfo, MapSubMode, PlannedFixture, Snapshot,
    FLOORPLAN_TEMPLATES, LAMP_ICONS, STAMP_KINDS,
};
use crate::ui::theme::{draw_lamp_glyph, pick_floorplan_image_dialog, SkinPalette};

#[derive(Clone, PartialEq, Eq)]
struct BgCacheKey {
    path: String,
    len: u64,
    mtime_nanos: u128,
}

pub struct MapTabState {
    pub draft: Option<FloorplanDoc>,
    pub dirty: bool,
    pub mode: MapSubMode,
    pub ambient: AmbientTime,
    pub show_templates: bool,
    pub zoom: f32,
    pub pan: Vec2,
    pub selected_box: Option<String>,
    pub selected_lamp: Option<String>,
    pub new_floor_name: String,
    pub stamp_tool: String,
    pub bg_opacity: f32,
    pub bg_fit: String,
    pub last_snap_bg_json: String,
    bg_tex: Arc<Mutex<Option<(BgCacheKey, TextureHandle)>>>,
}

impl Default for MapTabState {
    fn default() -> Self {
        Self {
            draft: None,
            dirty: false,
            mode: MapSubMode::Map,
            ambient: AmbientTime::Night,
            show_templates: false,
            zoom: 1.0,
            pan: Vec2::ZERO,
            selected_box: None,
            selected_lamp: None,
            new_floor_name: String::new(),
            stamp_tool: "sofa".to_string(),
            bg_opacity: 0.35,
            bg_fit: "contain".to_string(),
            last_snap_bg_json: String::new(),
            bg_tex: Arc::new(Mutex::new(None)),
        }
    }
}

pub fn render_map_tab(
    ui: &mut Ui,
    pal: &SkinPalette,
    snap: &Snapshot,
    state: &mut MapTabState,
    send: &dyn Fn(Value),
) {
    if let Some(ref fp) = snap.floorplan {
        let bg_json = serde_json::to_string(&fp.background).unwrap_or_default();
        if !state.dirty {
            state.draft = Some(fp.clone());
            state.last_snap_bg_json = bg_json;
            state.bg_opacity = fp.background.opacity.clamp(0.05, 1.0);
            if !fp.background.fit.is_empty() {
                state.bg_fit = fp.background.fit.clone();
            }
        } else if bg_json != state.last_snap_bg_json {
            // Merge helper-confirmed background changes into the dirty draft for rendering.
            state.last_snap_bg_json = bg_json;
            if let Some(ref mut draft) = state.draft {
                draft.background = fp.background.clone();
            }
        }
    }
    let Some(mut fp) = state.draft.clone() else {
        Frame::none().fill(pal.card).rounding(Rounding::same(8.0)).inner_margin(Margin::same(16.0)).show(ui, |ui| {
            ui.label(RichText::new(tr("Connect lights or generate a Floorplan Studio template to get started.")).color(pal.text_dim));
            if ui.button(tr("Create Starter Floorplan")).clicked() {
                send(json!({"cmd": "floorplan_template", "template_id": "studio_loft", "include_plan": false}));
            }
        });
        return;
    };

    if fp.active_floor_id.is_empty() {
        fp.active_floor_id = fp.floors.first().map(|f| f.id.clone()).unwrap_or_else(|| "eg".into());
    }
    if fp.canvas.width < 100.0 || fp.canvas.height < 100.0 {
        fp.canvas.width = 1600.0;
        fp.canvas.height = 1000.0;
    }

    // Top studio toolbar
    ui.horizontal_wrapped(|ui| {
        for (m, lbl) in [
            (MapSubMode::Map, tr("Map")),
            (MapSubMode::Plan, tr("Plan")),
            (MapSubMode::Rules, tr("Rules")),
        ] {
            let active = state.mode == m;
            if ui
                .add(
                    egui::Button::new(RichText::new(lbl).size(12.0).color(if active { Color32::BLACK } else { pal.text_pri }))
                        .fill(if active { pal.accent } else { pal.card })
                        .rounding(Rounding::same(12.0)),
                )
                .clicked()
            {
                state.mode = m;
            }
        }

        ui.separator();

        for (amb, lbl) in [
            (AmbientTime::Day, tr("Day")),
            (AmbientTime::Dusk, tr("Dusk")),
            (AmbientTime::Night, tr("Night")),
        ] {
            if ui.selectable_label(state.ambient == amb, lbl).clicked() {
                state.ambient = amb;
            }
        }

        ui.separator();
        if ui.button(tr("Templates")).clicked() {
            state.show_templates = !state.show_templates;
        }
        if ui.button(tr("Background...")).clicked() {
            if let Some(chosen) = pick_floorplan_image_dialog() {
                send(json!({
                    "cmd": "floorplan_bg_set",
                    "path": chosen,
                    "opacity": state.bg_opacity,
                    "fit": state.bg_fit,
                }));
            }
        }
        if !fp.background.path.is_empty() && ui.small_button(tr("Clear BG")).clicked() {
            send(json!({"cmd": "floorplan_bg_clear"}));
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if state.dirty {
                if ui
                    .add(egui::Button::new(RichText::new(tr("Save Map")).color(Color32::BLACK)).fill(pal.ok))
                    .clicked()
                {
                    if let Ok(v) = serde_json::to_value(&fp) {
                        send(json!({"cmd": "floorplan_save", "floorplan": v, "preserve_background": true}));
                        state.draft = Some(fp.clone());
                        state.dirty = false;
                    }
                }
            }
            if snap.hue_paired && ui.button(tr("Sync All to Bridge")).clicked() {
                if state.dirty {
                    if let Ok(v) = serde_json::to_value(&fp) {
                        send(json!({"cmd": "floorplan_save", "floorplan": v, "preserve_background": true}));
                        state.dirty = false;
                    }
                }
                send(json!({"cmd": "floorplan_sync_all"}));
            }
        });
    });

    // Multi-floor switcher bar
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(tr("Floors:")).size(11.5).color(pal.text_dim));
        for f in &fp.floors {
            let active = f.id == fp.active_floor_id;
            if ui.selectable_label(active, &f.name).clicked() {
                fp.active_floor_id = f.id.clone();
                state.dirty = true;
            }
        }
        ui.add(
            egui::TextEdit::singleline(&mut state.new_floor_name)
                .desired_width(110.0)
                .hint_text(tr("Add floor...")),
        );
        if ui.small_button("+").clicked() && !state.new_floor_name.trim().is_empty() {
            let idx = fp.floors.len() + 1;
            let fid = format!("f{idx}");
            fp.floors.push(FloorMeta {
                id: fid.clone(),
                name: state.new_floor_name.trim().to_string(),
                level: idx as i32 - 1,
            });
            fp.active_floor_id = fid;
            state.new_floor_name.clear();
            state.dirty = true;
        }
    });

    if state.show_templates {
        Frame::none()
            .fill(pal.surface)
            .stroke(Stroke::new(1.0, pal.border))
            .rounding(Rounding::same(8.0))
            .inner_margin(Margin::same(8.0))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(tr("Starter Gallery:")).strong().color(pal.text_pri));
                    for &(tid, tlabel) in &FLOORPLAN_TEMPLATES {
                        if ui.button(tlabel).clicked() {
                            send(json!({"cmd": "floorplan_template", "template_id": tid, "include_plan": state.mode == MapSubMode::Plan}));
                            state.show_templates = false;
                            state.dirty = false;
                        }
                    }
                });
            });
    }

    ui.add_space(4.0);

    let lights_map: HashMap<&str, &LightInfo> = snap
        .rooms
        .iter()
        .flat_map(|r| r.lights.iter())
        .map(|l| (l.id.as_str(), l))
        .collect();

    let avail = ui.available_size();
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            Vec2::new(220.0, avail.y.max(360.0)),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                render_map_sidebar(ui, pal, snap, &mut fp, state);
            },
        );

        ui.separator();

        ui.allocate_ui_with_layout(
            Vec2::new((avail.x - 236.0).max(280.0), avail.y.max(360.0)),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                render_map_canvas(ui, pal, snap, &mut fp, &lights_map, state, send);
            },
        );
    });

    if state.dirty {
        state.draft = Some(fp);
    }
}

fn render_map_sidebar(
    ui: &mut Ui,
    pal: &SkinPalette,
    snap: &Snapshot,
    fp: &mut FloorplanDoc,
    state: &mut MapTabState,
) {
    let active_floor = fp.active_floor_id.clone();
    Frame::none()
        .fill(pal.card)
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::same(8.0))
        .show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("map_sidebar").show(ui, |ui| {
                ui.label(RichText::new(tr("Lamps")).strong().color(pal.text_pri));
                let mut seen_lamps = std::collections::HashSet::new();
                for r in &snap.rooms {
                    for l in &r.lights {
                        if !seen_lamps.insert(l.id.as_str()) {
                            continue;
                        }
                        let placed = fp.lamps.contains_key(&l.id);
                        ui.horizontal(|ui| {
                            let col = if l.on {
                                parse_hex_color(&l.color).unwrap_or(pal.accent)
                            } else {
                                pal.text_dim
                            };
                            let (dr, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                            if placed {
                                ui.painter().circle_filled(dr.center(), 3.5, col);
                            } else {
                                ui.painter().circle_stroke(dr.center(), 3.5, Stroke::new(1.0_f32, col));
                            }
                            let status_lbl = if placed { tr("Placed") } else { tr("Not placed") };
                            let a11y_text = format!("{}: {}", l.name, status_lbl);
                            ui.label(RichText::new(&l.name).size(11.5).color(col))
                                .on_hover_text(&status_lbl)
                                .widget_info(|| {
                                    egui::WidgetInfo::labeled(
                                        egui::WidgetType::Label,
                                        true,
                                        a11y_text.clone(),
                                    )
                                });
                            if !placed && ui.small_button("+").clicked() {
                                fp.lamps.insert(
                                    l.id.clone(),
                                    FloorplanLamp {
                                        x: (fp.canvas.width * 0.5).round(),
                                        y: (fp.canvas.height * 0.5).round(),
                                        z: 0.0,
                                        icon: "bulb".into(),
                                        floor_id: active_floor.clone(),
                                    },
                                );
                                state.selected_lamp = Some(l.id.clone());
                                state.dirty = true;
                            }
                        });
                    }
                }

                ui.add_space(8.0);
                ui.label(RichText::new(tr("Furniture Stamps")).strong().color(pal.text_pri));
                ui.horizontal_wrapped(|ui| {
                    for &(kind, label) in &STAMP_KINDS {
                        if ui.selectable_label(state.stamp_tool == kind, label).clicked() {
                            state.stamp_tool = kind.to_string();
                        }
                    }
                });
                if ui.small_button(format!("+ {}", tr("Place Stamp on Floor"))).clicked() {
                    let id = format!("st-{}", fp.stamps.len() + 1);
                    fp.stamps.push(FloorplanStamp {
                        id,
                        kind: state.stamp_tool.clone(),
                        floor_id: active_floor.clone(),
                        x: (fp.canvas.width * 0.5).round(),
                        y: (fp.canvas.height * 0.5).round(),
                        w: 72.0,
                        h: 52.0,
                        rot: 0,
                    });
                    state.dirty = true;
                }

                if state.mode == MapSubMode::Plan {
                    ui.add_space(8.0);
                    ui.label(RichText::new(tr("Future Planner")).strong().color(pal.accent));
                    if ui.small_button(format!("+ {}", tr("Add Virtual Fixture"))).clicked() {
                        let idx = fp.planned_lights.len() + 1;
                        fp.planned_lights.push(PlannedFixture {
                            id: format!("pl-{idx}"),
                            name: format!("Planned Light {idx}"),
                            floor_id: active_floor.clone(),
                            x: (fp.canvas.width * 0.45).round(),
                            y: (fp.canvas.height * 0.45).round(),
                            strip_points: Vec::new(),
                            icon: "spot".into(),
                            lumens: 800,
                            kelvin: 3000,
                            beam_radius: 2.2,
                            color: "#ffd27a".into(),
                            on: true,
                            price: 59.0,
                            model_note: String::new(),
                        });
                        state.dirty = true;
                    }
                    let total_cost: f32 = fp.planned_lights.iter().map(|p| p.price).sum();
                    let total_lumens: u32 = fp.planned_lights.iter().map(|p| p.lumens).sum();
                    ui.label(
                        RichText::new(format!(
                            "{} items · {} lm · €{:.0}",
                            fp.planned_lights.len(),
                            total_lumens,
                            total_cost
                        ))
                        .size(11.0)
                        .color(pal.text_dim),
                    );
                }

                if !snap.sensors.is_empty() {
                    ui.add_space(8.0);
                    ui.label(RichText::new(tr("Sensors")).strong().color(pal.text_pri));
                    for s in &snap.sensors {
                        let placed = fp.sensors.contains_key(&s.id);
                        if !placed && ui.small_button(format!("+ {}", s.name)).clicked() {
                            fp.sensors.insert(
                                s.id.clone(),
                                FloorplanSensorPin {
                                    x: (fp.canvas.width * 0.4).round(),
                                    y: (fp.canvas.height * 0.4).round(),
                                    floor_id: active_floor.clone(),
                                },
                            );
                            state.dirty = true;
                        }
                    }
                }

                if let Some(ref sel_lid) = state.selected_lamp.clone() {
                    if let Some(lamp) = fp.lamps.get_mut(sel_lid) {
                        ui.add_space(8.0);
                        ui.label(RichText::new(tr("Selected Lamp Icon")).strong().color(pal.text_pri));
                        ui.horizontal_wrapped(|ui| {
                            for &icon in &LAMP_ICONS {
                                if ui.selectable_label(lamp.icon == icon, icon).clicked() {
                                    lamp.icon = icon.to_string();
                                    state.dirty = true;
                                }
                            }
                        });
                    }
                }
            });
        });
}

fn render_map_canvas(
    ui: &mut Ui,
    pal: &SkinPalette,
    snap: &Snapshot,
    fp: &mut FloorplanDoc,
    lights_map: &HashMap<&str, &LightInfo>,
    state: &mut MapTabState,
    send: &dyn Fn(Value),
) {
    let size = ui.available_size();
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let bg_col = match state.ambient {
        AmbientTime::Day => Color32::from_rgb(36, 40, 50),
        AmbientTime::Dusk => Color32::from_rgb(24, 24, 34),
        AmbientTime::Night => Color32::from_rgb(13, 14, 20),
    };
    let p = ui.painter_at(rect);
    p.rect_filled(rect, Rounding::same(8.0), bg_col);

    if resp.hovered() {
        let scroll = ui.input(|i| i.raw_scroll_delta.y);
        if scroll.abs() > 0.1 {
            state.zoom = (state.zoom * (1.0 + scroll * 0.0012)).clamp(0.5, 2.5);
        }
    }

    let cw = fp.canvas.width.max(200.0);
    let ch = fp.canvas.height.max(200.0);
    let pad = 16.0;
    let fit_scale = ((rect.width() - pad * 2.0) / cw)
        .min((rect.height() - pad * 2.0) / ch)
        .max(0.1)
        * state.zoom;
    let canvas_px = Vec2::new(cw * fit_scale, ch * fit_scale);
    let origin = rect.center() - canvas_px * 0.5 + state.pan;

    let to_screen = |cx: f32, cy: f32| Pos2::new(origin.x + cx * fit_scale, origin.y + cy * fit_scale);
    let to_canvas = |pos: Pos2| {
        (
            ((pos.x - origin.x) / fit_scale).clamp(10.0, cw - 10.0),
            ((pos.y - origin.y) / fit_scale).clamp(10.0, ch - 10.0),
        )
    };

    if !fp.background.path.is_empty() {
        ensure_bg_texture(ui.ctx(), &fp.background.path, &state.bg_tex);
        if let Ok(g) = state.bg_tex.lock() {
            if let Some((ref key, ref tex)) = *g {
                if key.path == fp.background.path {
                    let canvas_rect = Rect::from_min_size(origin, canvas_px);
                    let tex_sz = tex.size_vec2();
                    let (img_rect, uv_rect) = if tex_sz.x > 0.0 && tex_sz.y > 0.0 {
                        match fp.background.fit.as_str() {
                            "stretch" => (canvas_rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))),
                            "contain" => {
                                let s = (canvas_px.x / tex_sz.x).min(canvas_px.y / tex_sz.y);
                                let drawn = Vec2::new(tex_sz.x * s, tex_sz.y * s);
                                (Rect::from_center_size(canvas_rect.center(), drawn), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)))
                            }
                            _ => {
                                // cover: fill canvas uniformly and crop excess via UVs
                                let img_aspect = tex_sz.x / tex_sz.y;
                                let dst_aspect = (canvas_px.x / canvas_px.y.max(1.0)).max(0.01);
                                let uv = if img_aspect > dst_aspect {
                                    let w = (dst_aspect / img_aspect).clamp(0.01, 1.0);
                                    let pad_u = (1.0 - w) * 0.5;
                                    Rect::from_min_max(Pos2::new(pad_u, 0.0), Pos2::new(1.0 - pad_u, 1.0))
                                } else {
                                    let h = (img_aspect / dst_aspect).clamp(0.01, 1.0);
                                    let pad_v = (1.0 - h) * 0.5;
                                    Rect::from_min_max(Pos2::new(0.0, pad_v), Pos2::new(1.0, 1.0 - pad_v))
                                };
                                (canvas_rect, uv)
                            }
                        }
                    } else {
                        (canvas_rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)))
                    };
                    let tint = Color32::from_rgba_unmultiplied(
                        255,
                        255,
                        255,
                        (fp.background.opacity.clamp(0.05, 1.0) * 255.0) as u8,
                    );
                    p.image(tex.id(), img_rect, uv_rect, tint);
                }
            }
        }
    }

    // Subtle canvas frame & grid
    let canvas_rect = Rect::from_min_size(origin, canvas_px);
    p.rect_stroke(canvas_rect, Rounding::same(4.0), Stroke::new(1.0, pal.border.linear_multiply(0.45)));
    for step in 1..8 {
        let f = step as f32 / 8.0;
        let gc = Color32::from_rgba_unmultiplied(255, 255, 255, 12);
        p.line_segment([to_screen(cw * f, 0.0), to_screen(cw * f, ch)], Stroke::new(1.0, gc));
        p.line_segment([to_screen(0.0, ch * f), to_screen(cw, ch * f)], Stroke::new(1.0, gc));
    }

    let active_floor = fp.active_floor_id.clone();

    // Room polygons or rectangles
    for b in fp.boxes.iter().filter(|b| b.floor_id.is_empty() || b.floor_id == active_floor) {
        let fill = Color32::from_rgba_unmultiplied(45, 50, 66, 95);
        let stroke = Stroke::new(
            if state.selected_box.as_deref() == Some(b.id.as_str()) { 2.0 } else { 1.3 },
            pal.border,
        );
        if b.points.len() >= 3 {
            let pts: Vec<Pos2> = b.points.iter().map(|pt| to_screen(pt.x, pt.y)).collect();
            p.add(egui::Shape::convex_polygon(pts, fill, stroke));
            p.text(
                to_screen(b.x + 14.0, b.y + 12.0),
                egui::Align2::LEFT_TOP,
                &b.name,
                egui::FontId::proportional(12.5),
                pal.text_dim,
            );
        } else {
            let r = Rect::from_min_max(to_screen(b.x, b.y), to_screen(b.x + b.w, b.y + b.h));
            p.rect(r, Rounding::same(6.0), fill, stroke);
            p.text(
                r.min + Vec2::new(8.0, 6.0),
                egui::Align2::LEFT_TOP,
                &b.name,
                egui::FontId::proportional(12.5),
                pal.text_dim,
            );
        }
    }

    // Furniture stamps
    for st in fp.stamps.iter().filter(|s| s.floor_id.is_empty() || s.floor_id == active_floor) {
        let center = to_screen(st.x, st.y);
        let box_r = Rect::from_center_size(center, Vec2::new(st.w * fit_scale, st.h * fit_scale));
        p.rect(box_r, Rounding::same(3.0), Color32::from_rgba_unmultiplied(70, 76, 96, 115), Stroke::new(1.0, pal.border));
        p.text(center, egui::Align2::CENTER_CENTER, &st.kind, egui::FontId::proportional(10.0), pal.text_dim);
    }

    // Visual rule wires
    if state.mode == MapSubMode::Rules {
        for rule in &snap.rules {
            let src = fp
                .lamps
                .get(&rule.trigger_id)
                .map(|l| to_screen(l.x, l.y))
                .or_else(|| fp.sensors.get(&rule.trigger_id).map(|s| to_screen(s.x, s.y)));
            if let Some(spos) = src {
                for t in &rule.targets {
                    if let Some(dst) = fp.lamps.get(&t.id) {
                        p.line_segment([spos, to_screen(dst.x, dst.y)], Stroke::new(2.0, pal.accent));
                    }
                }
            }
        }
    }

    // Planned virtual fixtures
    if state.mode == MapSubMode::Plan {
        for pl in fp.planned_lights.iter().filter(|pl| pl.floor_id.is_empty() || pl.floor_id == active_floor) {
            let pos = to_screen(pl.x, pl.y);
            let col = parse_hex_color(&pl.color).unwrap_or(Color32::from_rgb(112, 198, 255));
            p.circle_stroke(pos, 18.0, Stroke::new(1.2, col.linear_multiply(0.55)));
            p.circle_filled(pos, 7.0, col);
            p.text(pos + Vec2::new(0.0, 12.0), egui::Align2::CENTER_TOP, &pl.name, egui::FontId::proportional(10.5), col);
        }
    }

    // Lamps (dict keyed by light_id)
    let mut drag_move: Option<(String, Pos2)> = None;
    let mut toggle_id: Option<String> = None;
    for (lid, lamp) in fp.lamps.iter() {
        if !lamp.floor_id.is_empty() && lamp.floor_id != active_floor {
            continue;
        }
        let info = lights_map.get(lid.as_str()).copied();
        let is_on = info.is_some_and(|l| l.on);
        let col = info
            .and_then(|l| parse_hex_color(&l.color))
            .unwrap_or(pal.accent);
        let bri_factor = info.map_or(0.6, |l| (l.bri / 100.0).clamp(0.25, 1.0));
        let center = to_screen(lamp.x, lamp.y);

        if is_on {
            for (mul, alpha) in [(36.0, 22u8), (24.0, 42), (14.0, 80)] {
                p.circle_filled(
                    center,
                    mul * bri_factor * state.zoom,
                    Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), alpha),
                );
            }
        }
        draw_lamp_glyph(&p, center, 11.0, &lamp.icon, col, is_on);
        if let Some(l) = info {
            p.text(
                center + Vec2::new(0.0, 13.0),
                egui::Align2::CENTER_TOP,
                &l.name,
                egui::FontId::proportional(11.0),
                pal.text_pri,
            );
        }

        let hit = Rect::from_center_size(center, Vec2::splat(26.0));
        let lresp = ui.interact(hit, egui::Id::new(("fp_lamp", lid)), Sense::click_and_drag());
        if lresp.dragged() {
            if let Some(pos) = lresp.interact_pointer_pos() {
                drag_move = Some((lid.clone(), pos));
            }
            state.selected_lamp = Some(lid.clone());
        } else if lresp.clicked() {
            state.selected_lamp = Some(lid.clone());
            toggle_id = Some(lid.clone());
        }
    }

    if let Some((lid, screen_pos)) = drag_move {
        let (cx, cy) = to_canvas(screen_pos);
        if let Some(l) = fp.lamps.get_mut(&lid) {
            l.x = cx.round();
            l.y = cy.round();
            state.dirty = true;
        }
    } else if let Some(lid) = toggle_id {
        if let Some(info) = lights_map.get(lid.as_str()) {
            send(json!({"cmd": "light", "id": lid, "on": !info.on}));
        }
    } else if resp.dragged() {
        state.pan += resp.drag_delta();
    }

    // Sensors (dict keyed by sensor_id)
    for (_sid, s) in fp.sensors.iter() {
        if !s.floor_id.is_empty() && s.floor_id != active_floor {
            continue;
        }
        let pos = to_screen(s.x, s.y);
        p.circle_filled(pos, 6.0, pal.ok);
        p.circle_stroke(pos, 9.0, Stroke::new(1.0, pal.ok.linear_multiply(0.5)));
    }
}

fn ensure_bg_texture(
    ctx: &egui::Context,
    path: &str,
    cache: &Arc<Mutex<Option<(BgCacheKey, TextureHandle)>>>,
) {
    let Ok(meta) = fs::metadata(path) else {
        return;
    };
    let mtime_nanos = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let key = BgCacheKey {
        path: path.to_string(),
        len: meta.len(),
        mtime_nanos,
    };
    if let Ok(g) = cache.lock() {
        if let Some((ref cached_key, _)) = *g {
            if cached_key == &key {
                return;
            }
        }
    }
    if let Ok(img) = image::open(path) {
        let rgba = img.to_rgba8();
        let size = [rgba.width() as usize, rgba.height() as usize];
        let color_img = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
        let tex = ctx.load_texture("floorplan_bg", color_img, egui::TextureOptions::LINEAR);
        if let Ok(mut g) = cache.lock() {
            *g = Some((key, tex));
        }
    }
}
