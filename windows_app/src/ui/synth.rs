use egui::{Color32, Frame, Margin, RichText, Rounding, Stroke, Ui, Vec2};
use serde_json::{json, Value};

use crate::i18n::tr;
use crate::model::{Snapshot, SYNTH_MODES, SYNTH_PALETTES, SYNTH_SOURCES};
use crate::ui::theme::SkinPalette;

pub fn render_synth_tab(
    ui: &mut Ui,
    pal: &SkinPalette,
    snap: &Snapshot,
    send: &dyn Fn(Value),
) {
    let s = &snap.synth;
    let source = if s.source.is_empty() { "demo" } else { s.source.as_str() };
    let mode = if s.mode.is_empty() { "club" } else { s.mode.as_str() };
    let palette = if s.palette.is_empty() { "neon" } else { s.palette.as_str() };
    let mut sens = if s.sensitivity > 0.0 { s.sensitivity } else { 1.0 };
    let mut smooth = s.smoothness.clamp(0.0, 0.95);

    egui::ScrollArea::vertical().id_salt("synth_scroll").show(ui, |ui| {
        Frame::none()
            .fill(pal.card)
            .stroke(Stroke::new(1.0, if s.running { pal.accent } else { pal.border }))
            .rounding(Rounding::same(10.0))
            .inner_margin(Margin::same(14.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.heading(RichText::new(tr("Audio-Reactive Light Synthesizer")).color(pal.text_pri));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let btn_lbl = if s.running { tr("Stop Synth") } else { tr("Start Synth") };
                        let btn = egui::Button::new(
                            RichText::new(btn_lbl)
                                .strong()
                                .color(if s.running { Color32::WHITE } else { Color32::BLACK }),
                        )
                        .fill(if s.running { pal.err } else { pal.accent })
                        .rounding(Rounding::same(14.0));
                        if ui.add(btn).clicked() {
                            send(json!({"cmd": "synth_toggle"}));
                        }
                    });
                });

                if !s.error.is_empty() {
                    ui.add_space(4.0);
                    ui.label(RichText::new(&s.error).color(pal.err));
                }

                ui.add_space(10.0);

                // Live 3-band EQ meters + beat indicator
                Frame::none()
                    .fill(pal.surface)
                    .rounding(Rounding::same(8.0))
                    .inner_margin(Margin::same(12.0))
                    .show(ui, |ui| {
                        let avail_w = ui.available_width().max(240.0);
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(avail_w, 86.0), egui::Sense::hover());
                        let p = ui.painter_at(rect);
                        let bands = [
                            ("Bass", s.bass.clamp(0.0, 1.0), Color32::from_rgb(255, 96, 118)),
                            ("Mids", s.mids.clamp(0.0, 1.0), Color32::from_rgb(102, 224, 170)),
                            ("Treble", s.treble.clamp(0.0, 1.0), Color32::from_rgb(112, 180, 255)),
                        ];
                        let col_w = (rect.width() - 90.0) / 3.0;
                        for (i, (label, val, col)) in bands.iter().enumerate() {
                            let x0 = rect.min.x + 8.0 + i as f32 * col_w;
                            let bar_rect = egui::Rect::from_min_max(
                                egui::pos2(x0, rect.min.y + 8.0),
                                egui::pos2(x0 + (col_w - 16.0).max(20.0), rect.max.y - 22.0),
                            );
                            p.rect_filled(bar_rect, Rounding::same(4.0), pal.track);
                            let fill_h = bar_rect.height() * *val;
                            let fill_rect = egui::Rect::from_min_max(
                                egui::pos2(bar_rect.min.x, bar_rect.max.y - fill_h),
                                bar_rect.max,
                            );
                            p.rect_filled(fill_rect, Rounding::same(4.0), *col);
                            p.text(
                                egui::pos2(bar_rect.center().x, rect.max.y - 10.0),
                                egui::Align2::CENTER_CENTER,
                                *label,
                                egui::FontId::proportional(11.5),
                                pal.text_dim,
                            );
                        }
                        let beat_center = egui::pos2(rect.max.x - 38.0, rect.center().y - 6.0);
                        p.circle_filled(
                            beat_center,
                            if s.beat { 16.0 } else { 11.0 },
                            if s.beat { pal.accent } else { pal.track },
                        );
                        p.text(
                            egui::pos2(beat_center.x, rect.max.y - 10.0),
                            egui::Align2::CENTER_CENTER,
                            "BEAT",
                            egui::FontId::proportional(11.0),
                            if s.beat { pal.accent } else { pal.text_dim },
                        );
                    });

                ui.add_space(10.0);

                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(tr("Source:")).strong().color(pal.text_pri));
                    for src in SYNTH_SOURCES {
                        let lbl = match src {
                            "system" => tr("System Audio (WASAPI)"),
                            "mic" => tr("Microphone"),
                            _ => tr("Demo Beat"),
                        };
                        if ui.selectable_label(source == src, lbl).clicked() {
                            send(json!({"cmd": "synth_config", "source": src}));
                        }
                    }
                });

                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(tr("Mode:")).strong().color(pal.text_pri));
                    for m in SYNTH_MODES {
                        if ui.selectable_label(mode == m, m).clicked() {
                            send(json!({"cmd": "synth_config", "mode": m}));
                        }
                    }
                });

                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(tr("Palette:")).strong().color(pal.text_pri));
                    for p_name in SYNTH_PALETTES {
                        if ui.selectable_label(palette == p_name, p_name).clicked() {
                            send(json!({"cmd": "synth_config", "palette": p_name}));
                        }
                    }
                });

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(tr("Sensitivity:"));
                    let r1 = ui.add(egui::Slider::new(&mut sens, 0.2..=3.0));
                    if r1.drag_stopped() || (r1.changed() && !ui.input(|i| i.pointer.any_down())) {
                        send(json!({"cmd": "synth_config", "sensitivity": sens}));
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Smoothness:"));
                    let r2 = ui.add(egui::Slider::new(&mut smooth, 0.0..=0.95));
                    if r2.drag_stopped() || (r2.changed() && !ui.input(|i| i.pointer.any_down())) {
                        send(json!({"cmd": "synth_config", "smoothness": smooth}));
                    }
                });

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(tr("Target Room:"));
                    egui::ComboBox::from_id_salt("synth_room")
                        .selected_text(if s.room_id.is_empty() { tr("All Hue Color Lights") } else { s.room_id.clone() })
                        .show_ui(ui, |ui| {
                            if ui.selectable_label(s.room_id.is_empty(), tr("All Hue Color Lights")).clicked() {
                                send(json!({"cmd": "synth_config", "room_id": ""}));
                            }
                            for r in snap.rooms.iter().filter(|r| r.provider.is_empty()) {
                                if ui.selectable_label(s.room_id == r.id, &r.name).clicked() {
                                    send(json!({"cmd": "synth_config", "room_id": r.id}));
                                }
                            }
                        });
                });
            });
    });
}
