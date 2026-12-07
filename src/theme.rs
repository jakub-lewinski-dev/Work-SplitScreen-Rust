//! Kolory i styl (paleta z oryginalnego style.css).
use egui::{Color32, CornerRadius, Stroke};

pub const DARKEST: Color32 = Color32::from_rgb(0x20, 0x22, 0x25);
pub const DARK: Color32 = Color32::from_rgb(0x2f, 0x31, 0x36);
pub const MEDIUM: Color32 = Color32::from_rgb(0x36, 0x39, 0x3f);
pub const LIGHT: Color32 = Color32::from_rgb(0x4f, 0x54, 0x5c);
pub const TEXT: Color32 = Color32::from_rgb(0xdc, 0xdd, 0xde);
pub const MUTED: Color32 = Color32::from_rgb(0x8e, 0x92, 0x97);
pub const ACCENT: Color32 = Color32::from_rgb(0x58, 0x65, 0xf2);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0x47, 0x52, 0xc4);
pub const DANGER: Color32 = Color32::from_rgb(0xed, 0x42, 0x45);
pub const GREEN: Color32 = Color32::from_rgb(0x43, 0xb5, 0x81);
pub const BLUE: Color32 = Color32::from_rgb(0x00, 0xb0, 0xf4);
pub const ORANGE: Color32 = Color32::from_rgb(0xfa, 0xa6, 0x1a);
pub const BORDER_BTN: Color32 = Color32::from_rgb(0x48, 0x4b, 0x52);

pub fn apply(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = MEDIUM;
    v.window_fill = MEDIUM;
    v.extreme_bg_color = DARKEST;
    v.faint_bg_color = DARK;
    v.widgets.inactive.fg_stroke.color = TEXT;
    v.widgets.noninteractive.fg_stroke.color = TEXT;
    v.widgets.hovered.fg_stroke.color = Color32::WHITE;
    v.widgets.active.fg_stroke.color = Color32::WHITE;
    v.window_stroke = Stroke::new(1.0_f32, DARKEST);
    v.selection.bg_fill = ACCENT.linear_multiply(0.6);
    v.hyperlink_color = BLUE;
    let r = CornerRadius::same(4);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.noninteractive] {
        w.corner_radius = r;
    }
    v.widgets.inactive.weak_bg_fill = LIGHT;
    v.widgets.inactive.bg_fill = LIGHT;
    v.widgets.hovered.weak_bg_fill = LIGHT.linear_multiply(1.3);
    v.widgets.hovered.bg_fill = LIGHT.linear_multiply(1.3);
    v.widgets.active.weak_bg_fill = ACCENT;
    ctx.set_visuals(v);
}

pub fn hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

pub fn parse_hex(s: &str) -> Color32 {
    let p = |i: usize| u8::from_str_radix(s.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0);
    if s.len() == 7 && s.starts_with('#') { Color32::from_rgb(p(1), p(3), p(5)) } else { Color32::WHITE }
}
