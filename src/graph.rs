//! Edytor wykresów funkcji: siatka, osie, zoom kółkiem, przesuwanie prawym przyciskiem.
//! Widok jest wspólny dla wszystkich (ostatni zapis wygrywa), zapis jako JSON jak w oryginale:
//! `{"version":1,"functions":[{"expression","color"}],"view":{"scale","offsetX","offsetY"}}`.
use crate::expr::{self, Expr};
use crate::jsnum::to_precision_string;
use crate::theme;
use egui::{pos2, vec2, Align2, Color32, FontId, PointerButton, Rect, Sense, Shape, Stroke, Ui, Vec2};
use serde::{Deserialize, Serialize};

const COLORS: [&str; 6] = ["#5865f2", "#ed4245", "#3ba55d", "#faa61a", "#eb459e", "#00b0f4"];

#[derive(Serialize, Deserialize)]
struct SavedFn { expression: String, color: String }

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedView { scale: f64, offset_x: f64, offset_y: f64 }

#[derive(Serialize, Deserialize)]
struct Saved {
    version: u32,
    functions: Vec<SavedFn>,
    #[serde(default)]
    view: Option<SavedView>,
}

struct Function {
    id: u32,
    expression: String,
    color: Color32,
    compiled: Option<Expr>,
}

pub struct GraphView {
    functions: Vec<Function>,
    next_id: u32,
    scale: f32,
    offset: Vec2,
    input: String,
    error: Option<String>,
    panning: bool,
}

impl GraphView {
    pub fn new(content: &str) -> Self {
        let mut g = GraphView { functions: vec![], next_id: 1, scale: 50.0, offset: Vec2::ZERO, input: String::new(), error: None, panning: false };
        g.load(content);
        g
    }

    /// Wczytuje zapisany JSON. Zwraca `false` przy błędnym formacie (stan bez zmian).
    pub fn load(&mut self, content: &str) -> bool {
        if content.is_empty() {
            self.functions.clear();
            self.next_id = 1;
            self.scale = 50.0;
            self.offset = Vec2::ZERO;
            return true;
        }
        let Ok(s) = serde_json::from_str::<Saved>(content) else { return false };
        if s.version != 1 { return false; }
        self.functions.clear();
        self.next_id = 1;
        for f in s.functions {
            let compiled = expr::compile(&f.expression).ok();
            self.functions.push(Function { id: self.next_id, expression: f.expression, color: theme::parse_hex(&f.color), compiled });
            self.next_id += 1;
        }
        self.scale = 50.0;
        self.offset = Vec2::ZERO;
        if let Some(v) = s.view {
            if v.scale.is_finite() { self.scale = (v.scale as f32).clamp(5.0, 300.0); }
            if v.offset_x.is_finite() { self.offset.x = v.offset_x as f32; }
            if v.offset_y.is_finite() { self.offset.y = v.offset_y as f32; }
        }
        true
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(&Saved {
            version: 1,
            functions: self.functions.iter().map(|f| SavedFn { expression: f.expression.clone(), color: theme::hex(f.color) }).collect(),
            view: Some(SavedView { scale: self.scale as f64, offset_x: self.offset.x as f64, offset_y: self.offset.y as f64 }),
        }).unwrap()
    }

    fn add_function(&mut self) -> bool {
        let text = self.input.trim().to_string();
        if text.is_empty() { return false; }
        match expr::compile(&text) {
            Ok(e) => {
                let color = theme::parse_hex(COLORS[(self.next_id as usize - 1) % COLORS.len()]);
                self.functions.push(Function { id: self.next_id, expression: text, color, compiled: Some(e) });
                self.next_id += 1;
                self.input.clear();
                self.error = None;
                true
            }
            Err(e) => { self.error = Some(format!("Nieprawidłowa funkcja: {e}")); false }
        }
    }

    /// Rysuje edytor. Zwraca nowy JSON, gdy użytkownik coś zmienił (do wysłania innym).
    pub fn show(&mut self, ui: &mut Ui) -> Option<String> {
        let mut changed = false;

        egui::Frame::new().fill(theme::DARK).inner_margin(10).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 190.0).max(100.0);
                let r = ui.add_sized([w, 28.0], egui::TextEdit::singleline(&mut self.input).hint_text("Np. x^2 albo sin(x)"));
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (ui.button("+ Dodaj").clicked() || enter) && self.add_function() { changed = true; }
                if enter { r.request_focus(); }
                if ui.button("Wyśrodkuj").clicked() {
                    self.scale = 50.0;
                    self.offset = Vec2::ZERO;
                    changed = true;
                }
            });
            if let Some(e) = &self.error {
                ui.colored_label(theme::DANGER, e);
            }
        });
        egui::Frame::new().fill(theme::DARK).inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::ScrollArea::vertical().max_height(115.0).id_salt("graph-fns").show(ui, |ui| {
                if self.functions.is_empty() {
                    ui.colored_label(theme::MUTED, "Dodaj funkcję, aby wyświetlić wykres.");
                }
                let mut remove = None;
                for f in &self.functions {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                        ui.painter().circle_filled(r.center(), 6.0, f.color);
                        ui.label(format!("y = {}", f.expression));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("×").on_hover_text("Usuń funkcję").clicked() { remove = Some(f.id); }
                        });
                    });
                }
                if let Some(id) = remove {
                    self.functions.retain(|f| f.id != id);
                    changed = true;
                }
            });
        });

        let rect = ui.available_rect_before_wrap();
        let resp = ui.allocate_rect(rect, Sense::click_and_drag());
        let hovered = resp.hovered();
        let (pan_pressed, pan_down, delta, scroll, hover) = ui.input(|i| (
            i.pointer.button_pressed(PointerButton::Secondary) || i.pointer.button_pressed(PointerButton::Middle),
            i.pointer.button_down(PointerButton::Secondary) || i.pointer.button_down(PointerButton::Middle),
            i.pointer.delta(), i.raw_scroll_delta.y, i.pointer.hover_pos()));

        if pan_pressed && hovered { self.panning = true; }
        if self.panning {
            if pan_down { self.offset += delta; } else { self.panning = false; changed = true; }
        }
        if hovered && scroll != 0.0 {
            if let Some(m) = hover {
                let old = self.scale;
                self.scale = (old * 1.15f32.powf((scroll / 50.0).clamp(-3.0, 3.0))).clamp(5.0, 300.0);
                // punkt pod kursorem zostaje na swoim miejscu
                let mouse = m - rect.min;
                let half = rect.size() / 2.0;
                self.offset = mouse - (mouse - half - self.offset) * (self.scale / old) - half;
                changed = true;
            }
        }
        if hovered {
            ui.ctx().set_cursor_icon(if self.panning { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Crosshair });
        }

        self.draw(ui, rect);
        changed.then(|| self.to_json())
    }

    fn draw(&self, ui: &Ui, rect: Rect) {
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 0.0, theme::DARKEST);
        let (w, h) = (rect.width(), rect.height());
        let cx = w / 2.0 + self.offset.x;
        let cy = h / 2.0 + self.offset.y;
        let o = rect.min;

        // odstępy siatki zależnie od przybliżenia
        let raw_step = 50.0 / self.scale;
        let power = 10f32.powf(raw_step.log10().floor());
        let norm = raw_step / power;
        let nice = if norm <= 1.0 { 1.0 } else if norm <= 2.0 { 2.0 } else if norm <= 5.0 { 5.0 } else { 10.0 };
        let step = nice * power;
        let px_step = step * self.scale;
        let start_x = ((cx % px_step) + px_step) % px_step;
        let start_y = ((cy % px_step) + px_step) % px_step;

        let grid = Stroke::new(1.0_f32, Color32::from_rgb(0x30, 0x34, 0x3b));
        let mut x = start_x;
        while x < w { p.line_segment([pos2(o.x + x, o.y), pos2(o.x + x, o.y + h)], grid); x += px_step; }
        let mut y = start_y;
        while y < h { p.line_segment([pos2(o.x, o.y + y), pos2(o.x + w, o.y + y)], grid); y += px_step; }

        let axis = Stroke::new(1.5_f32, Color32::from_rgb(0xae, 0xb4, 0xbe));
        if (0.0..=h).contains(&cy) { p.line_segment([pos2(o.x, o.y + cy), pos2(o.x + w, o.y + cy)], axis); }
        if (0.0..=w).contains(&cx) { p.line_segment([pos2(o.x + cx, o.y), pos2(o.x + cx, o.y + h)], axis); }

        let label = Color32::from_rgb(0xae, 0xb4, 0xbe);
        let font = FontId::proportional(12.0);
        let mut x = start_x;
        while x < w {
            let v = (x - cx) / self.scale;
            if v.abs() >= step * 0.01 && cy >= -5.0 && cy < h - 15.0 {
                p.text(pos2(o.x + x, o.y + cy + 5.0), Align2::CENTER_TOP, to_precision_string(v as f64, 5), font.clone(), label);
            }
            x += px_step;
        }
        let mut y = start_y;
        while y < h {
            let v = (cy - y) / self.scale;
            if v.abs() >= step * 0.01 && cx >= 0.0 && cx < w - 35.0 {
                p.text(pos2(o.x + cx + 5.0, o.y + y), Align2::LEFT_CENTER, to_precision_string(v as f64, 5), font.clone(), label);
            }
            y += px_step;
        }

        for f in &self.functions {
            let Some(e) = &f.compiled else { continue };
            let stroke = Stroke::new(2.0_f32, f.color);
            let mut run: Vec<egui::Pos2> = vec![];
            let mut prev_y: Option<f32> = None;
            let flush = |run: &mut Vec<egui::Pos2>| {
                if run.len() > 1 { p.add(Shape::line(std::mem::take(run), stroke)); } else { run.clear(); }
            };
            for px in 0..(w as i32) {
                let x = (px as f32 - cx) / self.scale;
                let y = e.eval(x as f64) as f32;
                let py = cy - y * self.scale;
                if !py.is_finite() || py.abs() > h * 10.0 {
                    flush(&mut run);
                    prev_y = None;
                    continue;
                }
                // nie łączymy odległych punktów, np. przy asymptotach
                if let Some(pv) = prev_y {
                    if (py - pv).abs() > h * 0.5 { flush(&mut run); }
                }
                run.push(pos2(o.x + px as f32, o.y + py));
                prev_y = Some(py);
            }
            flush(&mut run);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn json_roundtrip_and_original_format() {
        let mut g = GraphView::new("");
        g.input = "sin(x)".into();
        assert!(g.add_function());
        g.input = "(".into();
        assert!(!g.add_function() && g.error.is_some());
        let json = g.to_json();
        let g2 = GraphView::new(&json);
        assert_eq!(g2.functions.len(), 1);
        // format zapisany przez wersję Electron
        let old = r##"{"version":1,"functions":[{"expression":"x^2","color":"#5865f2"}],"view":{"scale":80,"offsetX":10,"offsetY":-5}}"##;
        let g3 = GraphView::new(old);
        assert_eq!((g3.scale, g3.offset), (80.0, vec2(10.0, -5.0)));
        let mut g4 = GraphView::new("");
        assert!(!g4.load("{\"version\":2,\"functions\":[]}"));
    }
}
