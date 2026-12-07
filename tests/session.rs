//! Test integracyjny: prawdziwy serwer + dwa klienty WebSocket edytują ten sam tekst
//! jednocześnie i muszą zbiec do tego samego dokumentu.
use futures_util::{SinkExt, StreamExt};
use splitscreen::{ot, protocol::*, server};
use tokio_tungstenite::{connect_async, tungstenite::Message};

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn recv(ws: &mut Ws) -> ServerMsg {
    loop {
        if let Message::Text(t) = ws.next().await.unwrap().unwrap() {
            return serde_json::from_str(&t).unwrap();
        }
    }
}
async fn send(ws: &mut Ws, m: ClientMsg) {
    ws.send(Message::Text(serde_json::to_string(&m).unwrap().into())).await.unwrap();
}

fn tmp_dir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("splitscreen-test-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

#[tokio::test(flavor = "multi_thread")]
async fn two_clients_converge_and_persist() {
    let dir = tmp_dir("a");
    let h = server::start(server::ServerConfig { port: 0, pin: String::new(), data_dir: dir.clone() }).await.unwrap();
    let url = format!("ws://127.0.0.1:{}/ws", h.port);
    let (mut a, _) = connect_async(&url).await.unwrap();
    let (mut b, _) = connect_async(&url).await.unwrap();
    assert!(matches!(recv(&mut a).await, ServerMsg::FilesState { files } if files.is_empty()));
    assert!(matches!(recv(&mut b).await, ServerMsg::FilesState { .. }));

    send(&mut a, ClientMsg::OpenFile { req: 1, file_name: "n.txt".into(), content: Some("abc".into()), background: None }).await;
    assert!(matches!(recv(&mut a).await, ServerMsg::OpenReply { file: Some(_), .. }));
    assert!(matches!(recv(&mut b).await, ServerMsg::FileAdded { .. }));

    // oba klienty wstawiają na tej samej pozycji względem wersji 0
    let op_a = ot::Op { from: 1, to: 1, text: "X".into() };
    let op_b = ot::Op { from: 1, to: 1, text: "Y".into() };
    send(&mut a, ClientMsg::TextOp { file_name: "n.txt".into(), base_version: 0, op: op_a, token: 0 }).await;
    send(&mut b, ClientMsg::TextOp { file_name: "n.txt".into(), base_version: 0, op: op_b, token: 0 }).await;

    // A: ack + zdalna operacja B; B: zdalna operacja A + ack (kolejność zależy od serwera)
    let (mut doc_a, mut doc_b) = ("abc".to_string(), "abc".to_string());
    let (mut va, mut vb) = (0, 0);
    let mut inflight_a = Some(ot::Op { from: 1, to: 1, text: "X".into() });
    let mut inflight_b = Some(ot::Op { from: 1, to: 1, text: "Y".into() });
    doc_a = ot::apply_op(&doc_a, inflight_a.as_ref().unwrap());
    doc_b = ot::apply_op(&doc_b, inflight_b.as_ref().unwrap());
    for _ in 0..2 {
        match recv(&mut a).await {
            ServerMsg::TextAck { result: AckResult::Ok { version }, .. } => { va = version; inflight_a = None; }
            ServerMsg::TextOp { op, version, .. } => {
                assert_eq!(version, va + 1, "A: luka w wersjach (naruszona kolejność wiadomości)");
                // zdalna op względem naszej niepotwierdzonej – dokładnie jak w kliencie
                let r = match &inflight_a { Some(i) => ot::transform_op(&op, i, false), None => op.clone() };
                if let Some(i) = inflight_a.take() { inflight_a = Some(ot::transform_op(&i, &op, true)); }
                doc_a = ot::apply_op(&doc_a, &r);
                va = version;
            }
            m => panic!("A: {m:?}"),
        }
        match recv(&mut b).await {
            ServerMsg::TextAck { result: AckResult::Ok { version }, .. } => { vb = version; inflight_b = None; }
            ServerMsg::TextOp { op, version, .. } => {
                assert_eq!(version, vb + 1, "B: luka w wersjach (naruszona kolejność wiadomości)");
                let r = match &inflight_b { Some(i) => ot::transform_op(&op, i, false), None => op.clone() };
                if let Some(i) = inflight_b.take() { inflight_b = Some(ot::transform_op(&i, &op, true)); }
                doc_b = ot::apply_op(&doc_b, &r);
                vb = version;
            }
            m => panic!("B: {m:?}"),
        }
    }
    let _ = (inflight_a, inflight_b);
    assert_eq!((va, vb), (2, 2));
    assert_eq!(doc_a, doc_b, "klienty muszą zbiec do tego samego tekstu");
    assert_eq!(doc_a.len(), 5);

    // zapis na dysk (debounce 1 s) i ponowne wczytanie przez nowy serwer
    h.save_now();
    let h2 = server::start(server::ServerConfig { port: 0, pin: String::new(), data_dir: dir.clone() }).await.unwrap();
    let (mut c, _) = connect_async(format!("ws://127.0.0.1:{}/ws", h2.port)).await.unwrap();
    match recv(&mut c).await {
        ServerMsg::FilesState { files } => {
            assert_eq!(files.len(), 1);
            assert_eq!(files[0].content.as_deref(), Some(doc_a.as_str()));
        }
        m => panic!("{m:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn pin_is_enforced_and_stale_version_resyncs() {
    let dir = tmp_dir("b");
    let h = server::start(server::ServerConfig { port: 0, pin: "1234".into(), data_dir: dir }).await.unwrap();
    let base = format!("ws://127.0.0.1:{}/ws", h.port);
    assert!(connect_async(&base).await.is_err());
    assert!(connect_async(format!("{base}?pin=0000")).await.is_err());
    let (mut a, _) = connect_async(format!("{base}?pin=1234")).await.unwrap();
    let _ = recv(&mut a).await;
    send(&mut a, ClientMsg::OpenFile { req: 1, file_name: "bad/name".into(), content: None, background: None }).await;
    assert!(matches!(recv(&mut a).await, ServerMsg::OpenReply { file: None, .. }));
    send(&mut a, ClientMsg::OpenFile { req: 2, file_name: "t.txt".into(), content: Some("hi".into()), background: None }).await;
    let _ = recv(&mut a).await;
    // wersja z przyszłości => resync
    send(&mut a, ClientMsg::TextOp { file_name: "t.txt".into(), base_version: 99, op: ot::Op { from: 0, to: 0, text: "x".into() }, token: 7 }).await;
    match recv(&mut a).await {
        ServerMsg::TextAck { token: 7, result: AckResult::Resync { content, version }, .. } => {
            assert_eq!((content.as_str(), version), ("hi", 0));
        }
        m => panic!("{m:?}"),
    }
}
