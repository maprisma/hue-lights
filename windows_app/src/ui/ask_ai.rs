use egui::{Color32, Frame, Margin, RichText, Rounding, Stroke, Ui};
use serde_json::{json, Value};

use crate::i18n::tr;
use crate::model::{Config, Snapshot};
use crate::ui::theme::SkinPalette;

#[derive(Default)]
pub struct AskAiState {
    pub prompt: String,
}

const QUICK_PROMPTS: [&str; 4] = [
    "Turn living room cozy warm 45%",
    "All off",
    "Focus lights on",
    "Status summary",
];

pub fn render_ask_ai_bar(
    ui: &mut Ui,
    pal: &SkinPalette,
    snap: &Snapshot,
    config: &Config,
    state: &mut AskAiState,
    send: &dyn Fn(Value),
) {
    Frame::none()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0, pal.accent.linear_multiply(0.6)))
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::same(10.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Ask AI").strong().color(pal.accent));
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut state.prompt)
                        .desired_width((ui.available_width() - 120.0).max(160.0))
                        .hint_text(tr("e.g. Set studio desk warm 60% or turn bedroom off")),
                );
                let submit = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (ui.button(tr("Send")).clicked() || submit) && !state.prompt.trim().is_empty() {
                    send(json!({
                        "cmd": "ai_ask",
                        "prompt": state.prompt.trim(),
                        "ollama_url": config.ollama_url,
                        "ollama_model": config.ollama_model,
                    }));
                }
                if ui.small_button(tr("Clear")).clicked() {
                    state.prompt.clear();
                    send(json!({"cmd": "ai_clear"}));
                }
            });

            ui.horizontal_wrapped(|ui| {
                for chip in QUICK_PROMPTS {
                    if ui
                        .add(
                            egui::Button::new(RichText::new(chip).size(11.0).color(pal.text_dim))
                                .fill(pal.card)
                                .rounding(Rounding::same(10.0)),
                        )
                        .clicked()
                    {
                        state.prompt = (*chip).to_string();
                        send(json!({
                            "cmd": "ai_ask",
                            "prompt": *chip,
                            "ollama_url": config.ollama_url,
                            "ollama_model": config.ollama_model,
                        }));
                    }
                }
            });

            if snap.ai.running {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(tr("Thinking locally...")).color(pal.text_dim));
                });
            } else if !snap.ai.error.is_empty() {
                ui.label(RichText::new(&snap.ai.error).color(pal.err).size(12.0));
            } else if !snap.ai.last_reply.is_empty() {
                ui.label(RichText::new(&snap.ai.last_reply).color(Color32::from_rgb(220, 232, 248)).size(12.5));
                if !snap.ai.last_actions.is_empty() {
                    ui.label(
                        RichText::new(format!("Actions: {}", snap.ai.last_actions.join(" · ")))
                            .size(11.0)
                            .color(pal.ok),
                    );
                }
            }
        });
}
