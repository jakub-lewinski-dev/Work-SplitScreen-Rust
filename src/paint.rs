//! Edytor rysunków: raster 2000×1400 (tiny-skia) + lista pociągnięć synchronizowana przez sieć.
//! Rysunek = obraz tła (opcjonalny) + pociągnięcia, więc równoczesne rysowanie kilku osób
//! nie nadpisuje cudzych linii, a wiadomości są małe.
use crate::model::{PAINT_HEIGHT, PAINT_WIDTH};
use crate::protocol::{Stroke, StrokeTool};
use crate::theme;
use base64::Engine as _;
use egui::{pos2, vec2, Color32, ColorImage, PointerButton, Rect, Sense, TextureHandle, TextureOptions, Ui, Vec2};
use std::collections::HashSet;
use std::time::{Duration, Instant};
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, PixmapPaint, Transform};

const MAX_POINTS_PER_STROKE: usize = 5000;
const PART_INTERVAL: Duration = Duration::from_millis(50);
const PALETTE: [(&str, &str); 12] = [
    ("#000000", "Czarny"), ("#ffffff", "Biały"), ("#ff0000", "Czerwony"), ("#ff8800", "Pomarańczowy"),
    ("#ffff00", "Żółty"), ("#00cc44", "Zielony"), ("#00ccff", "Błękitny"), ("#0066ff", "Niebieski"),
    ("#8800ff", "Fioletowy"), ("#ff66cc", "Różowy"), ("#964b00", "Brązowy"), ("#808080", "Szary"),
];

/// Dane rysunku trzymane niezależnie od tego, czy panel jest otwarty.
#[derive(Default, Clone)]
pub struct PaintData {
    pub strokes: Vec<Stroke>,
    /// base64 obrazu tła (JPEG/PNG), puste = brak
    pub background: String,
}

pub enum PaintOut {
    Part(Stroke),
    Stroke(Stroke),
}

pub fn draw_points(pm: &mut Pixmap, tool: StrokeTool, color: &str, size: f32, pts: &[[f32; 2]]) -> Option<[f32; 4]> {
    if pts.is_empty() { return None; }
    let c = if tool == StrokeTool::Eraser { Color32::WHITE } else { theme::parse_hex(color) };
    let mut paint = Paint::default();
    paint.set_color_rgba8(c.r(), c.g(), c.b(), 255);
    paint.anti_alias = true;
    if pts.len() == 1 {
        let path = PathBuilder::from_circle(pts[0][0], pts[0][1], size / 2.0)?;
        pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    } else {
        let mut pb = PathBuilder::new();
        pb.move_to(pts[0][0], pts[0][1]);
        for p in &pts[1..] { pb.line_to(p[0], p[1]); }
        let path = pb.finish()?;
        let stroke = tiny_skia::Stroke { width: size, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
        pm.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for p in pts { x0 = x0.min(p[0]); y0 = y0.min(p[1]); x1 = x1.max(p[0]); y1 = y1.max(p[1]); }
    let m = size / 2.0 + 2.0;
    Some([x0 - m, y0 - m, x1 + m, y1 + m])
}

fn decode_background(b64: &str) -> Option<Pixmap> {
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64.trim()).ok()?;
    let img = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    let mut data = img.into_raw();
    for px in data.chunks_exact_mut(4) {
        let a = px[3] as u32;
        for c in &mut px[..3] { *c = ((*c as u32 * a + 127) / 255) as u8; }
    }
    let size = tiny_skia::IntSize::from_wh(w, h)?;
    Pixmap::from_vec(data, size)
}

fn new_white_pixmap() -> Pixmap {
    let mut pm = Pixmap::new(PAINT_WIDTH, PAINT_HEIGHT).expect("pixmap");
    pm.fill(tiny_skia::Color::WHITE);
    pm
}

/// Składa gotowy obraz (tło + pociągnięcia) – działa też dla rysunków, które nie są otwarte.
pub fn render_png(data: &PaintData) -> Option<Vec<u8>> {
    let mut pm = new_white_pixmap();
    compose(&mut pm, data, None);
    pm.encode_png().ok()
}

fn compose(pm: &mut Pixmap, data: &PaintData, bg: Option<&Pixmap>) {
    pm.fill(tiny_skia::Color::WHITE);
    let owned;
    let bg = match bg {
        Some(b) => Some(b),
        None if !data.background.is_empty() => { owned = decode_background(&data.background); owned.as_ref() }
        None => None,
    };
    if let Some(bg) = bg {
        pm.draw_pixmap(0, 0, bg.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    }
    for s in &data.strokes {
        draw_points(pm, s.tool, &s.color, s.size, &s.points);
    }
}

pub struct PaintView {
    pm: Pixmap,
    tex: Option<TextureHandle>,
    dirty: Option<[f32; 4]>,
    full_dirty: bool,
    bg: Option<Pixmap>,
    bg_src: String,
    live_remote: HashSet<String>,
    scale: f32,
    offset: Vec2,
    last_size: Vec2,
    color: String,
    tool: StrokeTool,
    size: f32,
    drawing: Option<Stroke>,
    sent: usize,
    last_part: Option<Instant>,
    panning: bool,
    stroke_counter: u64,
}

impl PaintView {
    pub fn new(data: &PaintData) -> Self {
        let mut v = PaintView {
            pm: new_white_pixmap(), tex: None, dirty: None, full_dirty: true, bg: None, bg_src: String::new(),
            live_remote: HashSet::new(), scale: 1.0, offset: Vec2::ZERO, last_size: Vec2::ZERO,
            color: "#000000".into(), tool: StrokeTool::Brush, size: 2.0, drawing: None, sent: 0,
            last_part: None, panning: false, stroke_counter: 0,
        };
        v.rebuild(data);
        v
    }

    /// Przerysowuje wszystko od zera (start, ponowna synchronizacja).
    pub fn rebuild(&mut self, data: &PaintData) {
        if data.background != self.bg_src {
            self.bg = if data.background.is_empty() { None } else { decode_background(&data.background) };
            self.bg_src = data.background.clone();
        }
        compose(&mut self.pm, data, self.bg.as_ref());
        self.full_dirty = true;
    }

    fn mark(&mut self, r: Option<[f32; 4]>) {
        if let Some(r) = r {
            self.dirty = Some(match self.dirty {
                None => r,
                Some(d) => [d[0].min(r[0]), d[1].min(r[1]), d[2].max(r[2]), d[3].max(r[3])],
            });
        }
    }

    /// Cudze pociągnięcia: najpierw częściowe (na żywo), na końcu kompletne.
    pub fn draw_remote_part(&mut self, s: &Stroke) {
        self.live_remote.insert(s.id.clone());
        let r = draw_points(&mut self.pm, s.tool, &s.color, s.size, &s.points);
        self.mark(r);
    }

    pub fn finish_remote_stroke(&mut self, s: &Stroke) {
        if self.live_remote.remove(&s.id) { return; } // już narysowane na żywo
        let r = draw_points(&mut self.pm, s.tool, &s.color, s.size, &s.points);
        self.mark(r);
    }

    fn upload(&mut self, ctx: &egui::Context) {
        let (w, h) = (PAINT_WIDTH as usize, PAINT_HEIGHT as usize);
        let opts = TextureOptions::LINEAR;
        if self.tex.is_none() || self.full_dirty {
            let img = ColorImage::from_rgba_premultiplied([w, h], self.pm.data());
            match &mut self.tex {
                Some(t) => t.set(img, opts),
                None => self.tex = Some(ctx.load_texture("paint", img, opts)),
            }
            self.full_dirty = false;
            self.dirty = None;
        } else if let Some(d) = self.dirty.take() {
            let x0 = d[0].floor().clamp(0.0, w as f32) as usize;
            let y0 = d[1].floor().clamp(0.0, h as f32) as usize;
            let x1 = d[2].ceil().clamp(0.0, w as f32) as usize;
            let y1 = d[3].ceil().clamp(0.0, h as f32) as usize;
            if x1 > x0 && y1 > y0 {
                let data = self.pm.data();
                let mut buf = Vec::with_capacity((x1 - x0) * (y1 - y0) * 4);
                for y in y0..y1 {
                    buf.extend_from_slice(&data[(y * w + x0) * 4..(y * w + x1) * 4]);
                }
                let img = ColorImage::from_rgba_premultiplied([x1 - x0, y1 - y0], &buf);
                if let Some(t) = &mut self.tex { t.set_partial([x0, y0], img, opts); }
            }
        }
    }

    fn new_stroke_id(&mut self) -> String {
        self.stroke_counter += 1;
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        format!("{:x}{:x}", nanos, self.stroke_counter)
    }

    fn begin_stroke(&mut self) {
        let id = self.new_stroke_id();
        self.drawing = Some(Stroke { id, tool: self.tool, color: self.color.clone(), size: self.size, points: vec![] });
        self.sent = 0;
        self.last_part = None;
    }

    fn send_part(&mut self, out: &mut Vec<PaintOut>) {
        let Some(s) = &self.drawing else { return };
        if s.points.len() <= self.sent { return; }
        let from = self.sent.saturating_sub(1); // nakładamy jeden punkt dla ciągłości linii
        out.push(PaintOut::Part(Stroke { points: s.points[from..].to_vec(), ..s.clone() }));
        self.sent = s.points.len();
        self.last_part = Some(Instant::now());
    }

    fn end_stroke(&mut self, data: &mut PaintData, out: &mut Vec<PaintOut>) {
        if let Some(s) = self.drawing.take() {
            if !s.points.is_empty() {
                data.strokes.push(s.clone());
                out.push(PaintOut::Stroke(s));
            }
        }
    }

    fn add_point(&mut self, buf: [f32; 2], data: &mut PaintData, out: &mut Vec<PaintOut>) {
        if buf[0] < 0.0 || buf[1] < 0.0 || buf[0] >= PAINT_WIDTH as f32 || buf[1] >= PAINT_HEIGHT as f32 { return; }
        if self.drawing.is_none() { self.begin_stroke(); }
        let point = [(buf[0] * 10.0).round() / 10.0, (buf[1] * 10.0).round() / 10.0];
        let s = self.drawing.as_mut().unwrap();
        let r = match s.points.last() {
            None => draw_points(&mut self.pm, s.tool, &s.color, s.size, &[point]),
            Some(prev) if *prev != point => draw_points(&mut self.pm, s.tool, &s.color, s.size, &[*prev, point]),
            _ => return,
        };
        s.points.push(point);
        let long = s.points.len() >= MAX_POINTS_PER_STROKE;
        self.mark(r);
        if long {
            // bardzo długą linię dzielimy na kilka pociągnięć
            self.send_part(out);
            self.end_stroke(data, out);
            self.begin_stroke();
            self.drawing.as_mut().unwrap().points.push(point);
            self.sent = 1;
        } else if self.last_part.is_none_or(|t| t.elapsed() > PART_INTERVAL) {
            self.send_part(out);
        }
    }

    pub fn show(&mut self, ui: &mut Ui, data: &mut PaintData, out: &mut Vec<PaintOut>) {
        self.toolbar(ui);
        let rect = ui.available_rect_before_wrap();
        self.canvas(ui, rect, data, out);
    }

    fn toolbar(&mut self, ui: &mut Ui) {
        egui::Frame::new().fill(theme::DARKEST).stroke(egui::Stroke::new(1.0_f32, theme::BORDER_BTN))
            .corner_radius(10).inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                for (hex, name) in PALETTE {
                    let (rect, resp) = ui.allocate_exact_size(vec2(21.0, 21.0), Sense::click());
                    let selected = self.color == hex;
                    let p = ui.painter();
                    p.circle_filled(rect.center(), 9.5, theme::parse_hex(hex));
                    if selected {
                        p.circle_stroke(rect.center(), 10.0, egui::Stroke::new(3.0_f32, theme::ACCENT));
                    } else {
                        p.circle_stroke(rect.center(), 10.0, egui::Stroke::new(2.0_f32, Color32::from_gray(0x77)));
                    }
                    if resp.on_hover_text(name).clicked() { self.color = hex.into(); self.tool = StrokeTool::Brush; }
                }
                let mut rgb = { let c = theme::parse_hex(&self.color); [c.r(), c.g(), c.b()] };
                if ui.color_edit_button_srgb(&mut rgb).on_hover_text("Wybierz dowolny kolor").changed() {
                    self.color = theme::hex(Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
                    self.tool = StrokeTool::Brush;
                }
                ui.separator();
                let tool_btn = |ui: &mut Ui, label: &str, active: bool| {
                    ui.add(egui::Button::new(egui::RichText::new(label).color(Color32::WHITE))
                        .fill(if active { theme::ACCENT } else { theme::MEDIUM })
                        .stroke(egui::Stroke::new(1.0_f32, if active { theme::ACCENT } else { theme::BORDER_BTN })))
                };
                if tool_btn(ui, "Pędzel", self.tool == StrokeTool::Brush).clicked() { self.tool = StrokeTool::Brush; }
                if tool_btn(ui, "Gumka", self.tool == StrokeTool::Eraser).clicked() { self.tool = StrokeTool::Eraser; }
                ui.separator();
                if ui.button("−").on_hover_text("Zmniejsz pędzel").clicked() { self.size = (self.size - 1.0).max(1.0); }
                ui.spacing_mut().slider_width = 85.0;
                ui.add(egui::Slider::new(&mut self.size, 1.0..=50.0).step_by(1.0).show_value(false));
                if ui.button("+").on_hover_text("Zwiększ pędzel").clicked() { self.size = (self.size + 1.0).min(50.0); }
                ui.label(format!("{} px", self.size as i32));
            });
        });
    }

    fn canvas(&mut self, ui: &mut Ui, rect: Rect, data: &mut PaintData, out: &mut Vec<PaintOut>) {
        let resp = ui.allocate_rect(rect, Sense::click_and_drag());
        let size = rect.size();
        let buf_size = vec2(PAINT_WIDTH as f32, PAINT_HEIGHT as f32);
        // pierwszy układ i zmiana rozmiaru panelu: środek widoku zostaje w miejscu
        if self.last_size == Vec2::ZERO {
            self.offset = (size - buf_size * self.scale) / 2.0;
        } else if self.last_size != size {
            let center_buf = (self.last_size / 2.0 - self.offset) / self.scale;
            self.offset = size / 2.0 - center_buf * self.scale;
        }
        self.last_size = size;

        let to_buf = |p: egui::Pos2, s: &Self| -> [f32; 2] {
            let v = (p - rect.min - s.offset) / s.scale;
            [v.x, v.y]
        };

        let (primary_pressed, primary_down, pan_pressed, pan_down, delta, scroll, hover, moves) = ui.input(|i| {
            let moves: Vec<egui::Pos2> = i.events.iter().filter_map(|e| match e {
                egui::Event::PointerMoved(p) => Some(*p), _ => None }).collect();
            (
                i.pointer.primary_pressed(),
                i.pointer.primary_down(),
                i.pointer.button_pressed(PointerButton::Secondary) || i.pointer.button_pressed(PointerButton::Middle),
                i.pointer.button_down(PointerButton::Secondary) || i.pointer.button_down(PointerButton::Middle),
                i.pointer.delta(),
                i.raw_scroll_delta.y,
                i.pointer.hover_pos(),
                moves,
            )
        });
        let hovered = resp.hovered();

        // przesuwanie widoku: prawy / środkowy przycisk
        if pan_pressed && hovered { self.panning = true; }
        if self.panning {
            if pan_down { self.offset += delta; } else { self.panning = false; }
        }

        // rysowanie: lewy przycisk
        if primary_pressed && hovered && !self.panning && self.drawing.is_none() {
            if let Some(p) = ui.input(|i| i.pointer.press_origin()).or(hover) {
                self.add_point(to_buf(p, self), data, out);
            }
        } else if self.drawing.is_some() {
            if primary_down {
                for p in moves { self.add_point(to_buf(p, self), data, out); }
            } else {
                self.send_part(out);
                self.end_stroke(data, out);
            }
        }

        // zoom kółkiem w miejscu kursora
        if hovered && scroll != 0.0 {
            if let Some(m) = hover {
                let factor = 1.15f32.powf((scroll / 50.0).clamp(-3.0, 3.0));
                let new_scale = (self.scale * factor).clamp(0.1, 10.0);
                let mouse = m - rect.min;
                self.offset = mouse - (mouse - self.offset) * (new_scale / self.scale);
                self.scale = new_scale;
            }
        }

        if hovered || self.drawing.is_some() {
            ui.ctx().set_cursor_icon(if self.panning { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Crosshair });
        }

        self.upload(ui.ctx());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, theme::MEDIUM);
        if let Some(tex) = &self.tex {
            let img_rect = Rect::from_min_size(rect.min + self.offset, buf_size * self.scale);
            painter.image(tex.id(), img_rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
    }
}
