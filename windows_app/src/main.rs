#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod demo;
mod helper;
mod i18n;
mod model;
mod runtime;
mod tray;
mod tray_autostart;
#[cfg(windows)]
mod tray_theme;
mod ui;

use std::sync::{Arc, Mutex};

use egui::IconData;

use crate::helper::spawn_helper;
use crate::i18n::set_language;
use crate::model::{Config, MainTab, Snapshot};
use crate::runtime::RuntimePaths;
use crate::tray::{render_bulb_rgba, TrayVisualState};
use crate::ui::LightsApp;

fn parse_tab_arg(args: &[String]) -> MainTab {
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--tab" && i + 1 < args.len() {
            return match args[i + 1].to_ascii_lowercase().as_str() {
                "map" | "floorplan" => MainTab::Map,
                "schedules" => MainTab::Schedules,
                "rules" => MainTab::Rules,
                "synth" => MainTab::Synth,
                _ => MainTab::Lights,
            };
        }
        i += 1;
    }
    MainTab::Lights
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();

    // Headless stdio JSON-RPC MCP server mode (`Maprisma-Lights.exe --mcp`).
    if args.iter().any(|a| a == "--mcp") {
        let code = match RuntimePaths::discover() {
            Ok(paths) => paths.run_mcp(),
            Err(err) => {
                eprintln!("maprisma-lights --mcp failed: {err}");
                1
            }
        };
        std::process::exit(code);
    }

    #[cfg(windows)]
    tray_theme::follow_windows();

    let start_in_tray = args.iter().any(|a| a == "--tray");
    let demo_mode = args.iter().any(|a| a == "--demo");
    let has_tab_flag = args.iter().any(|a| a == "--tab");
    let initial_tab = parse_tab_arg(&args);
    let tab_idx = if has_tab_flag {
        Some(match initial_tab {
            MainTab::Lights => 0,
            MainTab::Map => 1,
            MainTab::Schedules => 2,
            MainTab::Rules => 3,
            MainTab::Synth => 4,
        })
    } else {
        None
    };

    if !demo_mode && tray_autostart::activate_existing_instance("hue-lights", start_in_tray, tab_idx) {
        return Ok(());
    }

    let config = Config::load();
    set_language(&config.language);

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Maprisma Lights")
            .with_inner_size([config.window_w, config.window_h])
            .with_min_inner_size([680.0, 500.0])
            .with_visible(!start_in_tray)
            .with_icon(Arc::new(IconData {
                rgba: render_bulb_rgba(TrayVisualState::Lit),
                width: 32,
                height: 32,
            })),
        ..Default::default()
    };

    let shared = Arc::new(Mutex::new(Snapshot::default()));
    let runtime_error = Arc::new(Mutex::new(None));
    let shared_for_app = Arc::clone(&shared);
    let err_for_app = Arc::clone(&runtime_error);

    eframe::run_native(
        "Maprisma Lights",
        options,
        Box::new(move |cc| {
            let ctx = cc.egui_ctx.clone();
            let helper = if demo_mode {
                None
            } else {
                Some(spawn_helper(
                    shared,
                    runtime_error,
                    Box::new(move || ctx.request_repaint()),
                    !start_in_tray,
                ))
            };
            Ok(Box::new(LightsApp::new(
                cc,
                config,
                shared_for_app,
                err_for_app,
                helper,
                start_in_tray,
                demo_mode,
                initial_tab,
            )))
        }),
    )
}
