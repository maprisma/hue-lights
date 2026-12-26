use std::collections::{BTreeMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use egui::Color32;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

pub const DAYS_ORDER: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
pub const FONT_SCALES: [&str; 3] = ["small", "normal", "large"];

pub const SYNTH_SOURCES: [&str; 3] = ["system", "mic", "demo"];
pub const SYNTH_MODES: [&str; 4] = ["club", "chill", "ambient", "strobe"];
pub const SYNTH_PALETTES: [&str; 6] = ["neon", "sunset", "ocean", "aurora", "fire", "pastel"];

pub const FLOORPLAN_TEMPLATES: [(&str, &str); 7] = [
    ("auto_bridge", "From Rooms"),
    ("studio_loft", "Studio Loft"),
    ("one_bed_apt", "1-Bed Apt"),
    ("three_room_apt", "3-Room Apt"),
    ("family_house", "Family House"),
    ("desk_studio", "Desk Studio"),
    ("bungalow_l_shape", "L-Shaped Bungalow"),
];

pub const STAMP_KINDS: [(&str, &str); 9] = [
    ("door", "Door"),
    ("window", "Window"),
    ("sofa", "Sofa"),
    ("tv", "TV"),
    ("desk", "Desk"),
    ("bed", "Bed"),
    ("dining", "Dining"),
    ("kitchen", "Kitchen"),
    ("stairs", "Stairs"),
];

pub const LAMP_ICONS: [&str; 12] = [
    "bulb", "spot", "strip", "floor", "table", "pendant",
    "ceiling", "wall", "bar", "desk", "outdoor", "candle",
];

pub const HUE_EFFECTS: [(&str, &str); 10] = [
    ("no_effect", "None"),
    ("candle", "Candle"),
    ("fire", "Fire"),
    ("sparkle", "Sparkle"),
    ("prism", "Prism"),
    ("glisten", "Glisten"),
    ("opal", "Opal"),
    ("underwater", "Underwater"),
    ("cosmos", "Cosmos"),
    ("enchant", "Enchant"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum MainTab {
    #[default]
    Lights,
    Map,
    Schedules,
    Rules,
    Synth,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum RoomFilter {
    #[default]
    All,
    On,
    Rooms,
    Zones,
    Favorites,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum MapSubMode {
    #[default]
    Map,
    Plan,
    Rules,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum AmbientTime {
    #[default]
    Day,
    Dusk,
    Night,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Favorite {
    pub kind: String,
    pub id: String,
}

fn default_true() -> bool {
    true
}

fn default_ollama_url() -> String {
    "http://127.0.0.1:11434".to_string()
}

fn default_width() -> f32 {
    980.0
}

fn default_height() -> f32 {
    700.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub language: String,
    pub skin: String,
    #[serde(default = "default_true")]
    pub permanent_tray: bool,
    pub confirm_all_on: bool,
    pub show_count: bool,
    pub font_scale: String,
    pub ask_ai: bool,
    #[serde(default = "default_ollama_url")]
    pub ollama_url: String,
    pub ollama_model: String,
    pub favorites: Vec<Favorite>,
    pub exclude_all_on: HashSet<String>,
    #[serde(default = "default_width")]
    pub window_w: f32,
    #[serde(default = "default_height")]
    pub window_h: f32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            language: "auto".to_string(),
            skin: "native".to_string(),
            permanent_tray: true,
            confirm_all_on: false,
            show_count: true,
            font_scale: "normal".to_string(),
            ask_ai: false,
            ollama_url: default_ollama_url(),
            ollama_model: String::new(),
            favorites: Vec::new(),
            exclude_all_on: HashSet::new(),
            window_w: default_width(),
            window_h: default_height(),
        }
    }
}

static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

impl Config {
    pub fn path() -> Option<PathBuf> {
        let base = if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
            let p = PathBuf::from(xdg);
            if p.is_absolute() {
                Some(p)
            } else {
                None
            }
        } else {
            None
        }
        .or_else(dirs::config_local_dir)
        .or_else(dirs::config_dir)?;
        Some(base.join("maprisma-hue-lights").join("config.json"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::path() else {
            return Self::default();
        };
        let Ok(meta) = fs::symlink_metadata(&path) else {
            return Self::default();
        };
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Self::default();
        }
        let Ok(raw) = fs::read_to_string(&path) else {
            return Self::default();
        };
        serde_json::from_str::<Self>(&raw).unwrap_or_default().sanitized()
    }

    pub fn save(&self) -> Result<(), String> {
        let Some(path) = Self::path() else {
            return Err("config directory unavailable".to_string());
        };
        let Some(parent) = path.parent() else {
            return Err("invalid config directory".to_string());
        };
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        if let Ok(pm) = fs::symlink_metadata(parent) {
            if pm.file_type().is_symlink() || !pm.is_dir() {
                return Err("refusing unsafe symlinked config directory".to_string());
            }
        }
        let payload = serde_json::to_string_pretty(&self.clone().sanitized())
            .map_err(|e| e.to_string())?;
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp = parent.join(format!(".config.{}.{}.{}.tmp", std::process::id(), nanos, seq));
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(|e| e.to_string())?;
        let write_res = f
            .write_all(payload.as_bytes())
            .and_then(|_| f.sync_all());
        drop(f);
        if let Err(e) = write_res {
            let _ = fs::remove_file(&tmp);
            return Err(e.to_string());
        }
        if let Err(e) = fs::rename(&tmp, &path) {
            let _ = fs::remove_file(&tmp);
            return Err(e.to_string());
        }
        Ok(())
    }

    pub fn sanitized(mut self) -> Self {
        self.window_w = self.window_w.clamp(680.0, 2400.0);
        self.window_h = self.window_h.clamp(500.0, 1600.0);
        if !FONT_SCALES.contains(&self.font_scale.as_str()) {
            self.font_scale = "normal".to_string();
        }
        if !matches!(
            self.skin.as_str(),
            "native" | "synthwave" | "cozy" | "terminal" | "disco" | "zen"
        ) {
            self.skin = "native".to_string();
        }
        self
    }

    pub fn is_favorite(&self, kind: &str, id: &str) -> bool {
        self.favorites.iter().any(|f| f.kind == kind && f.id == id)
    }

    pub fn toggle_favorite(&mut self, kind: &str, id: &str) {
        if let Some(pos) = self.favorites.iter().position(|f| f.kind == kind && f.id == id) {
            self.favorites.remove(pos);
        } else {
            self.favorites.push(Favorite {
                kind: kind.to_string(),
                id: id.to_string(),
            });
        }
    }
}

// ---------------------------------------------------------------------------
// Snapshot deserialized from scripts/hue-lights.py JSON stdout

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Snapshot {
    pub phase: String,
    pub error: String,
    pub error_code: String,
    pub error_args: Vec<String>,
    pub bridge: BridgeInfo,
    pub hue_paired: bool,
    pub rooms: Vec<RoomInfo>,
    pub light_count: usize,
    pub on_count: usize,
    pub candidates: Vec<CandidateBridge>,
    pub discovering: bool,
    pub pair_ip: String,
    pub pair_remaining: u64,
    pub schedules: Vec<ScheduleInfo>,
    pub schedule_mode: String,
    pub themes: Vec<ThemeInfo>,
    pub rules: Vec<RuleInfo>,
    pub rules_paused: bool,
    pub rule_log: Vec<RuleLogEntry>,
    pub sensors: Vec<SensorInfo>,
    pub motion_areas: Vec<MotionAreaInfo>,
    pub entertainment_areas: Vec<Value>,
    pub floorplan: Option<FloorplanDoc>,
    pub synth: SynthState,
    pub ai: AiState,
    pub providers: Vec<ProviderInfo>,
    pub discovered_providers: Vec<DiscoveredProvider>,
    pub discovering_providers: bool,
    pub provider_action: ProviderActionState,
    pub providers_warning: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BridgeInfo {
    pub ip: String,
    pub name: String,
    pub model: String,
    pub model_id: String,
    pub is_pro: bool,
    pub motion_area_candidates: usize,
    pub motion_area_candidate_rooms: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CandidateBridge {
    pub ip: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RoomInfo {
    pub id: String,
    pub grouped_light: String,
    pub kind: String,
    pub name: String,
    pub archetype: String,
    pub on: bool,
    pub any_on: bool,
    pub on_count: usize,
    pub bri: f32,
    pub color: String,
    pub supports_color: bool,
    pub supports_ct: bool,
    pub provider: String,
    pub badge: String,
    pub lights: Vec<LightInfo>,
    pub scenes: Vec<SceneInfo>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LightInfo {
    pub id: String,
    pub device_id: String,
    pub name: String,
    pub on: bool,
    pub bri: f32,
    pub dimmable: bool,
    pub supports_color: bool,
    pub supports_ct: bool,
    pub color: String,
    pub mirek: Option<u32>,
    pub mirek_min: u32,
    pub mirek_max: u32,
    pub effect: String,
    pub available_effects: Vec<String>,
    pub provider: String,
    pub badge: String,
    pub motion_aware: bool,
    pub reachable: Option<bool>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SceneInfo {
    pub id: String,
    pub name: String,
    pub active: bool,
    pub group_id: String,
    pub palette: Vec<String>,
    pub provider: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeInfo {
    pub id: String,
    pub name: String,
    pub hex: String,
    pub mirek: Option<u32>,
    pub bri: f32,
    pub effect: String,
    pub built_in: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ScheduleInfo {
    pub id: String,
    pub name: String,
    pub source: String,
    pub enabled: bool,
    pub target_kind: String,
    pub target_id: String,
    pub target_name: String,
    pub trigger_kind: String,
    pub time: String,
    pub end_time: String,
    pub offset_min: i32,
    pub days: Vec<String>,
    pub action: String,
    pub bri: Option<f32>,
    pub scene_id: String,
    pub theme_id: String,
    pub fade_min: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RuleInfo {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub kind: String,
    pub trigger_kind: String,
    pub trigger_id: String,
    pub trigger_state: String,
    pub targets: Vec<RuleTarget>,
    pub mirror_off: bool,
    pub match_bri: bool,
    pub only_if_off: bool,
    pub time_start: String,
    pub time_end: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RuleTarget {
    pub kind: String,
    pub id: String,
    pub action: String,
    pub bri: Option<u32>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RuleLogEntry {
    pub ts: f64,
    pub rule_id: String,
    #[serde(alias = "rule")]
    pub rule_name: String,
    #[serde(alias = "text")]
    pub detail: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SensorInfo {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub room_id: String,
    pub enabled: bool,
    pub motion: bool,
    pub open: bool,
    pub contact_state: String,
    pub last_event: String,
    pub temperature: Option<f32>,
    pub lux: Option<f32>,
    pub battery: Option<u8>,
    pub provider: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MotionAreaInfo {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub motion: bool,
    pub sensitivity: u8,
    pub sensitivity_max: u8,
    pub convenience_id: String,
    pub room_ids: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SynthState {
    pub running: bool,
    pub source: String,
    pub mode: String,
    pub palette: String,
    pub room_id: String,
    pub sensitivity: f32,
    pub smoothness: f32,
    pub light_bands: BTreeMap<String, String>,
    pub bass: f32,
    pub mids: f32,
    pub treble: f32,
    pub beat: bool,
    pub error: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AiState {
    pub running: bool,
    pub last_prompt: String,
    pub last_reply: String,
    pub last_actions: Vec<String>,
    pub engine: String,
    pub error: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ProviderInfo {
    pub id: String,
    pub kind: String,
    pub badge: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub enabled: bool,
    pub connected: bool,
    pub use_https: bool,
    pub room_name: String,
    pub has_token: bool,
    pub cert_fingerprint: String,
    pub cert_rotated: bool,
    pub light_count: usize,
    pub error: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DiscoveredProvider {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub badge: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ProviderActionState {
    pub running: bool,
    pub kind: String,
    pub ok: bool,
    pub message: String,
    pub pair_id: String,
}

// ---------------------------------------------------------------------------
// Floorplan v2 Schema (matches scripts/hue-lights.py exact wire format)

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CanvasPoint {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct CanvasSize {
    pub width: f32,
    pub height: f32,
    pub grid: i32,
    pub snap: bool,
    pub zoom: f32,
    pub pan_x: f32,
    pub pan_y: f32,
}

impl Default for CanvasSize {
    fn default() -> Self {
        Self {
            width: 1600.0,
            height: 1000.0,
            grid: 20,
            snap: true,
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
        }
    }
}

fn default_floor_id() -> String {
    "eg".to_string()
}

fn default_stamp_dim() -> f32 {
    52.0
}

fn default_lamp_icon() -> String {
    "bulb".to_string()
}

fn default_px_per_meter() -> f32 {
    50.0
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FloorplanDoc {
    pub version: u32,
    pub bridge_id: String,
    pub template_id: String,
    pub entertainment_id: Option<String>,
    pub canvas: CanvasSize,
    pub show_wires: bool,
    pub show_glows: bool,
    pub show_furniture: bool,
    pub auto_sync: bool,
    pub auto_sync_rooms: bool,
    #[serde(default = "default_px_per_meter")]
    pub px_per_meter: f32,
    #[serde(default = "default_floor_id")]
    pub active_floor_id: String,
    pub floors: Vec<FloorMeta>,
    pub background: FloorplanBackground,
    pub boxes: Vec<FloorplanBox>,
    pub stamps: Vec<FloorplanStamp>,
    pub lamps: BTreeMap<String, FloorplanLamp>,
    pub sensors: BTreeMap<String, FloorplanSensorPin>,
    pub planned_lights: Vec<PlannedFixture>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FloorMeta {
    pub id: String,
    pub name: String,
    pub level: i32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FloorplanBackground {
    pub path: String,
    pub opacity: f32,
    pub fit: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FloorplanBox {
    pub id: String,
    pub kind: String,
    pub hue_id: Option<String>,
    pub name: String,
    pub archetype: String,
    #[serde(default = "default_floor_id")]
    pub floor_id: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub entertainment_area_id: Option<String>,
    pub points: Vec<CanvasPoint>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FloorplanStamp {
    pub id: String,
    pub kind: String,
    #[serde(default = "default_floor_id")]
    pub floor_id: String,
    pub x: f32,
    pub y: f32,
    #[serde(default = "default_stamp_dim")]
    pub w: f32,
    #[serde(default = "default_stamp_dim")]
    pub h: f32,
    pub rot: i32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FloorplanLamp {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    #[serde(default = "default_lamp_icon")]
    pub icon: String,
    #[serde(default = "default_floor_id")]
    pub floor_id: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FloorplanSensorPin {
    pub x: f32,
    pub y: f32,
    #[serde(default = "default_floor_id")]
    pub floor_id: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PlannedFixture {
    pub id: String,
    pub name: String,
    #[serde(default = "default_floor_id")]
    pub floor_id: String,
    pub x: f32,
    pub y: f32,
    pub strip_points: Vec<CanvasPoint>,
    #[serde(default = "default_lamp_icon")]
    pub icon: String,
    pub lumens: u32,
    pub kelvin: u32,
    pub beam_radius: f32,
    pub color: String,
    #[serde(default = "default_true")]
    pub on: bool,
    pub price: f32,
    pub model_note: String,
}

// ---------------------------------------------------------------------------
// Color & geometry helpers

pub fn parse_hex_color(hex: &str) -> Option<Color32> {
    let s = hex.trim().strip_prefix('#').unwrap_or(hex.trim());
    if s.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()?;
    let g = u8::from_str_radix(&s[2..4], 16).ok()?;
    let b = u8::from_str_radix(&s[4..6], 16).ok()?;
    Some(Color32::from_rgb(r, g, b))
}

pub fn color_to_xy(c: Color32) -> [f64; 2] {
    let to_lin = |v: u8| {
        let f = v as f64 / 255.0;
        if f > 0.04045 {
            ((f + 0.055) / 1.055).powf(2.4)
        } else {
            f / 12.92
        }
    };
    let r = to_lin(c.r());
    let g = to_lin(c.g());
    let b = to_lin(c.b());
    let x = r * 0.664511 + g * 0.154324 + b * 0.162028;
    let y = r * 0.283881 + g * 0.668433 + b * 0.047685;
    let z = r * 0.000088 + g * 0.072310 + b * 0.986039;
    let sum = x + y + z;
    if sum <= 1e-6 {
        [0.3127, 0.3290]
    } else {
        [(x / sum).clamp(0.0, 1.0), (y / sum).clamp(0.0, 1.0)]
    }
}

pub fn mirek_to_color(mirek: u32) -> Color32 {
    let k = (1_000_000.0 / mirek.clamp(153, 500) as f32).clamp(2000.0, 6500.0);
    let t = ((k - 2000.0) / 4500.0).clamp(0.0, 1.0);
    let r = (255.0 - t * 35.0) as u8;
    let g = (145.0 + t * 95.0) as u8;
    let b = (40.0 + t * 215.0) as u8;
    Color32::from_rgb(r, g, b)
}

pub fn exclude_all_on_list(set: &HashSet<String>) -> Vec<String> {
    let mut out: Vec<String> = set.iter().cloned().collect();
    out.sort();
    out
}

pub fn toggle_all_on_payload(excluded: &HashSet<String>) -> Value {
    json!({
        "cmd": "all_on",
        "exclude_rooms": exclude_all_on_list(excluded),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_conversions_stay_in_gamut() {
        let xy = color_to_xy(Color32::from_rgb(255, 180, 75));
        assert!((0.0..=1.0).contains(&xy[0]) && (0.0..=1.0).contains(&xy[1]));
        let c = parse_hex_color("#ffb44b").unwrap();
        assert_eq!(c, Color32::from_rgb(255, 180, 75));
        let warm = mirek_to_color(454);
        assert!(warm.r() > warm.b());
    }

    #[test]
    fn snapshot_deserializes_exact_python_wire_shape() {
        // Exercises dict-keyed lamps/sensors, null hue_id, {x,y} polygon points, grouped_light, discovered_providers.
        let raw = r##"{
            "phase": "ok",
            "light_count": 1,
            "on_count": 1,
            "rooms": [{
                "id": "r1",
                "grouped_light": "gl-1",
                "name": "Living",
                "lights": [{"id": "l1", "name": "Lamp", "on": true, "bri": 50.0}]
            }],
            "discovered_providers": [{"id": "wled:1", "kind": "wled", "name": "Strip", "host": "192.168.1.20", "port": 80, "badge": "WLED"}],
            "discovering_providers": true,
            "rule_log": [{"ts": 1.0, "rule_id": "r1", "rule_name": "Motion", "detail": "on (1 target)"}],
            "sensors": [
                {"id": "s1", "kind": "motion", "name": "Hall", "motion": true},
                {"id": "s2", "kind": "contact", "name": "Door", "open": true}
            ],
            "floorplan": {
                "version": 2,
                "canvas": {"width": 1600.0, "height": 1000.0, "grid": 20, "snap": true, "zoom": 1.25, "pan_x": 10.0, "pan_y": -5.0},
                "active_floor_id": "eg",
                "boxes": [{"id": "b1", "kind": "room", "hue_id": null, "name": "Living", "x": 100.0, "y": 100.0, "w": 440.0, "h": 320.0, "points": [{"x": 100.0, "y": 100.0}, {"x": 540.0, "y": 100.0}, {"x": 540.0, "y": 420.0}], "floor_id": "eg"}],
                "lamps": {"l1": {"x": 250.0, "y": 210.0, "z": 0.0, "icon": "floor", "floor_id": "eg"}},
                "sensors": {"s1": {"x": 120.0, "y": 150.0, "floor_id": "eg"}},
                "planned_lights": [{"id": "pl1", "name": "Ceiling", "floor_id": "eg", "x": 300.0, "y": 250.0, "strip_points": [], "icon": "ceiling", "lumens": 1200, "beam_radius": 2.8, "kelvin": 2700, "color": "#ffd27a", "on": true, "price": 99.0}]
            }
        }"##;
        let snap: Snapshot = serde_json::from_str(raw).unwrap();
        assert_eq!(snap.phase, "ok");
        assert_eq!(snap.rooms[0].grouped_light, "gl-1");
        assert!(snap.discovering_providers);
        assert_eq!(snap.discovered_providers.len(), 1);
        assert_eq!(snap.rule_log[0].rule_name, "Motion");
        assert_eq!(snap.rule_log[0].detail, "on (1 target)");
        assert!(snap.sensors[0].motion);
        assert!(snap.sensors[1].open);
        let fp = snap.floorplan.unwrap();
        assert_eq!(fp.canvas.width, 1600.0);
        assert_eq!(fp.canvas.height, 1000.0);
        assert_eq!(fp.canvas.grid, 20);
        assert!(fp.canvas.snap);
        assert_eq!(fp.canvas.zoom, 1.25);
        assert_eq!(fp.active_floor_id, "eg");
        assert!(fp.boxes[0].hue_id.is_none());
        assert_eq!(fp.boxes[0].points.len(), 3);
        assert_eq!(fp.lamps.get("l1").unwrap().x, 250.0);
        assert_eq!(fp.sensors.get("s1").unwrap().y, 150.0);
        assert_eq!(fp.planned_lights.len(), 1);
    }
}
