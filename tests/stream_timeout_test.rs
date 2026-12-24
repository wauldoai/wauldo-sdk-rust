//! Streams are not cut by the 120 s request timeout, a silent one fails, and
//! dropping the receiver of `chat_stream` closes its connection.
//!
//! Each test runs on a paused tokio clock against a raw SSE server in the
//! same runtime: minutes of server time pass instantly, and the server
//! sends a keep-alive every 15 s, as the real one does.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::Instant;
use wauldo::{AgentsClient, AgentsError, ChatMessage, ChatRequest, Error, HttpClient, HttpConfig};

const KEEP_ALIVE: Duration = Duration::from_secs(15);

/// What the fake server sends after the response head.
enum Body {
    /// `first`, then `beats` keep-alives 15 s apart, then `last`, then close.
    Long {
        first: String,
        beats: u32,
        last: String,
    },
    /// `first`, then nothing, connection held open.
    Silent { first: String },
    /// No response at all: the request is read and never answered.
    NoResponse,
}

/// Serves one connection with `body`; returns the base URL.
async fn serve_once(body: Body) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.expect("accept");
        read_request(&mut sock).await;
        if !matches!(body, Body::NoResponse) {
            let head = "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\n\
                        cache-control: no-cache\r\nconnection: close\r\n\r\n";
            sock.write_all(head.as_bytes()).await.expect("head");
        }
        match body {
            Body::Long { first, beats, last } => {
                sock.write_all(first.as_bytes()).await.expect("first");
                for _ in 0..beats {
                    tokio::time::sleep(KEEP_ALIVE).await;
                    sock.write_all(b": keep-alive\n\n").await.expect("beat");
                }
                sock.write_all(last.as_bytes()).await.expect("last");
                sock.shutdown().await.expect("shutdown");
            }
            Body::Silent { first } => {
                sock.write_all(first.as_bytes()).await.expect("first");
                std::future::pending::<()>().await;
            }
            Body::NoResponse => std::future::pending::<()>().await,
        }
    });
    format!("http://{addr}")
}

/// Reads the request head and its `content-length` body, so that closing
/// the socket afterwards sends a clean FIN, not a reset.
async fn read_request(sock: &mut TcpStream) {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        let n = sock.read(&mut chunk).await.expect("read request");
        assert!(n > 0, "client closed before sending a request");
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_lowercase();
    let len: usize = head
        .lines()
        .find_map(|l| l.strip_prefix("content-length:"))
        .map(|v| v.trim().parse().expect("content-length"))
        .unwrap_or(0);
    while buf.len() < head_end + len {
        let n = sock.read(&mut chunk).await.expect("read body");
        assert!(n > 0, "client closed mid-body");
        buf.extend_from_slice(&chunk[..n]);
    }
}

fn content_frame(text: &str) -> String {
    let ev = serde_json::json!({"id": "c1", "choices": [{"delta": {"content": text}}]});
    format!("data: {ev}\n\n")
}

fn chat_request() -> ChatRequest {
    ChatRequest::new("auto", vec![ChatMessage::user("hi")])
}

#[tokio::test(start_paused = true)]
async fn test_chat_stream_longer_than_120s_is_not_cut() {
    let url = serve_once(Body::Long {
        first: content_frame("Hello"),
        beats: 10,
        last: content_frame(" world") + "data: [DONE]\n\n",
    })
    .await;
    let start = Instant::now();
    let client = HttpClient::new(HttpConfig::new(url)).expect("client");
    let mut rx = client.chat_stream(chat_request()).await.expect("open");
    let mut text = String::new();
    while let Some(piece) = rx.recv().await {
        text.push_str(&piece.expect("no error on a live stream"));
    }
    assert_eq!(text, "Hello world");
    assert!(
        start.elapsed() >= Duration::from_secs(150),
        "{:?}",
        start.elapsed()
    );
}

#[tokio::test(start_paused = true)]
async fn test_chat_stream_silent_server_yields_timeout_error() {
    let url = serve_once(Body::Silent {
        first: content_frame("Hello"),
    })
    .await;
    let start = Instant::now();
    let client = HttpClient::new(HttpConfig::new(url)).expect("client");
    let mut rx = client.chat_stream(chat_request()).await.expect("open");
    assert_eq!(rx.recv().await.expect("first").expect("ok"), "Hello");
    let err = match rx.recv().await {
        Some(Err(e)) => e,
        other => panic!("expected an error, got {other:?}"),
    };
    let waited = start.elapsed();
    assert!(matches!(err, Error::Timeout(_)), "{err:?}");
    assert!(
        waited >= Duration::from_secs(45) && waited < Duration::from_secs(60),
        "{waited:?}"
    );
    assert!(rx.recv().await.is_none(), "channel closes after the error");
}

#[tokio::test(start_paused = true)]
async fn test_agents_request_unanswered_times_out_at_120s() {
    let url = serve_once(Body::NoResponse).await;
    let start = Instant::now();
    let err = AgentsClient::new(url).get_task("t1").await.unwrap_err();
    match &err {
        AgentsError::Http(e) => assert!(e.is_timeout(), "{e:?}"),
        other => panic!("expected AgentsError::Http, got {other:?}"),
    }
    let waited = start.elapsed();
    assert!(
        waited >= Duration::from_secs(120) && waited < Duration::from_secs(121),
        "{waited:?}"
    );
}

/// `chat_stream` waits this long for a byte, headers included (45 s, three
/// missed keep-alives; the constant is private to the crate).
const CHAT_IDLE: Duration = Duration::from_secs(45);

/// Serves one connection: the response head, `first`, then a keep-alive every
/// 15 s until the client closes its side. Returns the base URL and a receiver
/// told when the server saw the connection closed.
async fn serve_until_closed(first: String) -> (String, tokio::sync::oneshot::Receiver<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let (closed_tx, closed_rx) = tokio::sync::oneshot::channel();
    tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.expect("accept");
        read_request(&mut sock).await;
        let head = "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\n\
                    cache-control: no-cache\r\nconnection: close\r\n\r\n";
        sock.write_all(head.as_bytes()).await.expect("head");
        sock.write_all(first.as_bytes()).await.expect("first");
        let (mut rd, mut wr) = sock.into_split();
        let mut byte = [0u8; 1];
        loop {
            tokio::select! {
                // The client sends nothing more: a read ends only when it closes.
                _ = rd.read(&mut byte) => break,
                _ = tokio::time::sleep(KEEP_ALIVE) => {
                    if wr.write_all(b": keep-alive\n\n").await.is_err() {
                        break;
                    }
                }
            }
        }
        let _ = closed_tx.send(());
    });
    (format!("http://{addr}"), closed_rx)
}

#[tokio::test(start_paused = true)]
async fn test_chat_stream_dropped_receiver_closes_the_connection() {
    let (url, closed) = serve_until_closed(content_frame("Hello")).await;
    let client = HttpClient::new(HttpConfig::new(url)).expect("client");
    let mut rx = client.chat_stream(chat_request()).await.expect("open");
    assert_eq!(rx.recv().await.expect("first").expect("ok"), "Hello");
    let dropped = Instant::now();
    drop(rx);
    // Keep-alives alone would hold it open for ever: nothing bounds the stream
    // in total, and they never reach the channel.
    tokio::time::timeout(Duration::from_secs(120), closed)
        .await
        .expect("connection still open 120 s after the receiver was dropped")
        .expect("server task");
    assert!(dropped.elapsed() < KEEP_ALIVE, "{:?}", dropped.elapsed());
}

static HEADERS_REQUESTS: AtomicUsize = AtomicUsize::new(0);
static HEADERS_RESPONSES: AtomicUsize = AtomicUsize::new(0);
static HEADERS_ERRORS: AtomicUsize = AtomicUsize::new(0);

#[tokio::test(start_paused = true)]
async fn test_chat_stream_headers_never_sent_times_out_with_its_headers_and_hooks() {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let (head_tx, head_rx) = tokio::sync::oneshot::channel::<String>();
    tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.expect("accept");
        let mut buf = vec![0u8; 8192];
        let n = sock.read(&mut buf).await.expect("read request");
        let _ = head_tx.send(String::from_utf8_lossy(&buf[..n]).to_lowercase());
        std::future::pending::<()>().await;
    });
    let mut config = HttpConfig::new(format!("http://{addr}"))
        .with_api_key("sk-test")
        .with_header("X-Custom-Header", "custom")
        .with_timeout(5);
    config.on_request = Some(|_, _| {
        HEADERS_REQUESTS.fetch_add(1, Ordering::SeqCst);
    });
    config.on_response = Some(|_, _| {
        HEADERS_RESPONSES.fetch_add(1, Ordering::SeqCst);
    });
    config.on_error = Some(|_| {
        HEADERS_ERRORS.fetch_add(1, Ordering::SeqCst);
    });
    let client = HttpClient::new(config).expect("client");
    let start = Instant::now();
    let err = client.chat_stream(chat_request()).await.unwrap_err();
    let waited = start.elapsed();
    // The idle bound, not `timeout_secs` (5 s): the stream client has none.
    assert!(matches!(err, Error::Timeout(_)), "{err:?}");
    assert!(
        waited >= CHAT_IDLE && waited < CHAT_IDLE + Duration::from_secs(1),
        "{waited:?}"
    );
    // The stream's own client carries the default headers too.
    let head = head_rx.await.expect("request head");
    assert!(head.contains("authorization: bearer sk-test"), "{head}");
    assert!(head.contains("x-custom-header: custom"), "{head}");
    let hooks = (
        HEADERS_REQUESTS.load(Ordering::SeqCst),
        HEADERS_RESPONSES.load(Ordering::SeqCst),
        HEADERS_ERRORS.load(Ordering::SeqCst),
    );
    assert_eq!(hooks, (1, 0, 1));
}

/// A connect that never completes: a listener whose accept queue is full drops
/// further SYNs (Linux), so the client is left waiting for the handshake.
#[cfg(target_os = "linux")]
#[tokio::test(start_paused = true)]
async fn test_chat_stream_connect_never_completes_times_out_at_10s() {
    use tokio::net::TcpSocket;

    let sock = TcpSocket::new_v4().expect("socket");
    sock.bind("127.0.0.1:0".parse().unwrap()).expect("bind");
    let listener = sock.listen(1).expect("listen");
    let addr = listener.local_addr().expect("addr");
    // Nobody accepts: fill the queue until a connect hangs.
    let mut held = Vec::new();
    for _ in 0..16 {
        match tokio::time::timeout(Duration::from_secs(1), TcpStream::connect(addr)).await {
            Ok(Ok(stream)) => held.push(stream),
            _ => break,
        }
    }
    assert!(held.len() < 16, "the accept queue never filled");
    let client = HttpClient::new(HttpConfig::new(format!("http://{addr}"))).expect("client");
    let start = Instant::now();
    let err = client.chat_stream(chat_request()).await.unwrap_err();
    let waited = start.elapsed();
    assert!(matches!(err, Error::Timeout(_)), "{err:?}");
    assert!(
        waited >= Duration::from_secs(10) && waited < Duration::from_secs(11),
        "{waited:?}"
    );
    drop(listener);
}
