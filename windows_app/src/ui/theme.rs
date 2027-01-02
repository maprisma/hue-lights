use egui::{Color32, FontId, Rounding, Stroke, TextStyle, Visuals};
#[cfg(windows)]
use raw_window_handle::HasWindowHandle;

#[derive(Clone, Copy, Debug)]
pub struct SkinPalette {
    pub bg: Color32,
    pub surface: Color32,
    pub card: Color32,
    pub card_lit: Color32,
    pub track: Color32,
    pub border: Color32,
    pub accent: Color32,
    pub text_pri: Color32,
    pub text_dim: Color32,
    pub ok: Color32,
    pub warn: Color32,
    pub err: Color32,
}

pub fn palette_for_skin(skin: &str) -> SkinPalette {
    let accent = match skin {
        "synthwave" => Color32::from_rgb(236, 94, 192),
        "cozy" => Color32::from_rgb(232, 166, 92),
        "terminal" => Color32::from_rgb(86, 214, 132),
        "disco" => Color32::from_rgb(122, 152, 248),
        "zen" => Color32::from_rgb(120, 194, 186),
        _ => Color32::from_rgb(245, 190, 74),
    };
    let (bg, surface, card) = match skin {
        "synthwave" => (
            Color32::from_rgb(18, 13, 28),
            Color32::from_rgb(26, 20, 38),
            Color32::from_rgb(33, 26, 48),
        ),
        "cozy" => (
            Color32::from_rgb(22, 18, 16),
            Color32::from_rgb(31, 25, 22),
            Color32::from_rgb(39, 32, 28),
        ),
        "terminal" => (
            Color32::from_rgb(11, 16, 13),
            Color32::from_rgb(17, 24, 20),
            Color32::from_rgb(22, 31, 26),
        ),
        "disco" => (
            Color32::from_rgb(14, 16, 28),
            Color32::from_rgb(22, 25, 42),
            Color32::from_rgb(28, 32, 54),
        ),
        "zen" => (
            Color32::from_rgb(16, 20, 22),
            Color32::from_rgb(24, 30, 33),
            Color32::from_rgb(30, 38, 41),
        ),
        _ => (
            Color32::from_rgb(16, 17, 21),
            Color32::from_rgb(24, 26, 32),
            Color32::from_rgb(31, 34, 42),
        ),
    };
    SkinPalette {
        bg,
        surface,
        card,
        card_lit: Color32::from_rgb(
            card.r().saturating_add(8),
            card.g().saturating_add(8),
            card.b().saturating_add(8),
        ),
        track: Color32::from_rgb(46, 49, 58),
        border: Color32::from_rgb(54, 58, 70),
        accent,
        text_pri: Color32::from_rgb(236, 238, 244),
        text_dim: Color32::from_rgb(148, 154, 168),
        ok: Color32::from_rgb(102, 204, 134),
        warn: Color32::from_rgb(238, 170, 68),
        err: Color32::from_rgb(235, 86, 80),
    }
}

pub const SKIN_OPTIONS: [(&str, &str); 6] = [
    ("native", "System Native"),
    ("synthwave", "Neon Synthwave"),
    ("cozy", "Cozy Cabin"),
    ("terminal", "Retro Terminal"),
    ("disco", "Disco Lava"),
    ("zen", "Minimal Zen"),
];

pub fn apply_visuals(ctx: &egui::Context, skin: &str, font_scale: &str) {
    let pal = palette_for_skin(skin);
    let mut v = Visuals::dark();
    v.panel_fill = pal.bg;
    v.window_fill = pal.surface;
    v.extreme_bg_color = Color32::from_rgb(12, 13, 17);
    v.widgets.noninteractive.bg_fill = pal.card;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, pal.border);
    v.widgets.inactive.bg_fill = Color32::from_rgb(38, 41, 50);
    v.widgets.inactive.rounding = Rounding::same(6.0);
    v.widgets.hovered.bg_fill = Color32::from_rgb(52, 56, 68);
    v.widgets.hovered.rounding = Rounding::same(6.0);
    v.widgets.active.bg_fill = pal.accent;
    v.widgets.active.rounding = Rounding::same(6.0);
    v.selection.bg_fill = pal.accent.linear_multiply(0.35);
    v.selection.stroke = Stroke::new(1.0, pal.accent);
    ctx.set_visuals(v);

    let mult = match font_scale {
        "small" => 0.90,
        "large" => 1.15,
        _ => 1.0,
    };
    let mut style = (*ctx.style()).clone();
    style.text_styles.insert(TextStyle::Small, FontId::proportional(11.0 * mult));
    style.text_styles.insert(TextStyle::Body, FontId::proportional(13.0 * mult));
    style.text_styles.insert(TextStyle::Button, FontId::proportional(12.5 * mult));
    style.text_styles.insert(TextStyle::Heading, FontId::proportional(17.0 * mult));
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    ctx.set_style(style);
}

pub fn enable_dark_titlebar(cc: &eframe::CreationContext<'_>) {
    #[cfg(windows)]
    {
        use raw_window_handle::RawWindowHandle;
        use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;

        if let Ok(handle) = cc.window_handle() {
            if let RawWindowHandle::Win32(h) = handle.as_raw() {
                let hwnd = h.hwnd.get() as *mut core::ffi::c_void;
                let dark: i32 = 1;
                unsafe {
                    let _ = DwmSetWindowAttribute(
                        hwnd,
                        20, // DWMWA_USE_IMMERSIVE_DARK_MODE
                        &dark as *const i32 as *const core::ffi::c_void,
                        std::mem::size_of::<i32>() as u32,
                    );
                }
            }
        }
    }
    let _ = cc;
}

/// Draw a lightweight vector silhouette icon of a fixture onto `painter` at `center`.
pub fn draw_lamp_glyph(
    painter: &egui::Painter,
    center: egui::Pos2,
    radius: f32,
    icon_kind: &str,
    color: Color32,
    is_on: bool,
) {
    let fg = if is_on { color } else { Color32::from_rgb(138, 144, 158) };
    let stroke = Stroke::new(1.6, fg);
    match icon_kind {
        "strip" => {
            let w = radius * 1.6;
            let p1 = egui::pos2(center.x - w, center.y - radius * 0.25);
            let p2 = egui::pos2(center.x + w, center.y + radius * 0.25);
            painter.line_segment([p1, p2], Stroke::new(3.2, fg));
        }
        "spot" | "ceiling" => {
            painter.circle_stroke(center, radius * 0.72, stroke);
            painter.circle_filled(center, radius * 0.35, fg);
        }
        "floor" | "table" | "desk" => {
            let top = egui::Rect::from_center_size(
                egui::pos2(center.x, center.y - radius * 0.25),
                egui::vec2(radius * 1.25, radius * 0.65),
            );
            painter.rect_filled(top, 3.0, fg);
            painter.line_segment(
                [
                    egui::pos2(center.x, center.y + radius * 0.08),
                    egui::pos2(center.x, center.y + radius * 0.78),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(center.x - radius * 0.45, center.y + radius * 0.78),
                    egui::pos2(center.x + radius * 0.45, center.y + radius * 0.78),
                ],
                stroke,
            );
        }
        _ => {
            painter.circle_filled(center, radius * 0.58, fg);
            painter.circle_stroke(center, radius * 0.85, Stroke::new(1.0, fg.linear_multiply(0.6)));
        }
    }
}

/// Vector favorite star button (filled accent when `active`, hollow outline otherwise).
pub fn star_button(ui: &mut egui::Ui, pal: &SkinPalette, active: bool, label: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::Vec2::splat(20.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let bg = if resp.hovered() { pal.surface } else { Color32::TRANSPARENT };
        ui.painter().rect_filled(rect, Rounding::same(4.0), bg);
        let c = rect.center();
        let outer = 6.8_f32;
        let inner = 3.0_f32;
        let mut pts = Vec::with_capacity(10);
        for i in 0..10 {
            let r = if i % 2 == 0 { outer } else { inner };
            let ang = -std::f32::consts::FRAC_PI_2 + (i as f32) * std::f32::consts::PI / 5.0;
            pts.push(egui::Pos2::new(c.x + r * ang.cos(), c.y + r * ang.sin()));
        }
        if active {
            let mut mesh = egui::Mesh::default();
            mesh.colored_vertex(c, pal.accent);
            for &pt in &pts {
                mesh.colored_vertex(pt, pal.accent);
            }
            for i in 0..10 {
                mesh.add_triangle(0, (i + 1) as u32, (((i + 1) % 10) + 1) as u32);
            }
            ui.painter().add(egui::Shape::mesh(mesh));
            ui.painter().add(egui::Shape::closed_line(pts, Stroke::new(1.0_f32, pal.accent)));
        } else {
            ui.painter().add(egui::Shape::closed_line(pts, Stroke::new(1.3_f32, pal.text_dim)));
        }
        if resp.has_focus() {
            ui.painter().rect_stroke(rect, Rounding::same(4.0), Stroke::new(1.3_f32, pal.accent));
        }
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label.to_string()));
    resp.on_hover_text(label)
}

/// Optional native Win32 file picker filtered for PNG / JPEG / WEBP images.
#[cfg(windows)]
pub fn pick_floorplan_image_dialog() -> Option<String> {
    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };

    let mut filter: Vec<u16> = "Images (*.png;*.jpg;*.jpeg;*.webp)\0*.png;*.jpg;*.jpeg;*.webp\0All Files (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let mut file_buf = vec![0u16; 1024];
    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.lpstrFilter = filter.as_mut_ptr();
    ofn.lpstrFile = file_buf.as_mut_ptr();
    ofn.nMaxFile = file_buf.len() as u32;
    ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;

    let ok = unsafe { GetOpenFileNameW(&mut ofn) } != 0;
    if !ok {
        return None;
    }
    let nul = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
    let path = String::from_utf16_lossy(&file_buf[..nul]);
    if path.is_empty() {
        None
    } else {
        Some(path)
    }
}

#[cfg(not(windows))]
pub fn pick_floorplan_image_dialog() -> Option<String> {
    None
}
