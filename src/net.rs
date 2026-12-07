//! Klient sieciowy: osobny wątek z runtime Tokio, komunikacja z GUI przez kanały.
use crate::protocol::{ClientMsg, ServerMsg};
use futures_util::{SinkExt, StreamExt};
use std::sync::mpsc as std_mpsc;
use std::time::Duration;
use tokio::sync::mpsc as tokio_mpsc;
use tokio_tungstenite::tungstenite::{self, Message};

pub enum NetCommand {
    Connect { host_port: String, pin: String },
    Send(ClientMsg),
}

#[derive(Debug)]
pub enum NetEvent {
    Connected,
    Disconnected,
    BadPin,
    Failed(String),
    Msg(Box<ServerMsg>),
}

/// Zamienia wpis użytkownika ("192.168.1.15", "host:3000", "http://host") na adres WebSocket.
pub fn ws_url(input: &str, pin: &str) -> Result<String, String> {
    let mut raw = input.trim().to_string();
    if raw.is_empty() {
        return Err("Wpisz IP Hosta (np. 192.168.1.15:3000)".into());
    }
    for p in ["http://", "https://", "ws://", "wss://"] {
        if let Some(rest) = raw.strip_prefix(p) {
            raw = rest.to_string();
            break;
        }
    }
    let raw = raw.trim_end_matches('/');
    let host_port = if raw.rsplit_once(':').is_some_and(|(_, p)| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())) {
        raw.to_string()
    } else {
        format!("{raw}:3000")
    };
    let mut url = url::Url::parse(&format!("ws://{host_port}/ws")).map_err(|e| e.to_string())?;
    if !pin.is_empty() {
        url.query_pairs_mut().append_pair("pin", pin);
    }
    Ok(url.to_string())
}

pub fn is_local(input: &str) -> bool {
    let s = input.trim().trim_start_matches("ws://").trim_start_matches("http://");
    s.starts_with("localhost") || s.starts_with("127.0.0.1") || s.starts_with("[::1]")
}

pub struct NetHandle {
    cmd_tx: tokio_mpsc::UnboundedSender<NetCommand>,
    pub events: std_mpsc::Receiver<NetEvent>,
}

impl NetHandle {
    pub fn connect(&self, host_port: &str, pin: &str) {
        let _ = self.cmd_tx.send(NetCommand::Connect { host_port: host_port.into(), pin: pin.into() });
    }
    pub fn send(&self, msg: ClientMsg) {
        let _ = self.cmd_tx.send(NetCommand::Send(msg));
    }
}

/// Uruchamia wątek sieciowy. `wake` budzi GUI po każdym zdarzeniu.
pub fn spawn(wake: impl Fn() + Send + Sync + 'static) -> NetHandle {
    let (cmd_tx, cmd_rx) = tokio_mpsc::unbounded_channel();
    let (ev_tx, ev_rx) = std_mpsc::channel();
    std::thread::Builder::new()
        .name("net".into())
        .spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
            rt.block_on(run(cmd_rx, ev_tx, wake));
        })
        .expect("nie można uruchomić wątku sieci");
    NetHandle { cmd_tx, events: ev_rx }
}

struct Target {
    url: String,
}

async fn run(
    mut cmd_rx: tokio_mpsc::UnboundedReceiver<NetCommand>,
    ev_tx: std_mpsc::Sender<NetEvent>,
    wake: impl Fn() + Send + Sync + 'static,
) {
    let emit = |e: NetEvent| {
        let _ = ev_tx.send(e);
        wake();
    };
    let mut target: Option<Target> = None;

    'outer: loop {
        // czekamy na cel połączenia
        let t = match target.take() {
            Some(t) => t,
            None => loop {
                match cmd_rx.recv().await {
                    Some(NetCommand::Connect { host_port, pin }) => match ws_url(&host_port, &pin) {
                        Ok(url) => break Target { url },
                        Err(e) => emit(NetEvent::Failed(e)),
                    },
                    Some(NetCommand::Send(_)) => {} // brak połączenia – wiadomość przepada
                    None => return,
                }
            },
        };

        let mut attempts = 0u32;
        loop {
            let connect = tokio::time::timeout(Duration::from_secs(5), tokio_tungstenite::connect_async_with_config(
                t.url.as_str(),
                Some(tungstenite::protocol::WebSocketConfig::default()
                    .max_message_size(Some(crate::model::MAX_MESSAGE_BYTES))
                    .max_frame_size(Some(crate::model::MAX_MESSAGE_BYTES))),
                false,
            ));
            match connect.await {
                Ok(Ok((ws, _))) => {
                    attempts = 0;
                    emit(NetEvent::Connected);
                    let (mut sink, mut stream) = ws.split();
                    loop {
                        tokio::select! {
                            cmd = cmd_rx.recv() => match cmd {
                                None => return,
                                Some(NetCommand::Send(m)) => {
                                    if let Ok(text) = serde_json::to_string(&m) {
                                        if sink.send(Message::Text(text.into())).await.is_err() { break; }
                                    }
                                }
                                Some(NetCommand::Connect { host_port, pin }) => {
                                    emit(NetEvent::Disconnected);
                                    match ws_url(&host_port, &pin) {
                                        Ok(url) => { target = Some(Target { url }); continue 'outer; }
                                        Err(e) => { emit(NetEvent::Failed(e)); continue 'outer; }
                                    }
                                }
                            },
                            frame = stream.next() => match frame {
                                Some(Ok(Message::Text(text))) => {
                                    if let Ok(msg) = serde_json::from_str::<ServerMsg>(&text) {
                                        emit(NetEvent::Msg(Box::new(msg)));
                                    }
                                }
                                Some(Ok(Message::Ping(p))) => { let _ = sink.send(Message::Pong(p)).await; }
                                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                                _ => {}
                            }
                        }
                    }
                    emit(NetEvent::Disconnected);
                }
                Ok(Err(tungstenite::Error::Http(resp))) if resp.status() == 401 => {
                    emit(NetEvent::BadPin);
                    continue 'outer; // czekamy na nową komendę (z PIN-em)
                }
                Ok(Err(_)) | Err(_) => {}
            }

            attempts += 1;
            if attempts >= 10 {
                emit(NetEvent::Failed("Błąd połączenia".into()));
                break; // jak reconnectionAttempts: 10 – czekamy na nową komendę
            }
            // ponawianie z rosnącym opóźnieniem (1 s … 5 s); nowa komenda przerywa czekanie
            let delay = Duration::from_millis((1000 * attempts as u64).min(5000));
            tokio::select! {
                _ = tokio::time::sleep(delay) => {}
                cmd = cmd_rx.recv() => match cmd {
                    None => return,
                    Some(NetCommand::Connect { host_port, pin }) => {
                        if let Ok(url) = ws_url(&host_port, &pin) { target = Some(Target { url }); }
                        continue 'outer;
                    }
                    Some(NetCommand::Send(_)) => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn urls() {
        assert_eq!(ws_url("192.168.1.15", "").unwrap(), "ws://192.168.1.15:3000/ws");
        assert_eq!(ws_url("http://10.0.0.2:4000/", "").unwrap(), "ws://10.0.0.2:4000/ws");
        assert_eq!(ws_url("host", "a b").unwrap(), "ws://host:3000/ws?pin=a+b");
        assert!(ws_url("  ", "").is_err());
        assert!(is_local("localhost:3000") && is_local("http://127.0.0.1:3000") && !is_local("192.168.1.1"));
    }
}
