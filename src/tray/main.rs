mod model;
use maprisma_hue_lights::{ICON, TITLE, WINDOW_BUS, icon_for, script_path, summary};
use maprisma_kit_tray::{Event, Kind, Look, MenuItem, watch::FileStamp, window::AppWindow};
use model::Action;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::mpsc;
use zbus::Connection;

const BUS_NAME: &str = "io.github.ubruckhaus.CosmicMaprismaHueLights.Tray";
const WINDOW_INTERFACE: &str = "io.github.ubruckhaus.HueLights.Window";

/// The app's menu (with its actions) as the shared tray shows it.
fn menu_of(item: &model::Item) -> MenuItem {
    MenuItem::item(item.id, item.label.clone())
        .enabled(item.enabled)
        .kind(if item.separator { Kind::Separator } else { Kind::Normal })
        .children(item.children.iter().map(menu_of).collect())
}

fn look(stats: &serde_json::Value, menu: &model::Item) -> Look {
    Look {
        id: "maprisma-hue-lights".into(),
        title: TITLE.into(),
        icon_name: icon_for(stats).into(),
        attention_icon_name: ICON.into(),
        tooltip_icon: ICON.into(),
        tooltip_title: TITLE.into(),
        tooltip_body: summary(stats),
        menu: menu_of(menu),
        ..Default::default()
    }
}

/// What a tray event does: left click toggles the window, middle click opens it, the menu
/// runs the entry of the menu shown now.
fn action_of(event: Event, menu: &model::Item) -> Option<Action> {
    match event {
        Event::Activate { .. } => Some(Action::Activate),
        Event::SecondaryActivate { .. } => Some(Action::Open),
        Event::Menu(id) => menu.activate(id),
        _ => None, // scroll, menu opened/closed: nothing (as before)
    }
}

/// "Open": an open window gets its own `Show` (at most 2 s, a hanging window must not stop
/// the tray), then the compositor brings that same window forward (`Show` alone can't raise a
/// Wayland window); no window: it is started.
async fn open(window: &AppWindow, connection: &Connection) {
    let Some(owner) = window.owner(connection).await else {
        window.open(connection).await;
        return;
    };
    if let Ok(proxy) = zbus::Proxy::new(connection, owner.as_str(), "/Window", WINDOW_INTERFACE).await {
        let _ = tokio::time::timeout(SHOW_LIMIT, proxy.call::<_, _, ()>("Show", &())).await;
    }
    window.raise(connection, owner.as_str()).await;
}
const SHOW_LIMIT: Duration = Duration::from_secs(2);

/// The interface settings file the window writes (same place as i18n's).
fn config_path() -> std::path::PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"))
        .join("maprisma-hue-lights/config.json")
}
async fn monitor(tx: mpsc::UnboundedSender<serde_json::Value>) {
    loop {
        if let Some(script) = script_path() {
            if let Ok(mut child) = tokio::process::Command::new("python3")
                .arg("-I")
                .arg(script)
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null())
                .kill_on_drop(true)
                .spawn()
            {
                let _stdin = child.stdin.take(); // Keep open; default helper polling is 20 seconds.
                let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    if let Ok(stats) = serde_json::from_str::<serde_json::Value>(&line) {
                        if tx.send(stats).is_err() {
                            return;
                        }
                    }
                }
                let _ = child.kill().await;
            }
        }
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
}
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut stats = serde_json::Value::Null;
    let mut menu = model::menu();
    // One tray per session: a second one ends here.
    let Some((tray, mut events)) = maprisma_kit_tray::start(BUS_NAME, look(&stats, &menu)).await? else {
        return Ok(());
    };
    let window = AppWindow::sibling(WINDOW_BUS, "/Window", WINDOW_INTERFACE, "maprisma-hue-lights", &["--window"]);
    let (stats_tx, mut stats_rx) = mpsc::unbounded_channel();
    let monitor_task = tokio::spawn(monitor(stats_tx));
    let mut language = maprisma_hue_lights::i18n::setting();
    // config.json is read again only after it changed (a stat per second). i18n caches it, so
    // a language chosen in the window's Settings needs this reload to reach the tray.
    let mut config = FileStamp::new(config_path());
    let mut refresh = tokio::time::interval(Duration::from_secs(1));
    refresh.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            Some(new) = stats_rx.recv() => {
                stats = new;
                let (tooltip, icon) = (summary(&stats), icon_for(&stats));
                let _ = tray.update(|l| {
                    l.tooltip_body = tooltip;
                    l.icon_name = icon.into();
                })
                .await;
            }
            _ = refresh.tick() => {
                if !config.changed() {
                    continue;
                }
                maprisma_hue_lights::i18n::reload_prefs();
                let current = maprisma_hue_lights::i18n::setting();
                if current != language {
                    language = current;
                    menu = model::menu();
                    let _ = tray.update(|l| *l = look(&stats, &menu)).await;
                }
            }
            Some(event) = events.recv() => match action_of(event, &menu) {
                Some(Action::Quit) => {
                    monitor_task.abort();
                    return Ok(());
                }
                Some(Action::Language(i)) => {
                    if let Some((code, _)) = maprisma_hue_lights::i18n::choices().get(i) {
                        if maprisma_hue_lights::i18n::save(code).is_ok() {
                            language = code.clone();
                            config.changed(); // our own write: already applied
                            menu = model::menu();
                        } else {
                            menu = model::menu_error();
                        }
                        let _ = tray.update(|l| *l = look(&stats, &menu)).await;
                    }
                }
                Some(Action::Open) => open(&window, tray.connection()).await,
                Some(Action::Activate) => window.toggle(tray.connection()).await,
                None => {}
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_shared_menu_mirrors_the_apps() {
        let ours = model::menu();
        let shown = menu_of(&ours);
        assert_eq!(shown.children.len(), ours.children.len());
        for id in [1, 2, 3, 10] {
            assert_eq!(shown.find(id).unwrap().label, ours.find(id).unwrap().label);
        }
        assert_eq!(shown.find(3).unwrap().children.len(), ours.find(3).unwrap().children.len());
        // Clicks map back to the app's actions.
        assert_eq!(action_of(Event::Menu(1), &ours), Some(Action::Open));
        assert_eq!(action_of(Event::Menu(2), &ours), Some(Action::Quit));
        assert_eq!(action_of(Event::Menu(10), &ours), Some(Action::Language(0)));
        assert_eq!(action_of(Event::Menu(99), &ours), None);
        assert_eq!(action_of(Event::Activate { x: 0, y: 0 }, &ours), Some(Action::Activate));
        assert_eq!(action_of(Event::SecondaryActivate { x: 0, y: 0 }, &ours), Some(Action::Open));
        assert_eq!(action_of(Event::Scroll { delta: 1, orientation: "vertical".into() }, &ours), None);
        assert_eq!(action_of(Event::MenuOpened(0), &ours), None);
        assert_eq!(action_of(Event::MenuClosed(0), &ours), None);
        assert_eq!(action_of(Event::Menu(3), &ours), None);
        for id in [1, 2, 3, 10] {
            assert!(shown.find(id).unwrap().enabled);
        }
        // The error line after a failed save is shown but does nothing.
        let error = model::menu_error();
        let shown = menu_of(&error);
        assert!(!shown.find(30).unwrap().enabled);
        assert_eq!(action_of(Event::Menu(30), &error), None);
    }
    #[test]
    fn the_look_starts_as_before() {
        let null = serde_json::Value::Null;
        let l = look(&null, &model::menu());
        assert_eq!(
            (l.id.as_str(), l.title.as_str(), l.icon_name.as_str(), l.attention_icon_name.as_str(), l.tooltip_icon.as_str(), l.tooltip_title.as_str()),
            ("maprisma-hue-lights", TITLE, icon_for(&null), ICON, ICON, TITLE)
        );
        assert_eq!(l.tooltip_body, summary(&null));
        assert_eq!(l.status, maprisma_kit_tray::Status::Active);
    }
}
