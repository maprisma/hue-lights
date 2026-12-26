#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    OpenWindow,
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
    pub fn register_window(
        _hwnd: isize,
        _ctx: egui::Context,
        _quit_flag: std::sync::Arc<std::sync::atomic::AtomicBool>,
        _bg_dispatch: std::sync::Arc<dyn Fn(TrayAction) + Send + Sync>,
        _confirm_all_on: bool,
    ) {
    }
    pub fn set_confirm_all_on(_confirm: bool) {}
    pub fn update(&mut self, _state: TrayVisualState, _tooltip: &str) {}
    pub fn refresh_labels(&mut self) {}
    pub fn poll_actions(&self) -> Vec<TrayAction> {
        Vec::new()
    }
}

#[cfg(windows)]
mod imp {
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, OnceLock};

    use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

    use crate::i18n::tr;
    use crate::tray_autostart::{hwnd_is_hidden, post_hwnd_close, wake_hwnd_quit, wake_hwnd_show};

    use super::{render_bulb_rgba, TrayAction, TrayVisualState};

    #[derive(Clone)]
    struct TrayMenuIds {
        id_open: MenuId,
        id_all_on: MenuId,
        id_all_off: MenuId,
        id_refresh: MenuId,
        id_settings: MenuId,
        id_quit: MenuId,
    }

    #[derive(Default)]
    struct TrayRouter {
        hwnd: isize,
        ctx: Option<egui::Context>,
        ids: Option<TrayMenuIds>,
        queue: VecDeque<TrayAction>,
        quit_flag: Option<Arc<AtomicBool>>,
        bg_dispatch: Option<Arc<dyn Fn(TrayAction) + Send + Sync>>,
        confirm_all_on: bool,
        suppress_next_up: bool,
    }

    static ROUTER: OnceLock<Mutex<TrayRouter>> = OnceLock::new();
    static HANDLERS_INSTALLED: OnceLock<()> = OnceLock::new();

    fn router() -> &'static Mutex<TrayRouter> {
        ROUTER.get_or_init(|| Mutex::new(TrayRouter::default()))
    }

    fn ensure_handlers_installed() {
        HANDLERS_INSTALLED.get_or_init(|| {
            TrayIconEvent::set_event_handler(Some(|ev: TrayIconEvent| {
                let is_down = matches!(
                    ev,
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Down,
                        ..
                    }
                );
                let is_dbl = matches!(ev, TrayIconEvent::DoubleClick { button: MouseButton::Left, .. });
                let is_up = matches!(
                    ev,
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    }
                );
                if !is_down && !is_up && !is_dbl {
                    return;
                }
                let (hwnd, ctx) = {
                    let Ok(mut r) = router().lock() else {
                        return;
                    };
                    if r.ids.is_none() {
                        return;
                    }
                    if is_down {
                        r.suppress_next_up = false;
                        return;
                    }
                    let hidden = hwnd_is_hidden(r.hwnd);
                    if is_dbl {
                        r.suppress_next_up = true;
                        r.queue.retain(|a| !matches!(a, TrayAction::ToggleWindow));
                        r.queue.push_back(TrayAction::OpenWindow);
                        (r.hwnd, r.ctx.clone())
                    } else if r.suppress_next_up {
                        r.suppress_next_up = false;
                        return;
                    } else if hidden {
                        r.queue.push_back(TrayAction::OpenWindow);
                        (r.hwnd, r.ctx.clone())
                    } else {
                        r.queue.push_back(TrayAction::ToggleWindow);
                        (0, r.ctx.clone())
                    }
                };
                if hwnd != 0 {
                    wake_hwnd_show(hwnd);
                }
                if let Some(c) = ctx {
                    c.request_repaint();
                }
            }));

            MenuEvent::set_event_handler(Some(|ev: MenuEvent| {
                let (wake_hwnd, close_hwnd, bg, action, ctx) = {
                    let Ok(mut r) = router().lock() else {
                        return;
                    };
                    let Some(ref ids) = r.ids else {
                        return;
                    };
                    let act = if ev.id == ids.id_open {
                        TrayAction::OpenWindow
                    } else if ev.id == ids.id_all_on {
                        TrayAction::AllOn
                    } else if ev.id == ids.id_all_off {
                        TrayAction::AllOff
                    } else if ev.id == ids.id_refresh {
                        TrayAction::Refresh
                    } else if ev.id == ids.id_settings {
                        TrayAction::OpenSettings
                    } else if ev.id == ids.id_quit {
                        TrayAction::Quit
                    } else {
                        return;
                    };
                    let hidden = hwnd_is_hidden(r.hwnd);
                    match act {
                        TrayAction::OpenWindow | TrayAction::OpenSettings => {
                            r.suppress_next_up = false;
                            r.queue.push_back(act);
                            (r.hwnd, 0, None, act, r.ctx.clone())
                        }
                        TrayAction::AllOn if r.confirm_all_on => {
                            r.suppress_next_up = false;
                            r.queue.push_back(act);
                            (r.hwnd, 0, None, act, r.ctx.clone())
                        }
                        TrayAction::AllOn | TrayAction::AllOff | TrayAction::Refresh => {
                            if hidden {
                                (0, 0, r.bg_dispatch.clone(), act, None)
                            } else {
                                r.queue.push_back(act);
                                (0, 0, None, act, r.ctx.clone())
                            }
                        }
                        TrayAction::Quit => {
                            if let Some(ref flag) = r.quit_flag {
                                flag.store(true, Ordering::SeqCst);
                            }
                            r.queue.push_back(act);
                            (0, r.hwnd, None, act, r.ctx.clone())
                        }
                        TrayAction::ToggleWindow => (0, 0, None, act, r.ctx.clone()),
                    }
                };
                if let Some(cb) = bg {
                    cb(action);
                }
                if wake_hwnd != 0 {
                    wake_hwnd_show(wake_hwnd);
                }
                if close_hwnd != 0 {
                    if hwnd_is_hidden(close_hwnd) {
                        wake_hwnd_quit(close_hwnd);
                    }
                    post_hwnd_close(close_hwnd);
                }
                if let Some(c) = ctx {
                    c.request_repaint();
                }
            }));
        });
    }

    pub struct AppTray {
        tray: TrayIcon,
        item_open: MenuItem,
        item_all_on: MenuItem,
        item_all_off: MenuItem,
        item_refresh: MenuItem,
        item_settings: MenuItem,
        item_quit: MenuItem,
        last_state: Option<TrayVisualState>,
        last_tooltip: String,
    }

    impl Drop for AppTray {
        fn drop(&mut self) {
            if let Ok(mut r) = router().lock() {
                r.ids = None;
                r.queue.clear();
            }
        }
    }

    impl AppTray {
        pub fn register_window(
            hwnd: isize,
            ctx: egui::Context,
            quit_flag: Arc<AtomicBool>,
            bg_dispatch: Arc<dyn Fn(TrayAction) + Send + Sync>,
            confirm_all_on: bool,
        ) {
            ensure_handlers_installed();
            if let Ok(mut r) = router().lock() {
                r.hwnd = hwnd;
                r.ctx = Some(ctx);
                r.quit_flag = Some(quit_flag);
                r.bg_dispatch = Some(bg_dispatch);
                r.confirm_all_on = confirm_all_on;
            }
        }

        pub fn set_confirm_all_on(confirm: bool) {
            if let Ok(mut r) = router().lock() {
                r.confirm_all_on = confirm;
            }
        }

        pub fn new() -> Option<Self> {
            ensure_handlers_installed();
            let icon = Icon::from_rgba(render_bulb_rgba(TrayVisualState::Off), 32, 32).ok()?;
            let menu = Menu::new();
            let item_open = MenuItem::new(tr("Open"), true, None);
            let item_all_on = MenuItem::new(tr("All On"), true, None);
            let item_all_off = MenuItem::new(tr("All Off"), true, None);
            let item_refresh = MenuItem::new(tr("Refresh"), true, None);
            let item_settings = MenuItem::new(tr("Settings"), true, None);
            let item_quit = MenuItem::new(tr("Quit"), true, None);

            let ids = TrayMenuIds {
                id_open: item_open.id().clone(),
                id_all_on: item_all_on.id().clone(),
                id_all_off: item_all_off.id().clone(),
                id_refresh: item_refresh.id().clone(),
                id_settings: item_settings.id().clone(),
                id_quit: item_quit.id().clone(),
            };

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

            if let Ok(mut r) = router().lock() {
                r.ids = Some(ids);
            }

            Some(Self {
                tray,
                item_open,
                item_all_on,
                item_all_off,
                item_refresh,
                item_settings,
                item_quit,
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
            let Ok(mut r) = router().lock() else {
                return Vec::new();
            };
            r.queue.drain(..).collect()
        }
    }
}

#[cfg(windows)]
pub use imp::AppTray;
