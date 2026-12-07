//! Główna aplikacja (egui): panel boczny z plikami, obszar roboczy z podziałem na panele
//! (maks. 2×2), edytor tekstu z OT, rysowanie, wykresy i kalkulator.
use crate::calc::Calc;
use crate::graph::GraphView;
use crate::layout::{Dir, Layout, Node, Pos};
use crate::model::*;
use crate::net::{self, NetEvent, NetHandle};
use crate::ot::{self, Assoc, Op};
use crate::paint::{self, PaintData, PaintOut, PaintView};
use crate::protocol::*;
use crate::server::ServerHandle;
use crate::theme;
use base64::Engine as _;
use egui::text::{CCursor, CCursorRange, LayoutJob, TextFormat};
use egui::{
    pos2, vec2, Align, Align2, Color32, Context, FontId, Id, Layout as ELayout, Margin, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui, UiBuilder,
};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

// ------------------------------------------------------------------------------------------
// Podświetlanie składni (te same słowa kluczowe i kolory co w oryginale)
// ------------------------------------------------------------------------------------------

fn keyword_color(w: &str) -> Option<Color32> {
    Some(match w {
        "function" | "let" | "const" => Color32::from_rgb(0xe0, 0x4a, 0x56),
        "false" | "true" => Color32::from_rgb(0x61, 0xaf, 0xef),
        "return" => Color32::from_rgb(0x93, 0x55, 0xa7),
        "for" | "if" | "while" => Color32::from_rgb(0xc6, 0x78, 0xdd),
        _ => return None,
    })
}

fn symbol_color(c: char) -> Option<Color32> {
    Some(match c {
        '(' | ')' => Color32::from_rgb(0xff, 0xd9, 0x00),
        '{' | '}' => Color32::from_rgb(0xc6, 0x78, 0xdd),
        '<' | '>' | '=' => Color32::from_rgb(0x61, 0xaf, 0xef),
        _ => return None,
    })
}

/// Dzieli tekst na odcinki `(początek, koniec, kolor)` w bajtach, pokrywające cały tekst.
pub fn highlight(text: &str) -> Vec<(usize, usize, Color32)> {
    let mut segs: Vec<(usize, usize, Color32)> = vec![];
    let mut push = |a: usize, b: usize, c: Color32| {
        if let Some(last) = segs.last_mut() {
            if last.2 == c && last.1 == a { last.1 = b; return; }
        }
        segs.push((a, b, c));
    };
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let string_color = Color32::from_rgb(0x61, 0xaf, 0xef);
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c == '"' {
            if let Some(j) = text[i + 1..].find('"') {
                let end = i + 1 + j + 1;
                push(i, end, string_color);
                while chars.peek().is_some_and(|(k, _)| *k < end) { chars.next(); }
                continue;
            }
        }
        if is_word(c) {
            let mut end = i + c.len_utf8();
            while let Some(&(k, ch)) = chars.peek() {
                if is_word(ch) { end = k + ch.len_utf8(); chars.next(); } else { break; }
            }
            push(i, end, keyword_color(&text[i..end]).unwrap_or(theme::TEXT));
            continue;
        }
        push(i, i + c.len_utf8(), symbol_color(c).unwrap_or(theme::TEXT));
    }
    segs
}

fn highlight_job(text: &str, wrap_width: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width;
    let font = FontId::monospace(15.0);
    for (a, b, color) in highlight(text) {
        job.append(&text[a..b], 0.0, TextFormat { font_id: font.clone(), color, ..Default::default() });
    }
    job
}

// ------------------------------------------------------------------------------------------
// Stan plików
// ------------------------------------------------------------------------------------------

/// Stan synchronizacji OT jednego pliku tekstowego.
pub struct TextDoc {
    text: String,
    /// ostatni stan potwierdzony przez serwer
    base: String,
    ver: u64,
    /// operacja wysłana, ale jeszcze niepotwierdzona (naraz leci tylko jedna)
    inflight: Option<Op>,
    /// unieważnia spóźnione potwierdzenia po rozłączeniu / resynchronizacji
    token: u64,
    uid: u64,
}

pub enum FileData {
    Text(TextDoc),
    Paint { data: PaintData, view: Option<PaintView> },
    Graph { content: String, view: GraphView },
}

impl FileData {
    fn kind(&self) -> FileKind {
        match self { FileData::Text(_) => FileKind::Text, FileData::Paint { .. } => FileKind::Paint, FileData::Graph { .. } => FileKind::Graph }
    }
}

#[derive(Serialize, Deserialize, Default, Clone)]
struct Settings {
    /// adres hosta, do którego dołączono ostatnio (brak = tryb Host)
    join_target: Option<String>,
    last_joined_ip: String,
    pin: String,
}

fn settings_path() -> std::path::PathBuf {
    dirs::config_dir().unwrap_or_default().join("splitscreen-workspace").join("settings.json")
}

impl Settings {
    fn load() -> Self {
        std::fs::read_to_string(settings_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }
    fn save(&self) {
        let p = settings_path();
        if let Some(d) = p.parent() { let _ = std::fs::create_dir_all(d); }
        let _ = std::fs::write(p, serde_json::to_vec_pretty(self).unwrap());
    }
}

enum Action {
    Close(String),
    Maximize(String),
    Drop { target: String, dragged: String, pos: Pos },
    DropEmpty(String),
}

struct RenameState { old: String, buf: String, first: bool }
struct CalcWin { id: u64, calc: Calc, open: bool }

pub struct App {
    _rt: Arc<tokio::runtime::Runtime>,
    server: Option<ServerHandle>,
    net: NetHandle,
    connected: bool,
    files: IndexMap<String, FileData>,
    layout: Layout,
    next_uid: u64,
    next_req: u64,
    pending_rename: HashMap<u64, (String, String)>,
    settings: Settings,
    target: String,
    status: (String, Color32),
    join_input: String,
    pin_input: String,
    pin_prompt: Option<String>,
    menu_open: bool,
    sidebar_open: bool,
    rename: Option<RenameState>,
    confirm_delete: Option<String>,
    message: Option<String>,
    calcs: Vec<CalcWin>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, rt: Arc<tokio::runtime::Runtime>, server: Option<ServerHandle>) -> Self {
        theme::apply(&cc.egui_ctx);
        let ctx = cc.egui_ctx.clone();
        let net = net::spawn(move || ctx.request_repaint());
        let settings = Settings::load();
        let port = server.as_ref().map(|s| s.port).unwrap_or(3000);
        let target = match &settings.join_target {
            Some(t) if !net::is_local(t) => t.clone(),
            _ => format!("127.0.0.1:{port}"),
        };
        net.connect(&target, &settings.pin);
        App {
            _rt: rt, server, net, connected: false, files: IndexMap::new(), layout: Layout::default(),
            next_uid: 1, next_req: 1, pending_rename: HashMap::new(),
            join_input: settings.last_joined_ip.clone(), pin_input: settings.pin.clone(),
            settings, target, status: ("Łączenie…".into(), theme::ORANGE), pin_prompt: None,
            menu_open: false, sidebar_open: true, rename: None, confirm_delete: None, message: None, calcs: vec![],
        }
    }

    fn alert(&mut self, msg: impl Into<String>) { self.message = Some(msg.into()); }

    // --------------------------------------------------------------------------------------
    // Sieć
    // --------------------------------------------------------------------------------------

    fn is_host(&self) -> bool { net::is_local(&self.target) }

    fn display_target(&self) -> String {
        net::ws_url(&self.target, "").map(|u| u.trim_start_matches("ws://").trim_end_matches("/ws").to_string()).unwrap_or_default()
    }

    fn process_net(&mut self, ctx: &Context) {
        let events: Vec<NetEvent> = self.net.events.try_iter().collect();
        for ev in events {
            match ev {
                NetEvent::Connected => {
                    self.connected = true;
                    self.status = if self.is_host() {
                        ("Tryb: Host (Lokalny)".into(), theme::GREEN)
                    } else {
                        (format!("Połączono z: {}", self.display_target()), theme::BLUE)
                    };
                }
                NetEvent::Disconnected => {
                    self.connected = false;
                    // po powrocie serwer wyśle aktualny stan plików
                    for f in self.files.values_mut() {
                        if let FileData::Text(d) = f { d.inflight = None; d.token += 1; }
                    }
                    self.status = ("Rozłączono, łączenie…".into(), theme::ORANGE);
                }
                NetEvent::BadPin => {
                    self.connected = false;
                    self.status = ("Wymagany PIN".into(), theme::DANGER);
                    self.pin_prompt = Some(String::new());
                }
                NetEvent::Failed(e) => {
                    self.connected = false;
                    self.status = (format!("Błąd połączenia! ({e})"), theme::DANGER);
                }
                NetEvent::Msg(m) => self.handle_msg(ctx, *m),
            }
        }
    }

    fn handle_msg(&mut self, ctx: &Context, msg: ServerMsg) {
        match msg {
            ServerMsg::FilesState { files } => {
                let names: std::collections::HashSet<_> = files.iter().map(|f| f.file_name.clone()).collect();
                let gone: Vec<String> = self.files.keys().filter(|k| !names.contains(*k)).cloned().collect();
                for g in gone { self.remove_everywhere(&g); }
                for f in files { self.add_synced_entry(ctx, f); }
            }
            ServerMsg::FileAdded { file } => self.add_synced_entry(ctx, file),
            ServerMsg::OpenReply { file, .. } => match file {
                Some(f) => self.add_synced_entry(ctx, f),
                None => self.alert("Nie udało się utworzyć pliku (zła nazwa albo osiągnięto limit plików)."),
            },
            ServerMsg::TextOp { file_name, op, version } => self.on_remote_text_op(ctx, &file_name, op, version),
            ServerMsg::TextAck { file_name, token, result } => self.on_text_ack(ctx, &file_name, token, result),
            ServerMsg::TextState { file_name, content, version } => self.reset_text_state(ctx, &file_name, content, version),
            ServerMsg::PaintPart { file_name, stroke } => {
                if let Some(FileData::Paint { view: Some(v), .. }) = self.files.get_mut(&file_name) { v.draw_remote_part(&stroke); }
            }
            ServerMsg::PaintStroke { file_name, stroke } => {
                if let Some(FileData::Paint { data, view }) = self.files.get_mut(&file_name) {
                    data.strokes.push(stroke.clone());
                    if let Some(v) = view { v.finish_remote_stroke(&stroke); }
                }
            }
            ServerMsg::GraphContentChange { file_name, content } => {
                if let Some(FileData::Graph { content: c, view }) = self.files.get_mut(&file_name) {
                    if *c != content { view.load(&content); *c = content; }
                }
            }
            ServerMsg::FileRenamed { old_name, new_name } => {
                if self.files.contains_key(&old_name) { self.rename_locally(&old_name, &new_name); }
            }
            ServerMsg::FileDeleted { file_name } => self.remove_everywhere(&file_name),
            ServerMsg::RenameReply { req, ok } => {
                if let Some((old, new)) = self.pending_rename.remove(&req) {
                    if ok { self.rename_locally(&old, &new); }
                    else { self.alert("Serwer odrzucił zmianę nazwy (zła nazwa, zmiana typu pliku albo taka nazwa już istnieje)."); }
                }
            }
        }
    }

    // --------------------------------------------------------------------------------------
    // Synchronizacja tekstu (OT)
    // --------------------------------------------------------------------------------------

    /// Wysyła zmiany zebrane od ostatniego potwierdzenia. Naraz leci tylko jedna operacja.
    fn flush_text(net: &NetHandle, connected: bool, name: &str, d: &mut TextDoc) {
        if d.inflight.is_some() || !connected { return; }
        let Some(op) = ot::diff_op(&d.base, &d.text) else { return };
        d.inflight = Some(op.clone());
        net.send(ClientMsg::TextOp { file_name: name.into(), base_version: d.ver, op, token: d.token });
    }

    /// Podmienia tekst w edytorze, zachowując kursor (przesuwany według `op`).
    fn apply_text_to_editor(ctx: &Context, d: &mut TextDoc, new_text: String, op: Option<&Op>) {
        d.text = new_text;
        let len = d.text.chars().count();
        let id = Id::new(("txt", d.uid));
        if let Some(mut st) = egui::TextEdit::load_state(ctx, id) {
            if let Some(r) = st.cursor.char_range() {
                let map = |c: CCursor| {
                    let idx = op.map(|o| ot::map_pos(c.index, o, Assoc::Before)).unwrap_or(c.index);
                    CCursor::new(idx.min(len))
                };
                st.cursor.set_char_range(Some(CCursorRange::two(map(r.secondary), map(r.primary))));
                st.store(ctx, id);
            }
        }
    }

    fn init_text_sync(d: &mut TextDoc, content: &str, version: u64) {
        d.base = content.to_string();
        d.ver = version;
        d.inflight = None;
        d.token += 1;
    }

    /// Zastępuje stan pliku wersją z serwera (start, reconnect, wykryta luka w wersjach).
    fn reset_text_state(&mut self, ctx: &Context, name: &str, content: String, version: u64) {
        if let Some(FileData::Text(d)) = self.files.get_mut(name) {
            Self::init_text_sync(d, &content, version);
            if d.text != content {
                let op = ot::diff_op(&d.text, &content);
                Self::apply_text_to_editor(ctx, d, content, op.as_ref());
            }
        }
    }

    fn on_text_ack(&mut self, ctx: &Context, name: &str, token: u64, result: AckResult) {
        let connected = self.connected;
        match self.files.get_mut(name) {
            Some(FileData::Text(d)) if d.token == token => match result {
                AckResult::Ok { version } => {
                    if let Some(op) = d.inflight.take() { d.base = ot::apply_op(&d.base, &op); }
                    d.ver = version;
                    Self::flush_text(&self.net, connected, name, d);
                }
                AckResult::Resync { content, version } => self.reset_text_state(ctx, name, content, version),
                AckResult::Error => {
                    d.inflight = None;
                    self.net.send(ClientMsg::TextStateRequest { file_name: name.into() });
                }
            },
            _ => {} // nieaktualne potwierdzenie
        }
    }

    fn on_remote_text_op(&mut self, ctx: &Context, name: &str, op: Op, version: u64) {
        let Some(FileData::Text(d)) = self.files.get_mut(name) else { return };
        if version <= d.ver { return; }
        if version != d.ver + 1 {
            self.net.send(ClientMsg::TextStateRequest { file_name: name.into() }); // przegapiliśmy operację
            return;
        }
        // stan "potwierdzony + nasza wysłana operacja" oraz jeszcze niewysłane zmiany lokalne
        let inflight = d.inflight.clone();
        let confirmed_plus_inflight = match &inflight { Some(i) => ot::apply_op(&d.base, i), None => d.base.clone() };
        let unsent = ot::diff_op(&confirmed_plus_inflight, &d.text);

        d.base = ot::apply_op(&d.base, &op);
        d.ver = version;

        let mut remote = op.clone();
        if let Some(i) = inflight {
            let over = ot::transform_op(&op, &i, false);
            d.inflight = Some(ot::transform_op(&i, &op, true));
            remote = over;
        }
        if let Some(u) = unsent { remote = ot::transform_op(&remote, &u, false); }

        if !ot::is_valid_op(&remote, d.text.chars().count()) {
            self.net.send(ClientMsg::TextStateRequest { file_name: name.into() });
            return;
        }
        let new_text = ot::apply_op(&d.text, &remote);
        Self::apply_text_to_editor(ctx, d, new_text, Some(&remote));
    }

    // --------------------------------------------------------------------------------------
    // Pliki: dodawanie, zmiana nazwy, usuwanie
    // --------------------------------------------------------------------------------------

    fn add_synced_entry(&mut self, ctx: &Context, e: FileInfo) {
        let name = e.file_name.clone();
        match e.kind {
            FileKind::Text => {
                let content = e.content.unwrap_or_default();
                let version = e.version.unwrap_or(0);
                match self.files.get_mut(&name) {
                    Some(FileData::Text(d)) => {
                        Self::init_text_sync(d, &content, version);
                        if d.text != content {
                            let op = ot::diff_op(&d.text, &content);
                            Self::apply_text_to_editor(ctx, d, content, op.as_ref());
                        }
                    }
                    _ => {
                        let uid = self.next_uid; self.next_uid += 1;
                        self.files.insert(name, FileData::Text(TextDoc { text: content.clone(), base: content, ver: version, inflight: None, token: 0, uid }));
                    }
                }
            }
            FileKind::Paint => {
                let data = PaintData { strokes: e.strokes.unwrap_or_default(), background: e.background.unwrap_or_default() };
                self.files.insert(name, FileData::Paint { data, view: None }); // widok odbuduje się przy otwarciu
            }
            FileKind::Graph => {
                let content = e.content.unwrap_or_default();
                match self.files.get_mut(&name) {
                    Some(FileData::Graph { content: c, view }) => { view.load(&content); *c = content; }
                    _ => { let view = GraphView::new(&content); self.files.insert(name, FileData::Graph { content, view }); }
                }
            }
        }
    }

    fn rename_locally(&mut self, old: &str, new: &str) {
        let items: Vec<(String, FileData)> = self.files.drain(..).collect();
        for (k, v) in items {
            self.files.insert(if k == old { new.to_string() } else { k }, v);
        }
        self.layout.rename(old, new);
    }

    fn remove_everywhere(&mut self, name: &str) {
        self.files.shift_remove(name);
        self.layout.remove(name);
        if self.rename.as_ref().is_some_and(|r| r.old == name) { self.rename = None; }
    }

    fn request_create(&mut self, file_name: String, content: Option<String>, background: Option<String>) {
        if !self.connected { self.alert("Brak połączenia z serwerem."); return; }
        let req = self.next_req; self.next_req += 1;
        self.net.send(ClientMsg::OpenFile { req, file_name, content, background });
    }

    fn create_new(&mut self, base: &str, ext: &str) {
        let name = free_file_name(base, ext, |n| self.files.contains_key(n));
        self.request_create(name, None, None);
        self.menu_open = false;
    }

    fn commit_rename(&mut self) {
        let Some(r) = self.rename.take() else { return };
        let new = r.buf.trim().to_string();
        if new.is_empty() || new == r.old { return; }
        if self.files.contains_key(&new) { self.alert("Plik o takiej nazwie już istnieje!"); return; }
        if !self.connected { self.rename_locally(&r.old, &new); return; }
        let req = self.next_req; self.next_req += 1;
        self.pending_rename.insert(req, (r.old.clone(), new.clone()));
        self.net.send(ClientMsg::RenameFile { req, old_name: r.old, new_name: new });
    }

    // --------------------------------------------------------------------------------------
    // Dysk: otwieranie i zapis
    // --------------------------------------------------------------------------------------

    fn open_from_disk(&mut self) {
        self.menu_open = false;
        let Some(paths) = rfd::FileDialog::new()
            .add_filter("Obsługiwane", &["txt", "md", "js", "json", "html", "css", "csv", "graph", "png", "jpg", "jpeg", "gif", "webp", "bmp"])
            .pick_files() else { return };
        for path in paths {
            let fname = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let original = sanitize_file_name(&fname);
            let (base, ext) = match original.rfind('.') {
                Some(i) if i > 0 => (original[..i].to_string(), original[i..].to_lowercase()),
                _ => (original.clone(), String::new()),
            };
            let Ok(bytes) = std::fs::read(&path) else { self.alert(format!("{fname}: nie można odczytać pliku")); continue };
            if [".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp"].contains(&ext.as_str()) {
                match image_to_background(&bytes) {
                    Ok(bg) => self.request_create(format!("{base}.png"), None, Some(bg)),
                    Err(e) => self.alert(format!("{fname}: {e}")),
                }
                continue;
            }
            if bytes.len() > MAX_TEXT_LENGTH { self.alert(format!("{fname}: plik jest za duży (maks. 5 MB).")); continue; }
            let content = String::from_utf8_lossy(&bytes).to_string();
            if ext == ".graph" && serde_json::from_str::<serde_json::Value>(&content).is_err() {
                self.alert(format!("{fname}: to nie jest poprawny plik wykresu."));
                continue;
            }
            self.request_create(original, Some(content), None);
        }
    }

    fn save_to_disk(&mut self, name: &str) {
        let Some(f) = self.files.get(name) else { return };
        let (suggested, bytes): (String, Vec<u8>) = match f {
            FileData::Paint { data, .. } => {
                let s = if name.to_lowercase().ends_with(".png") { name.to_string() } else { format!("{name}.png") };
                match paint::render_png(data) {
                    Some(b) => (s, b),
                    None => { self.alert("Nie udało się przygotować pliku do zapisu."); return; }
                }
            }
            FileData::Text(d) => (name.to_string(), d.text.clone().into_bytes()),
            FileData::Graph { content, .. } => (name.to_string(), content.clone().into_bytes()),
        };
        let mut dlg = rfd::FileDialog::new().set_file_name(&suggested);
        dlg = if matches!(f, FileData::Paint { .. }) { dlg.add_filter("Obraz PNG", &["png"]) }
              else { dlg.add_filter("Pliki tekstowe", &["txt", "js", "html", "md", "graph"]) };
        if let Some(path) = dlg.save_file() {
            if let Err(e) = std::fs::write(&path, bytes) { self.alert(format!("Błąd zapisu pliku: {e}")); }
        }
    }

    // --------------------------------------------------------------------------------------
    // Interfejs: panel boczny
    // --------------------------------------------------------------------------------------

    fn sidebar(&mut self, ctx: &Context) {
        if !self.sidebar_open {
            egui::SidePanel::left("sidebar-collapsed").exact_width(36.0).resizable(false)
                .frame(egui::Frame::new().fill(theme::DARKEST).inner_margin(4)).show(ctx, |ui| {
                    if ui.button("▶").on_hover_text("Pokaż panel").clicked() { self.sidebar_open = true; }
                });
            return;
        }
        egui::SidePanel::left("sidebar").exact_width(280.0).resizable(false)
            .frame(egui::Frame::new().fill(theme::DARKEST)).show(ctx, |ui| {
            // nagłówek
            egui::Frame::new().inner_margin(Margin::symmetric(16, 16)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Workspace").size(16.0).strong().color(Color32::WHITE));
                    ui.with_layout(ELayout::right_to_left(Align::Center), |ui| {
                        if ui.add(egui::Button::new("◀").frame(false)).on_hover_text("Schowaj panel").clicked() { self.sidebar_open = false; }
                    });
                });
            });
            ui.painter().hline(ui.max_rect().x_range(), ui.cursor().top(), Stroke::new(2.0_f32, theme::MEDIUM));

            // menu "Nowy element"
            egui::Frame::new().inner_margin(16).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let w = ui.available_width();
                if ui.add_sized([w, 34.0], egui::Button::new(RichText::new("+ Nowy element").strong().color(Color32::WHITE)).fill(theme::ACCENT).corner_radius(4)).clicked() {
                    self.menu_open = !self.menu_open;
                }
                if self.menu_open {
                    egui::Frame::new().fill(theme::MEDIUM).corner_radius(4).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let item = |ui: &mut Ui, label: &str| ui.add_sized([ui.available_width(), 32.0],
                            egui::Button::new(label).fill(Color32::TRANSPARENT).stroke(Stroke::NONE).wrap_mode(egui::TextWrapMode::Truncate)
                                .corner_radius(0)).clicked();
                        if item(ui, "  Edytor tekstu") { self.create_new("Notatka", ".txt"); }
                        if item(ui, "  Prosty Paint") { self.create_new("Rysunek", ".png"); }
                        if item(ui, "  Kalkulator") { self.open_calc(ctx); }
                        if item(ui, "  Wykres funkcji (graph)") { self.create_new("Wykres", ".graph"); }
                        if item(ui, "  Otwórz plik z dysku…") { self.open_from_disk(); }
                    });
                }
            });

            self.connection_section(ui);

            // lista plików
            egui::Frame::new().inner_margin(16).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("OTWARTE PLIKI").size(12.0).color(theme::MUTED));
                ui.add_space(6.0);
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    let names: Vec<String> = self.files.keys().cloned().collect();
                    for name in names { self.file_row(ui, &name); }
                });
            });
        });
    }

    fn connection_section(&mut self, ui: &mut Ui) {
        egui::Frame::new().fill(theme::DARKEST).inner_margin(Margin::symmetric(16, 12)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("TRYB POŁĄCZENIA LAN").size(11.0).strong().color(theme::MUTED));
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 5.0, self.status.1);
                ui.label(RichText::new(&self.status.0).size(12.0).strong().color(self.status.1));
            });
            ui.add_space(4.0);
            if ui.add_sized([ui.available_width(), 28.0], egui::Button::new(RichText::new("Hostuj sesję").strong().color(Color32::WHITE)).fill(theme::ACCENT)).clicked() {
                let port = self.server.as_ref().map(|s| s.port).unwrap_or(3000);
                self.target = format!("127.0.0.1:{port}");
                self.settings.join_target = None;
                self.settings.save();
                self.net.connect(&self.target, &self.settings.pin);
            }
            ui.horizontal(|ui| {
                let w = ui.available_width() - 70.0;
                ui.add_sized([w, 26.0], egui::TextEdit::singleline(&mut self.join_input).hint_text("IP Hosta (np. 192.168.1.15:3000)"));
                if ui.add_sized([62.0, 26.0], egui::Button::new(RichText::new("Dołącz").strong().color(Color32::WHITE))).clicked() {
                    let raw = self.join_input.trim().to_string();
                    if raw.is_empty() {
                        self.alert("Wpisz IP Hosta (np. 192.168.1.15:3000)");
                    } else {
                        self.target = raw.clone();
                        self.settings.join_target = Some(raw.clone());
                        self.settings.last_joined_ip = raw.clone();
                        self.settings.pin = self.pin_input.clone();
                        self.settings.save();
                        self.net.connect(&raw, &self.pin_input);
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("PIN").size(11.0).color(theme::MUTED));
                ui.add_sized([ui.available_width(), 24.0], egui::TextEdit::singleline(&mut self.pin_input).password(true).hint_text("opcjonalny PIN sesji"));
            });
        });
    }

    fn file_row(&mut self, ui: &mut Ui, name: &str) {
        let Some(kind) = self.files.get(name).map(|f| f.kind()) else { return };
        let active = self.layout.has(name);
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click_and_drag());
        let bg = if active { Some(Color32::from_rgba_unmultiplied(79, 84, 92, 82)) }
                 else if resp.hovered() { Some(Color32::from_rgba_unmultiplied(79, 84, 92, 41)) } else { None };
        if let Some(bg) = bg { ui.painter().rect_filled(rect, 4.0, bg); }

        // przyciski akcji po prawej
        let mut rename_click = false;
        let mut save_click = false;
        let mut delete_click = false;
        let btn_w = 24.0;
        let mut x = rect.right() - 4.0;
        for (i, (label, tip)) in [("🗑", "Usuń plik (dla wszystkich)"), ("💾", "Zapisz na dysku"), ("✏", "Zmień nazwę")].iter().enumerate() {
            let r = Rect::from_min_size(pos2(x - btn_w, rect.top() + 4.0), vec2(btn_w, 24.0));
            x -= btn_w + 2.0;
            let br = ui.interact(r, resp.id.with(("btn", i)), Sense::click());
            let color = if br.hovered() { if i == 0 { theme::DANGER } else { Color32::WHITE } } else { theme::MUTED };
            if br.hovered() { ui.painter().rect_filled(r, 3.0, theme::MEDIUM); }
            ui.painter().text(r.center(), Align2::CENTER_CENTER, *label, FontId::proportional(13.0), color);
            let br = br.on_hover_text(*tip);
            if br.clicked() { match i { 0 => delete_click = true, 1 => save_click = true, _ => rename_click = true } }
        }

        let name_rect = Rect::from_min_max(pos2(rect.left() + 10.0, rect.top()), pos2(x, rect.bottom()));
        let renaming = self.rename.as_ref().is_some_and(|r| r.old == name);
        if renaming {
            let mut commit = false;
            let mut cancel = false;
            let mut child = ui.new_child(UiBuilder::new().max_rect(name_rect.shrink2(vec2(0.0, 3.0))));
            let r = self.rename.as_mut().unwrap();
            let edit = egui::TextEdit::singleline(&mut r.buf).desired_width(name_rect.width());
            let out = edit.show(&mut child);
            if r.first {
                r.first = false;
                out.response.request_focus();
                let mut st = out.state.clone();
                st.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(r.buf.chars().count()))));
                st.store(ui.ctx(), out.response.id);
            }
            if out.response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) { cancel = true; }
            else if out.response.lost_focus() { commit = true; } // Enter albo kliknięcie obok
            if cancel { self.rename = None; } else if commit { self.commit_rename(); }
        } else {
            let icon = match kind { FileKind::Text => "T", FileKind::Paint => "▣", FileKind::Graph => "~" };
            let color = if active || resp.hovered() { Color32::WHITE } else { theme::TEXT };
            let p = ui.painter().with_clip_rect(name_rect);
            p.text(pos2(name_rect.left(), rect.center().y), Align2::LEFT_CENTER, format!("{icon}  {name}"), FontId::proportional(14.0), color);
        }

        if resp.double_clicked() && !renaming && !rename_click { rename_click = true; }
        if resp.drag_started() || resp.dragged() { resp.dnd_set_drag_payload(name.to_string()); }

        if rename_click { self.rename = Some(RenameState { old: name.to_string(), buf: name.to_string(), first: true }); }
        if save_click { self.save_to_disk(name); }
        if delete_click { self.confirm_delete = Some(name.to_string()); }
        ui.add_space(2.0);
    }

    // --------------------------------------------------------------------------------------
    // Interfejs: obszar roboczy z suwakami i panelami
    // --------------------------------------------------------------------------------------

    fn workspace(&mut self, ctx: &Context) {
        let mut actions: Vec<Action> = vec![];
        egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::MEDIUM)).show(ctx, |ui| {
            let rect = ui.available_rect_before_wrap();
            match self.layout.root.take() {
                Some(mut root) => {
                    let snapshot = Layout { root: Some(root.clone()) };
                    self.show_node(ui, &mut root, rect, &snapshot, &mut actions, Id::new("ws"));
                    // akcje mogły podmienić układ (np. zamknięcie) – wtedy `root` jest nieaktualny
                    self.layout.root = Some(root);
                }
                None => {
                    ui.painter().text(rect.center(), Align2::CENTER_CENTER,
                        "Przeciągnij plik z bocznej listy na ekran, aby rozpocząć pracę.", FontId::proportional(15.0), theme::MUTED);
                    if let Some(payload) = egui::DragAndDrop::payload::<String>(ctx) {
                        if ctx.pointer_hover_pos().is_some_and(|p| rect.contains(p)) {
                            ui.painter().rect_stroke(rect.shrink(4.0), 6.0, Stroke::new(2.0_f32, theme::ACCENT), StrokeKind::Inside);
                            if ctx.input(|i| i.pointer.any_released()) { actions.push(Action::DropEmpty((*payload).clone())); }
                        }
                    }
                }
            }
        });
        for a in actions {
            match a {
                Action::Close(n) => self.layout.remove(&n),
                Action::Maximize(n) => self.layout.maximize(&n),
                Action::Drop { target, dragged, pos } => { self.layout.drop_on(&target, &dragged, pos); }
                Action::DropEmpty(n) => { if self.files.contains_key(&n) { self.layout = Layout::single(&n); } }
            }
        }
        // widoki rysunków niewidocznych w układzie zwalniamy (raster + tekstura)
        let visible: std::collections::HashSet<String> = self.layout.files().iter().map(|s| s.to_string()).collect();
        for (name, f) in self.files.iter_mut() {
            if let FileData::Paint { view, .. } = f {
                if view.is_some() && !visible.contains(name) { *view = None; }
            }
        }
    }

    fn show_node(&mut self, ui: &mut Ui, node: &mut Node, rect: Rect, snap: &Layout, actions: &mut Vec<Action>, id: Id) {
        match node {
            Node::Leaf(name) => { let n = name.clone(); self.show_pane(ui, &n, rect, snap, actions); }
            Node::Split { dir, ratio, a, b } => {
                let (ra, rb, splitter) = match dir {
                    Dir::Row => {
                        let x = rect.left() + rect.width() * *ratio;
                        (Rect::from_min_max(rect.min, pos2(x, rect.bottom())), Rect::from_min_max(pos2(x, rect.top()), rect.max),
                         Rect::from_min_max(pos2(x - 4.0, rect.top()), pos2(x + 4.0, rect.bottom())))
                    }
                    Dir::Column => {
                        let y = rect.top() + rect.height() * *ratio;
                        (Rect::from_min_max(rect.min, pos2(rect.right(), y)), Rect::from_min_max(pos2(rect.left(), y), rect.max),
                         Rect::from_min_max(pos2(rect.left(), y - 4.0), pos2(rect.right(), y + 4.0)))
                    }
                };
                self.show_node(ui, a, ra, snap, actions, id.with(0));
                self.show_node(ui, b, rb, snap, actions, id.with(1));
                let resp = ui.interact(splitter, id.with("splitter"), Sense::drag());
                let row = *dir == Dir::Row;
                if resp.hovered() || resp.dragged() {
                    ui.ctx().set_cursor_icon(if row { egui::CursorIcon::ResizeHorizontal } else { egui::CursorIcon::ResizeVertical });
                }
                let color = if resp.dragged() { Color32::from_rgb(0x1f, 0x8a, 0xd2) }
                            else if resp.hovered() { Color32::from_rgb(0x00, 0x7a, 0xcc) } else { Color32::from_rgb(0x18, 0x19, 0x1c) };
                let line = if row { Rect::from_center_size(splitter.center(), vec2(3.0, splitter.height())) }
                           else { Rect::from_center_size(splitter.center(), vec2(splitter.width(), 3.0)) };
                ui.painter().rect_filled(line, 0.0, color);
                if resp.dragged() {
                    if let Some(p) = resp.interact_pointer_pos() {
                        let r = if row { (p.x - rect.left()) / rect.width() } else { (p.y - rect.top()) / rect.height() };
                        *ratio = r.clamp(0.15, 0.85);
                    }
                }
            }
        }
    }

    fn show_pane(&mut self, ui: &mut Ui, name: &str, rect: Rect, snap: &Layout, actions: &mut Vec<Action>) {
        let Some(kind) = self.files.get(name).map(|f| f.kind()) else { return };
        let inner = rect.shrink(0.5);
        let mut pane = ui.new_child(UiBuilder::new().max_rect(inner).id_salt(("pane", name)).layout(ELayout::top_down(Align::Min)));
        pane.set_clip_rect(inner.intersect(ui.clip_rect()));
        pane.spacing_mut().item_spacing = vec2(6.0, 0.0);

        // pasek tytułu
        let icon = match kind { FileKind::Text => "", FileKind::Paint => "[rysunek] ", FileKind::Graph => "[wykres] " };
        egui::Frame::new().fill(theme::DARK).inner_margin(Margin::symmetric(16, 8)).show(&mut pane, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{icon}{name}")).strong().size(14.0));
                ui.with_layout(ELayout::right_to_left(Align::Center), |ui| {
                    if icon_button(ui, false).on_hover_text("Zamknij ten panel").clicked() { actions.push(Action::Close(name.into())); }
                    if icon_button(ui, true).on_hover_text("Ustaw na pełny ekran").clicked() { actions.push(Action::Maximize(name.into())); }
                });
            });
        });
        pane.painter().hline(inner.x_range(), pane.cursor().top(), Stroke::new(1.0_f32, theme::DARKEST));

        // zawartość
        let content_rect = pane.available_rect_before_wrap();
        let mut content = pane.new_child(UiBuilder::new().max_rect(content_rect).id_salt(("content", name)));
        content.set_clip_rect(content_rect.intersect(pane.clip_rect()));
        let (connected, net) = (self.connected, &self.net);
        match self.files.get_mut(name) {
            Some(FileData::Text(d)) => {
                let changed = show_text_editor(&mut content, d);
                if changed { Self::flush_text(net, connected, name, d); }
            }
            Some(FileData::Paint { data, view }) => {
                if view.is_none() { *view = Some(PaintView::new(data)); }
                let mut out = vec![];
                view.as_mut().unwrap().show(&mut content, data, &mut out);
                for o in out {
                    if !connected { continue; }
                    match o {
                        PaintOut::Part(stroke) => net.send(ClientMsg::PaintPart { file_name: name.into(), stroke }),
                        PaintOut::Stroke(stroke) => net.send(ClientMsg::PaintStroke { file_name: name.into(), stroke }),
                    }
                }
            }
            Some(FileData::Graph { content: c, view }) => {
                if let Some(json) = view.show(&mut content) {
                    *c = json.clone();
                    if connected { net.send(ClientMsg::GraphContentChange { file_name: name.into(), content: json }); }
                }
            }
            None => {}
        }

        ui.painter().rect_stroke(rect, 0.0, Stroke::new(1.0_f32, theme::DARKEST), StrokeKind::Inside);

        // strefy upuszczania pliku przeciąganego z listy (25% krawędzi = podział, środek = zamiana)
        let ctx = ui.ctx().clone();
        if let Some(payload) = egui::DragAndDrop::payload::<String>(&ctx) {
            if let Some(p) = ctx.pointer_hover_pos().filter(|p| rect.contains(*p)) {
                let (fx, fy) = ((p.x - rect.left()) / rect.width(), (p.y - rect.top()) / rect.height());
                let pos = if fx < 0.25 { Pos::Left } else if fx > 0.75 { Pos::Right } else if fy < 0.25 { Pos::Top } else if fy > 0.75 { Pos::Bottom } else { Pos::Center };
                let zone = match pos {
                    Pos::Left => Rect::from_min_max(rect.min, pos2(rect.left() + rect.width() * 0.5, rect.bottom())),
                    Pos::Right => Rect::from_min_max(pos2(rect.left() + rect.width() * 0.5, rect.top()), rect.max),
                    Pos::Top => Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + rect.height() * 0.5)),
                    Pos::Bottom => Rect::from_min_max(pos2(rect.left(), rect.top() + rect.height() * 0.5), rect.max),
                    Pos::Center => rect,
                };
                let dragged = (*payload).clone();
                let allowed = dragged != name && snap.clone().drop_on(name, &dragged, pos);
                let color = if allowed { Color32::from_rgba_unmultiplied(0x58, 0x65, 0xf2, 90) } else { Color32::from_rgba_unmultiplied(0xed, 0x42, 0x45, 60) };
                ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::new("drop-overlay")))
                    .rect_filled(zone.shrink(2.0), 4.0, color);
                if allowed && ctx.input(|i| i.pointer.any_released()) {
                    actions.push(Action::Drop { target: name.into(), dragged, pos });
                }
            }
        }
    }

    // --------------------------------------------------------------------------------------
    // Kalkulator (pływające okienka) i okna dialogowe
    // --------------------------------------------------------------------------------------

    fn open_calc(&mut self, ctx: &Context) {
        self.menu_open = false;
        let id = self.next_uid; self.next_uid += 1;
        let _ = ctx;
        self.calcs.push(CalcWin { id, calc: Calc::new(), open: true });
    }

    fn calculators(&mut self, ctx: &Context) {
        let center = ctx.screen_rect().center();
        for cw in &mut self.calcs {
            let mut open = cw.open;
            egui::Window::new("Kalkulator").id(Id::new(("calc", cw.id))).open(&mut open)
                .collapsible(false).resizable(false).fixed_size([300.0, 340.0])
                .default_pos(center - vec2(160.0, 170.0) + vec2((cw.id % 5) as f32 * 24.0, (cw.id % 5) as f32 * 24.0))
                .show(ctx, |ui| {
                    egui::Frame::new().fill(theme::DARKEST).corner_radius(5).inner_margin(Margin::symmetric(15, 8)).show(ui, |ui| {
                        // stała wysokość: with_layout bez niej rozciąga ramkę na całe okno
                        let w = 250.0;
                        ui.allocate_ui_with_layout(vec2(w, 40.0), ELayout::right_to_left(Align::Center), |ui| {
                            ui.add(egui::Label::new(RichText::new(&cw.calc.current).size(28.0)).truncate());
                        });
                    });
                    ui.add_space(6.0);
                    let width = 280.0;
                    let (bw, bh, gap) = ((width - 18.0) / 4.0, 44.0, 6.0);
                    let (area, _) = ui.allocate_exact_size(vec2(width, 5.0 * bh + 4.0 * gap), Sense::hover());
                    let cell = |c: usize, r: usize, rows: usize| Rect::from_min_size(
                        area.min + vec2(c as f32 * (bw + gap), r as f32 * (bh + gap)), vec2(bw, bh * rows as f32 + gap * (rows - 1) as f32));
                    let layout: [(&str, usize, usize, usize); 19] = [
                        ("C", 0, 0, 1), ("Del", 1, 0, 1), ("÷", 2, 0, 1), ("×", 3, 0, 1),
                        ("7", 0, 1, 1), ("8", 1, 1, 1), ("9", 2, 1, 1), ("−", 3, 1, 1),
                        ("4", 0, 2, 1), ("5", 1, 2, 1), ("6", 2, 2, 1), ("+", 3, 2, 1),
                        ("1", 0, 3, 1), ("2", 1, 3, 1), ("3", 2, 3, 1), ("=", 3, 3, 2),
                        ("±", 0, 4, 1), ("0", 1, 4, 1), (".", 2, 4, 1),
                    ];
                    for (label, c, r, rows) in layout {
                        let fill = if label == "=" { theme::ACCENT } else { theme::LIGHT };
                        let b = egui::Button::new(RichText::new(label).size(18.0).color(Color32::WHITE)).fill(fill);
                        if ui.put(cell(c, r, rows), b).clicked() {
                            match label {
                                "C" => cw.calc.clear(),
                                "Del" => cw.calc.backspace(),
                                "÷" => cw.calc.operator('/'),
                                "×" => cw.calc.operator('*'),
                                "−" => cw.calc.operator('-'),
                                "+" => cw.calc.operator('+'),
                                "=" => cw.calc.equals(),
                                "±" => cw.calc.sign(),
                                "." => cw.calc.decimal(),
                                d => cw.calc.digit(d.chars().next().unwrap()),
                            }
                        }
                    }
                });
            cw.open = open;
        }
        self.calcs.retain(|c| c.open);
    }

    fn dialogs(&mut self, ctx: &Context) {
        if let Some(msg) = self.message.clone() {
            egui::Window::new("Splitscreen Workspace").collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(ctx, |ui| {
                ui.label(msg);
                ui.add_space(8.0);
                if ui.button("OK").clicked() { self.message = None; }
            });
        }
        if let Some(name) = self.confirm_delete.clone() {
            egui::Window::new("Usuń plik").collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(ctx, |ui| {
                ui.label(format!("Usunąć plik \"{name}\" dla wszystkich uczestników?\nTej operacji nie można cofnąć."));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new(RichText::new("Usuń").color(Color32::WHITE)).fill(theme::DANGER)).clicked() {
                        self.remove_everywhere(&name);
                        self.net.send(ClientMsg::DeleteFile { file_name: name.clone() });
                        self.confirm_delete = None;
                    }
                    if ui.button("Anuluj").clicked() { self.confirm_delete = None; }
                });
            });
        }
        if let Some(mut pin) = self.pin_prompt.clone() {
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("Wymagany PIN").collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(ctx, |ui| {
                ui.label("Ten serwer wymaga PIN-u. Podaj PIN sesji:");
                let r = ui.add(egui::TextEdit::singleline(&mut pin).password(true));
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) { submit = true; }
                ui.horizontal(|ui| {
                    if ui.button("OK").clicked() { submit = true; }
                    if ui.button("Anuluj").clicked() { cancel = true; }
                });
            });
            if submit {
                self.pin_input = pin.clone();
                self.settings.pin = pin.clone();
                self.settings.save();
                self.net.connect(&self.target, &pin);
                self.pin_prompt = None;
            } else if cancel {
                self.pin_prompt = None;
            } else {
                self.pin_prompt = Some(pin);
            }
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.process_net(ctx);
        self.sidebar(ctx);
        self.workspace(ctx);
        self.calculators(ctx);
        self.dialogs(ctx);

        // etykieta przeciąganego pliku przy kursorze
        if let Some(payload) = egui::DragAndDrop::payload::<String>(ctx) {
            if let Some(p) = ctx.pointer_hover_pos() {
                let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::new("drag-label")));
                let galley = painter.layout_no_wrap((*payload).clone(), FontId::proportional(13.0), Color32::WHITE);
                let r = Rect::from_min_size(p + vec2(12.0, 12.0), galley.size()).expand(6.0);
                painter.rect_filled(r, 4.0, theme::ACCENT);
                painter.galley(r.min + vec2(6.0, 6.0), galley, Color32::WHITE);
            }
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(s) = &self.server { s.save_now(); }
    }
}

/// Edytor tekstu z podświetlaniem składni. Zwraca `true`, gdy użytkownik zmienił tekst.
fn show_text_editor(ui: &mut Ui, d: &mut TextDoc) -> bool {
    let id = Id::new(("txt", d.uid));
    let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, wrap: f32| {
        let job = highlight_job(text.as_str(), wrap);
        ui.fonts(|f| f.layout_job(job))
    };
    let mut changed = false;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let out = egui::TextEdit::multiline(&mut d.text)
            .id(id).frame(false).desired_width(f32::INFINITY).margin(Margin::same(16))
            .min_size(ui.available_size()).layouter(&mut layouter).lock_focus(true).show(ui);
        changed = out.response.changed();
    });
    changed
}

/// Przycisk z narysowaną ikoną (domyślna czcionka egui nie ma glifów ✕ ani ▢).
fn icon_button(ui: &mut Ui, maximize: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
    let color = if resp.hovered() { Color32::WHITE } else { theme::MUTED };
    let stroke = Stroke::new(1.6_f32, color);
    let c = rect.center();
    if maximize {
        ui.painter().rect_stroke(Rect::from_center_size(c, vec2(10.0, 10.0)), 1.0, stroke, StrokeKind::Inside);
    } else {
        ui.painter().line_segment([c + vec2(-5.0, -5.0), c + vec2(5.0, 5.0)], stroke);
        ui.painter().line_segment([c + vec2(-5.0, 5.0), c + vec2(5.0, -5.0)], stroke);
    }
    resp
}

/// Obraz z dysku -> tło rysunku: biała kanwa 2000×1400, obraz wycentrowany i skalowany w dół
/// (nigdy w górę), zakodowany jako JPEG 90% w base64.
pub fn image_to_background(bytes: &[u8]) -> Result<String, String> {
    use image::{imageops, Rgba, RgbaImage};
    let img = image::load_from_memory(bytes).map_err(|_| "Nie udało się wczytać obrazu".to_string())?.to_rgba8();
    let (w, h) = img.dimensions();
    let scale = 1f32.min(PAINT_WIDTH as f32 / w as f32).min(PAINT_HEIGHT as f32 / h as f32);
    let (nw, nh) = (((w as f32 * scale).round() as u32).max(1), ((h as f32 * scale).round() as u32).max(1));
    let resized = if (nw, nh) != (w, h) { imageops::resize(&img, nw, nh, imageops::FilterType::Triangle) } else { img };
    let mut canvas = RgbaImage::from_pixel(PAINT_WIDTH, PAINT_HEIGHT, Rgba([255, 255, 255, 255]));
    imageops::overlay(&mut canvas, &resized, ((PAINT_WIDTH - nw) / 2) as i64, ((PAINT_HEIGHT - nh) / 2) as i64);
    let rgb = image::DynamicImage::ImageRgba8(canvas).to_rgb8();
    let mut out = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90)
        .encode_image(&rgb).map_err(|e| e.to_string())?;
    if out.len() > MAX_IMAGE_LENGTH * 3 / 4 { return Err("obraz jest za duży".into()); }
    Ok(base64::engine::general_purpose::STANDARD.encode(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlight_covers_text_and_colors_keywords() {
        let text = "const s = \"a b\"; if (x) { return true }";
        let segs = highlight(text);
        // odcinki bez luk i nakładania, pokrywają cały tekst
        let mut pos = 0;
        for (a, b, _) in &segs { assert_eq!(*a, pos); pos = *b; }
        assert_eq!(pos, text.len());
        let color_of = |needle: &str| { let i = text.find(needle).unwrap(); segs.iter().find(|(a, b, _)| *a <= i && i < *b).unwrap().2 };
        assert_eq!(color_of("const"), Color32::from_rgb(0xe0, 0x4a, 0x56));
        assert_eq!(color_of("\"a b\""), Color32::from_rgb(0x61, 0xaf, 0xef));
        assert_eq!(color_of("return"), Color32::from_rgb(0x93, 0x55, 0xa7));
        assert_eq!(color_of("s ="), theme::TEXT);
    }

    fn doc(text: &str) -> TextDoc {
        TextDoc { text: text.into(), base: text.into(), ver: 0, inflight: None, token: 0, uid: 42 }
    }

    fn frame(ctx: &Context, events: Vec<egui::Event>, d: &mut TextDoc) -> bool {
        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(600.0, 400.0)));
        raw.events = events;
        let mut changed = false;
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| { changed |= show_text_editor(ui, d); });
        });
        changed
    }

    #[test]
    fn editor_accepts_typing_and_keeps_cursor_on_remote_edit() {
        let ctx = Context::default();
        let mut d = doc("");
        frame(&ctx, vec![], &mut d);
        ctx.memory_mut(|m| m.request_focus(Id::new(("txt", 42u64))));
        frame(&ctx, vec![], &mut d);
        let changed = frame(&ctx, vec![egui::Event::Text("const x = 1".into())], &mut d);
        assert!(changed, "zmiana lokalna musi być wykryta (to uruchamia wysyłkę OT)");
        assert_eq!(d.text, "const x = 1");

        // kursor stoi na końcu; zdalna osoba wstawia tekst na początku
        let op = Op { from: 0, to: 0, text: ">> ".into() };
        let new_text = ot::apply_op(&d.text, &op);
        App::apply_text_to_editor(&ctx, &mut d, new_text, Some(&op));
        assert_eq!(d.text, ">> const x = 1");
        let st = egui::TextEdit::load_state(&ctx, Id::new(("txt", 42u64))).unwrap();
        let r = st.cursor.char_range().unwrap();
        assert_eq!(r.primary.index, ">> const x = 1".chars().count(), "kursor musi przesunąć się razem z tekstem");

        // dalsze pisanie trafia na końcu, nie na początku
        frame(&ctx, vec![], &mut d);
        frame(&ctx, vec![egui::Event::Text("0".into())], &mut d);
        assert_eq!(d.text, ">> const x = 10");
    }

    #[test]
    fn highlight_unicode_safe() {
        let t = "zażółć \"gęślą\" jaźń if";
        let s = highlight(t);
        assert_eq!(s.last().unwrap().1, t.len());
    }

    #[test]
    fn background_roundtrip() {
        let mut img = image::RgbaImage::new(100, 50);
        for p in img.pixels_mut() { *p = image::Rgba([10, 200, 30, 255]); }
        let mut png = vec![];
        img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let b64 = image_to_background(&png).unwrap();
        let data = PaintData { strokes: vec![], background: b64 };
        let out = paint::render_png(&data).unwrap();
        let decoded = image::load_from_memory(&out).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (PAINT_WIDTH, PAINT_HEIGHT));
    }
}
