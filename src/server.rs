//! Serwer sesji LAN (port `server/server.js`): axum + WebSocket, stan plików w pamięci,
//! zapis debounced do `workspace.json`, transformacja OT dla tekstu.
use crate::model::*;
use crate::ot::{self, Op};
use crate::protocol::*;
use axum::{
    extract::{ws::{Message, WebSocket, WebSocketUpgrade}, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use tokio::sync::broadcast;

#[derive(Clone, Debug)]
pub struct ServerConfig {
    pub port: u16,
    /// Pusty = brak PIN-u.
    pub pin: String,
    pub data_dir: PathBuf,
}

impl ServerConfig {
    /// Jak w Electronie: PORT, ACCESS_PIN i DATA_DIR z zmiennych środowiskowych.
    pub fn from_env() -> Self {
        Self {
            port: std::env::var("PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(3000),
            pin: std::env::var("ACCESS_PIN").unwrap_or_default(),
            data_dir: std::env::var("DATA_DIR").map(PathBuf::from).unwrap_or_else(|_| default_data_dir()),
        }
    }
}

/// Ten sam katalog co w wersji Electron (`%APPDATA%/splitscreen-workspace/data`),
/// więc istniejący `workspace.json` zostanie wczytany.
pub fn default_data_dir() -> PathBuf {
    dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("splitscreen-workspace").join("data")
}

enum Entry {
    Text { content: String, version: u64, log: VecDeque<Op> },
    Graph { content: String },
    Paint { strokes: Vec<Stroke>, background: String },
}

impl Entry {
    fn new(name: &str, initial: Initial) -> Entry {
        match kind_from_name(name) {
            FileKind::Paint => Entry::Paint { strokes: initial.strokes, background: initial.background },
            FileKind::Graph => Entry::Graph { content: initial.content },
            FileKind::Text => Entry::Text { content: initial.content, version: initial.version, log: VecDeque::new() },
        }
    }

    fn public(&self, name: &str) -> FileInfo {
        let mut f = FileInfo { file_name: name.into(), kind: FileKind::Text, content: None, version: None, strokes: None, background: None };
        match self {
            Entry::Paint { strokes, background } => {
                f.kind = FileKind::Paint;
                f.strokes = Some(strokes.clone());
                f.background = Some(background.clone());
            }
            Entry::Graph { content } => {
                f.kind = FileKind::Graph;
                f.content = Some(content.clone());
                f.version = Some(0);
            }
            Entry::Text { content, version, .. } => {
                f.content = Some(content.clone());
                f.version = Some(*version);
            }
        }
        f
    }
}

#[derive(Default)]
struct Initial {
    content: String,
    version: u64,
    strokes: Vec<Stroke>,
    background: String,
}

#[derive(Serialize, Deserialize)]
struct DiskData {
    version: u32,
    files: Vec<DiskItem>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct DiskItem {
    file_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    content: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    version: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    strokes: Option<Vec<Stroke>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    background: Option<String>,
}

/// Wszystko, co wychodzi z serwera, przechodzi przez jeden uporządkowany kanał:
/// dzięki temu klient zawsze widzi cudze operacje (wersja N) przed własnym ackiem (wersja N+1).
#[derive(Clone)]
struct Envelope {
    origin: u64,
    /// `Some(id)` = wiadomość tylko dla jednego połączenia, `None` = dla wszystkich poza `origin`
    to: Option<u64>,
    msg: ServerMsg,
}

pub struct Shared {
    files: Mutex<IndexMap<String, Entry>>,
    tx: broadcast::Sender<Envelope>,
    pin: String,
    data_file: PathBuf,
    save_pending: AtomicBool,
    next_conn: AtomicU64,
}

#[derive(Clone)]
pub struct ServerHandle {
    pub shared: Arc<Shared>,
    pub port: u16,
}

impl ServerHandle {
    /// Natychmiastowy zapis (wołany przy zamknięciu aplikacji).
    pub fn save_now(&self) {
        self.shared.save_now();
    }
}

impl Shared {
    fn new(cfg: &ServerConfig) -> Arc<Self> {
        let (tx, _) = broadcast::channel(4096);
        let s = Arc::new(Shared {
            files: Mutex::new(IndexMap::new()),
            tx,
            pin: cfg.pin.clone(),
            data_file: cfg.data_dir.join("workspace.json"),
            save_pending: AtomicBool::new(false),
            next_conn: AtomicU64::new(1),
        });
        s.load_from_disk();
        s
    }

    fn load_from_disk(&self) {
        let Ok(raw) = std::fs::read_to_string(&self.data_file) else { return };
        let data: DiskData = match serde_json::from_str(&raw) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("Nie udało się wczytać zapisanego stanu: {e}");
                return;
            }
        };
        let mut files = self.files.lock().unwrap();
        for item in data.files {
            if !is_valid_name(&item.file_name) || files.contains_key(&item.file_name) {
                continue;
            }
            let initial = Initial {
                content: item.content.unwrap_or_default(),
                version: item.version.unwrap_or(0),
                strokes: item.strokes.unwrap_or_default(),
                // stary format Electrona trzymał data URL – normalizujemy do czystego base64
                background: strip_data_url(&item.background.unwrap_or_default()).to_string(),
            };
            let entry = Entry::new(&item.file_name, initial);
            files.insert(item.file_name, entry);
        }
        println!("Wczytano {} plik(ów) z {}", files.len(), self.data_file.display());
    }

    fn save_now(&self) {
        let items: Vec<DiskItem> = {
            let files = self.files.lock().unwrap();
            files
                .iter()
                .map(|(name, e)| {
                    let p = e.public(name);
                    DiskItem { file_name: p.file_name, content: p.content, version: p.version, strokes: p.strokes, background: p.background }
                })
                .collect()
        };
        let data = DiskData { version: 1, files: items };
        let res = (|| -> std::io::Result<()> {
            if let Some(dir) = self.data_file.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let tmp = self.data_file.with_extension("json.tmp");
            std::fs::write(&tmp, serde_json::to_vec(&data).unwrap())?;
            std::fs::rename(&tmp, &self.data_file)
        })();
        if let Err(e) = res {
            eprintln!("Nie udało się zapisać stanu: {e}");
        }
    }

    fn schedule_save(self: &Arc<Self>) {
        if self.save_pending.swap(true, Ordering::SeqCst) {
            return;
        }
        let me = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(1)).await;
            me.save_pending.store(false, Ordering::SeqCst);
            let me2 = me.clone();
            let _ = tokio::task::spawn_blocking(move || me2.save_now()).await;
        });
    }

    fn broadcast(&self, origin: u64, msg: ServerMsg) {
        let _ = self.tx.send(Envelope { origin, to: None, msg });
    }

    fn reply(&self, to: u64, msg: ServerMsg) {
        let _ = self.tx.send(Envelope { origin: to, to: Some(to), msg });
    }

    fn files_state(&self) -> ServerMsg {
        let files = self.files.lock().unwrap();
        ServerMsg::FilesState { files: files.iter().map(|(n, e)| e.public(n)).collect() }
    }

    /// Obsługa jednej wiadomości klienta; odpowiedzi trafiają do kolejki w tej samej kolejności
    /// co rozgłoszenia.
    fn handle(self: &Arc<Self>, conn: u64, msg: ClientMsg) {
        match msg {
            ClientMsg::OpenFile { req, file_name, content, background } => {
                let mut files = self.files.lock().unwrap();
                if !is_valid_name(&file_name) || files.len() >= MAX_FILES {
                    return self.reply(conn, ServerMsg::OpenReply { req, file: None });
                }
                let name = unique_name(&file_name, |n| files.contains_key(n));
                let mut initial = Initial::default();
                match kind_from_name(&name) {
                    FileKind::Text => {
                        if let Some(c) = content.filter(|c| c.len() <= MAX_TEXT_LENGTH) { initial.content = c; }
                    }
                    FileKind::Graph => {
                        if let Some(c) = content.filter(|c| c.len() <= MAX_GRAPH_LENGTH) { initial.content = c; }
                    }
                    FileKind::Paint => {
                        if let Some(b) = background.filter(|b| b.len() <= MAX_IMAGE_LENGTH) {
                            initial.background = strip_data_url(&b).to_string();
                        }
                    }
                }
                let entry = Entry::new(&name, initial);
                let info = entry.public(&name);
                files.insert(name, entry);
                drop(files);
                self.schedule_save();
                self.broadcast(conn, ServerMsg::FileAdded { file: info.clone() });
                self.reply(conn, ServerMsg::OpenReply { req, file: Some(info) });
            }

            ClientMsg::TextOp { file_name, base_version, op, token } => {
                let ack = |result| self.reply(conn, ServerMsg::TextAck { file_name: file_name.clone(), token, result });
                let mut files = self.files.lock().unwrap();
                let Some(Entry::Text { content, version, log }) = files.get_mut(&file_name) else {
                    return ack(AckResult::Error);
                };
                let resync = |content: &String, version: u64| AckResult::Resync { content: content.clone(), version };

                if base_version > *version || (*version - base_version) as usize > log.len() {
                    return ack(resync(content, *version));
                }
                let missed = (*version - base_version) as usize;
                let mut op = op;
                for earlier in log.iter().skip(log.len() - missed) {
                    op = ot::transform_op(&op, earlier, true);
                }
                let len = content.chars().count();
                if !ot::is_valid_op(&op, len) {
                    return ack(resync(content, *version));
                }
                let new_len = len - (op.to - op.from) + op.text.chars().count();
                if new_len > MAX_TEXT_LENGTH {
                    return ack(AckResult::Error);
                }
                *content = ot::apply_op(content, &op);
                *version += 1;
                log.push_back(op.clone());
                if log.len() > MAX_OP_LOG {
                    log.pop_front();
                }
                let v = *version;
                // rozgłoszenie i ack kolejkujemy pod blokadą stanu – kolejność = kolejność wersji
                self.broadcast(conn, ServerMsg::TextOp { file_name: file_name.clone(), op, version: v });
                ack(AckResult::Ok { version: v });
                drop(files);
                self.schedule_save();
            }

            ClientMsg::TextStateRequest { file_name } => {
                let files = self.files.lock().unwrap();
                if let Some(Entry::Text { content, version, .. }) = files.get(&file_name) {
                    self.reply(conn, ServerMsg::TextState { file_name, content: content.clone(), version: *version });
                }
            }

            ClientMsg::PaintPart { file_name, stroke } => {
                let files = self.files.lock().unwrap();
                if !matches!(files.get(&file_name), Some(Entry::Paint { .. })) { return; }
                drop(files);
                if let Some(stroke) = clean_stroke(&stroke) {
                    self.broadcast(conn, ServerMsg::PaintPart { file_name, stroke });
                }
            }

            ClientMsg::PaintStroke { file_name, stroke } => {
                let mut files = self.files.lock().unwrap();
                let Some(Entry::Paint { strokes, .. }) = files.get_mut(&file_name) else { return };
                if strokes.len() >= MAX_STROKES_PER_FILE { return; }
                let Some(stroke) = clean_stroke(&stroke) else { return };
                strokes.push(stroke.clone());
                drop(files);
                self.broadcast(conn, ServerMsg::PaintStroke { file_name, stroke });
                self.schedule_save();
            }

            ClientMsg::GraphContentChange { file_name, content } => {
                if content.len() > MAX_GRAPH_LENGTH { return; }
                let mut files = self.files.lock().unwrap();
                let Some(Entry::Graph { content: c }) = files.get_mut(&file_name) else { return };
                *c = content.clone();
                drop(files);
                self.broadcast(conn, ServerMsg::GraphContentChange { file_name, content });
                self.schedule_save();
            }

            ClientMsg::RenameFile { req, old_name, new_name } => {
                let mut files = self.files.lock().unwrap();
                let ok = is_valid_name(&new_name)
                    && files.contains_key(&old_name)
                    && !files.contains_key(&new_name)
                    && kind_from_name(&new_name) == kind_from_name(&old_name);
                if ok {
                    // jak w JS: set(new) + delete(old) – plik trafia na koniec kolejności
                    let entry = files.shift_remove(&old_name).unwrap();
                    files.insert(new_name.clone(), entry);
                    drop(files);
                    self.schedule_save();
                    self.broadcast(conn, ServerMsg::FileRenamed { old_name, new_name });
                }
                self.reply(conn, ServerMsg::RenameReply { req, ok });
            }

            ClientMsg::DeleteFile { file_name } => {
                let removed = self.files.lock().unwrap().shift_remove(&file_name).is_some();
                if removed {
                    self.schedule_save();
                    self.broadcast(conn, ServerMsg::FileDeleted { file_name });
                }
            }
        }
    }
}

#[derive(Deserialize)]
struct WsQuery {
    pin: Option<String>,
}

async fn ws_route(State(sh): State<Arc<Shared>>, Query(q): Query<WsQuery>, ws: WebSocketUpgrade) -> Response {
    if !sh.pin.is_empty() && q.pin.as_deref() != Some(sh.pin.as_str()) {
        return (StatusCode::UNAUTHORIZED, "bad-pin").into_response();
    }
    ws.max_message_size(MAX_MESSAGE_BYTES)
        .max_frame_size(MAX_MESSAGE_BYTES)
        .on_upgrade(move |socket| connection(sh, socket))
}

async fn send(socket: &mut WebSocket, msg: &ServerMsg) -> bool {
    match serde_json::to_string(msg) {
        Ok(text) => socket.send(Message::Text(text.into())).await.is_ok(),
        Err(_) => true,
    }
}

async fn connection(sh: Arc<Shared>, mut socket: WebSocket) {
    let id = sh.next_conn.fetch_add(1, Ordering::SeqCst);
    println!("New client connected: {id}");
    let mut rx = sh.tx.subscribe();

    if !send(&mut socket, &sh.files_state()).await {
        return;
    }
    loop {
        tokio::select! {
            incoming = socket.recv() => {
                let Some(Ok(frame)) = incoming else { break };
                let text = match frame {
                    Message::Text(t) => t,
                    Message::Close(_) => break,
                    _ => continue,
                };
                // błędny komunikat nie może zatrzymać serwera
                let Ok(msg) = serde_json::from_str::<ClientMsg>(&text) else { continue };
                let sh2 = sh.clone();
                tokio::task::block_in_place(|| sh2.handle(id, msg));
            }
            bc = rx.recv() => {
                match bc {
                    Ok(env) => {
                        let mine = match env.to { Some(t) => t == id, None => env.origin != id };
                        if mine && !send(&mut socket, &env.msg).await { break; }
                    }
                    // klient zbyt wolny: wysyłamy pełny stan, serwer jest źródłem prawdy
                    Err(broadcast::error::RecvError::Lagged(_)) => {
                        if !send(&mut socket, &sh.files_state()).await { break; }
                    }
                    Err(_) => break,
                }
            }
        }
    }
    println!("Client disconnected: {id}");
}

/// Uruchamia serwer w bieżącym runtime Tokio i zwraca uchwyt.
pub async fn start(cfg: ServerConfig) -> anyhow::Result<ServerHandle> {
    let shared = Shared::new(&cfg);
    let app = Router::new()
        .route("/", get(|| async { "Splitscreen Workspace server" }))
        .route("/ws", get(ws_route))
        .with_state(shared.clone());
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", cfg.port)).await?;
    let port = listener.local_addr()?.port();
    println!("LAN Server running on port {port}{}", if cfg.pin.is_empty() { "" } else { " (wymagany PIN)" });
    tokio::spawn(async move {
        if let Err(e) = axum::serve(listener, app).await {
            eprintln!("Błąd serwera: {e}");
        }
    });
    Ok(ServerHandle { shared, port })
}
