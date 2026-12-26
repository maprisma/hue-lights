#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    ToggleWindow,
    AllOn,
    AllOff,
    Refresh,
    OpenSettings,
    Quit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayVisualState {
    Off,
    Lit,
    Pairing,
    Error,
}

pub fn render_bulb_rgba(state: TrayVisualState) -> Vec<u8> {
    const S: usize = 32;
    let mut px = vec![0u8; S * S * 4];
    let (r, g, b, a): (u8, u8, u8, u8) = match state {
        TrayVisualState::Off => (142, 148, 162, 230),
        TrayVisualState::Lit => (248, 198, 76, 255),
        TrayVisualState::Pairing => (92, 178, 246, 255),
        TrayVisualState::Error => (235, 86, 78, 255),
    };
    let set = |px: &mut [u8], x: usize, y: usize, col: (u8, u8, u8, u8)| {
        if x < S && y < S {
            let i = (y * S + x) * 4;
            px[i] = col.0;
            px[i + 1] = col.1;
            px[i + 2] = col.2;
            px[i + 3] = col.3;
        }
    };
    // Circular dark badge + subtle accent halo
    for y in 1..31 {
        for x in 1..31 {
            let dx = x as f32 - 15.5;
            let dy = y as f32 - 15.5;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist <= 14.0 && dist >= 12.0 {
                set(&mut px, x, y, (r, g, b, a));
            } else if dist < 12.0 {
                set(&mut px, x, y, (20, 22, 30, 244));
            }
        }
    }
    // Glowing bulb globe
    for y in 6..21 {
        for x in 9..23 {
            let dx = x as f32 - 15.5;
            let dy = y as f32 - 13.0;
            let d = (dx * dx + dy * dy).sqrt();
            if d <= 5.8 {
                if state == TrayVisualState::Lit && d < 3.0 {
                    set(&mut px, x, y, (255, 244, 185, 255));
                } else {
                    set(&mut px, x, y, (r, g, b, 255));
                }
            }
        }
    }
    // Stem + socket lines
    for y in 18..22 {
        for x in 13..19 {
            set(&mut px, x, y, (r, g, b, 255));
        }
    }
    for x in 13..19 {
        set(&mut px, x, 23, (175, 182, 196, 255));
        set(&mut px, x, 25, (145, 152, 166, 255));
    }
    px
}

#[cfg(not(windows))]
pub struct AppTray;

#[cfg(not(windows))]
impl AppTray {
    pub fn new() -> Option<Self> {
        None
    }
    pub fn update(&mut self, _state: TrayVisualState, _tooltip: &str) {}
    pub fn refresh_labels(&mut self) {}
    pub fn poll_actions(&self) -> Vec<TrayAction> {
        Vec::new()
    }
}

#[cfg(windows)]
mod imp {
    use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

    use crate::i18n::tr;

    use super::{render_bulb_rgba, TrayAction, TrayVisualState};

    pub struct AppTray {
        tray: TrayIcon,
        item_open: MenuItem,
        item_all_on: MenuItem,
        item_all_off: MenuItem,
        item_refresh: MenuItem,
        item_settings: MenuItem,
        item_quit: MenuItem,
        id_open: MenuId,
        id_all_on: MenuId,
        id_all_off: MenuId,
        id_refresh: MenuId,
        id_settings: MenuId,
        id_quit: MenuId,
        last_state: Option<TrayVisualState>,
        last_tooltip: String,
    }

    impl AppTray {
        pub fn new() -> Option<Self> {
            let icon = Icon::from_rgba(render_bulb_rgba(TrayVisualState::Off), 32, 32).ok()?;
            let menu = Menu::new();
            let item_open = MenuItem::new(tr("Open"), true, None);
            let item_all_on = MenuItem::new(tr("All On"), true, None);
            let item_all_off = MenuItem::new(tr("All Off"), true, None);
            let item_refresh = MenuItem::new(tr("Refresh"), true, None);
            let item_settings = MenuItem::new(tr("Settings"), true, None);
            let item_quit = MenuItem::new(tr("Quit"), true, None);

            let id_open = item_open.id().clone();
            let id_all_on = item_all_on.id().clone();
            let id_all_off = item_all_off.id().clone();
            let id_refresh = item_refresh.id().clone();
            let id_settings = item_settings.id().clone();
            let id_quit = item_quit.id().clone();

            let _ = menu.append(&item_open);
            let _ = menu.append(&PredefinedMenuItem::separator());
            let _ = menu.append(&item_all_on);
            let _ = menu.append(&item_all_off);
            let _ = menu.append(&PredefinedMenuItem::separator());
            let _ = menu.append(&item_refresh);
            let _ = menu.append(&item_settings);
            let _ = menu.append(&PredefinedMenuItem::separator());
            let _ = menu.append(&item_quit);

            let tray = TrayIconBuilder::new()
                .with_menu(Box::new(menu))
                .with_menu_on_left_click(false)
                .with_tooltip("Maprisma Lights")
                .with_icon(icon)
                .build()
                .ok()?;

            Some(Self {
                tray,
                item_open,
                item_all_on,
                item_all_off,
                item_refresh,
                item_settings,
                item_quit,
                id_open,
                id_all_on,
                id_all_off,
                id_refresh,
                id_settings,
                id_quit,
                last_state: Some(TrayVisualState::Off),
                last_tooltip: "Maprisma Lights".to_string(),
            })
        }

        pub fn refresh_labels(&mut self) {
            self.item_open.set_text(tr("Open"));
            self.item_all_on.set_text(tr("All On"));
            self.item_all_off.set_text(tr("All Off"));
            self.item_refresh.set_text(tr("Refresh"));
            self.item_settings.set_text(tr("Settings"));
            self.item_quit.set_text(tr("Quit"));
        }

        pub fn update(&mut self, state: TrayVisualState, tooltip: &str) {
            if self.last_state != Some(state) {
                if let Ok(icon) = Icon::from_rgba(render_bulb_rgba(state), 32, 32) {
                    let _ = self.tray.set_icon(Some(icon));
                }
                self.last_state = Some(state);
            }
            if self.last_tooltip != tooltip {
                let _ = self.tray.set_tooltip(Some(tooltip));
                self.last_tooltip = tooltip.to_string();
            }
        }

        pub fn poll_actions(&self) -> Vec<TrayAction> {
            let mut out = Vec::new();
            while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = ev
                {
                    out.push(TrayAction::ToggleWindow);
                }
            }
            while let Ok(ev) = MenuEvent::receiver().try_recv() {
                if ev.id == self.id_open {
                    out.push(TrayAction::ToggleWindow);
                } else if ev.id == self.id_all_on {
                    out.push(TrayAction::AllOn);
                } else if ev.id == self.id_all_off {
                    out.push(TrayAction::AllOff);
                } else if ev.id == self.id_refresh {
                    out.push(TrayAction::Refresh);
                } else if ev.id == self.id_settings {
                    out.push(TrayAction::OpenSettings);
                } else if ev.id == self.id_quit {
                    out.push(TrayAction::Quit);
                }
            }
            out
        }
    }
}

#[cfg(windows)]
pub use imp::AppTray;
