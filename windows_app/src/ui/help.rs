use egui::{Frame, Margin, RichText, Rounding, Stroke, Ui};

use crate::i18n::tr;
use crate::model::APP_VERSION;
use crate::ui::theme::SkinPalette;

pub fn render_help_panel(ui: &mut Ui, pal: &SkinPalette, close_help: &mut bool) {
    egui::ScrollArea::vertical().id_salt("help_scroll").show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.heading(RichText::new(tr("Maprisma Lights — Quick Guide")).color(pal.text_pri));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(tr("Back")).clicked() {
                    *close_help = true;
                }
            });
        });
        ui.label(
            RichText::new(format!("Windows Desktop v{APP_VERSION} · Local-First Smart Lighting"))
                .color(pal.text_dim)
                .size(11.5),
        );
        ui.add_space(8.0);

        let cards = [
            (
                "Lights & Multi-Brand Local Control",
                "Control Philips Hue Bridges (local pinned HTTPS + CLIP v2 SSE) side-by-side with Home Assistant, WLED, WiZ, LIFX, Govee LAN, Nanoleaf, Shelly, and IKEA DIRIGERA. Expand any room or light for Kelvin warmth, color swatches, native effects, and custom Light Themes.",
            ),
            (
                "Floorplan Studio v2 (Map / Plan / Rules)",
                "Design multi-floor layouts with polygon rooms, furniture stamps, Day/Dusk/Night ambient lighting simulation, custom PNG/JPG/WEBP floorplan blueprints, virtual Planned Fixtures with live Lux estimates, and visual automation wires.",
            ),
            (
                "Bridge & Local Schedules + Linked Rules",
                "Schedule rooms, lights, scenes, or themes either directly on your Hue Bridge (runs 24/7 even when your PC is off) or locally across all lighting brands. Link lights and motion/contact sensors with cycle-safe Follow, Exclusive, and Companion rules.",
            ),
            (
                "WASAPI Audio-Reactive Light Synthesizer",
                "Stream real-time system loopback audio or microphone capture through maprisma-lights-capture.exe (or use Demo Beat) with live 3-band Bass/Mids/Treble beat detection driving your color lights.",
            ),
            (
                "Local MCP Server (--mcp) & Optional Ask AI",
                "Connect external coding agents directly via `Maprisma-Lights.exe --mcp` over stdio JSON-RPC. Enable Ask AI in Settings for offline English/German natural-language lighting commands and optional loopback Ollama.",
            ),
            (
                "Permanent Windows System Tray & Autostart",
                "Configure Permanent tray icon and Autostart as tray icon (--tray) in Settings so schedules, rules, and instant tray toggles run quietly from Windows sign-in.",
            ),
        ];

        for (title, body) in cards {
            Frame::none()
                .fill(pal.card)
                .stroke(Stroke::new(1.0, pal.border))
                .rounding(Rounding::same(8.0))
                .inner_margin(Margin::same(12.0))
                .show(ui, |ui| {
                    ui.label(RichText::new(tr(title)).strong().color(pal.accent));
                    ui.add_space(4.0);
                    ui.label(RichText::new(tr(body)).color(pal.text_pri));
                });
            ui.add_space(6.0);
        }
    });
}
