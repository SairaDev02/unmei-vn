use super::key_check::{check_endpoint, key_check_request, send_key_check};
use super::*;
use crate::content::{Criteria, Fallback, QuestionType};
use crate::decision::{KeyCheck, KeyVerdict, KEY_ENDPOINT};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

const DUMMY_KEY: &str = "sk-dummy-117-credential";

fn decision_config() -> DecisionConfig {
    DecisionConfig {
        question_type: QuestionType::Choice,
        instructions: "q".to_string(),
        state_keys: Vec::new(),
        criteria: Criteria::Choice(HashMap::from([("cold".to_string(), "guarded".to_string())])),
        fallback: Fallback::Action("cold".to_string()),
    }
}

/// The relevant client/configuration representations must not render the
/// dummy key, the credential-bearing endpoint or the HTTP internals.
#[test]
fn debug_is_opaque_for_both_clients() {
    let client = DecisionsClient::new("http://127.0.0.1:9/decisions?token=DUMMY", DUMMY_KEY);
    let rendered = format!("{client:?}");
    assert!(rendered.contains("DecisionsClient"), "{rendered}");
    assert!(!rendered.contains(DUMMY_KEY), "{rendered}");
    assert!(!rendered.contains("127.0.0.1"), "{rendered}");
    assert!(!rendered.contains("token"), "{rendered}");

    let rendered = format!("{:?}", HttpKeyCheck::new());
    assert!(rendered.contains("HttpKeyCheck"), "{rendered}");
    assert!(!rendered.contains("reqwest"), "{rendered}");
}

/// Both clients build their Authorization header through `bearer_auth`, so
/// the typed value is marked sensitive rather than renderable.
#[test]
fn bearer_headers_are_constructed_sensitive() {
    let http = reqwest::Client::new();
    let request = build_decision_request("m", "q", &decision_config(), &HashMap::new());
    let built = decision_request(&http, "http://127.0.0.1:9/decisions", DUMMY_KEY, &request)
        .build()
        .expect("builds");
    assert!(
        built.headers()[reqwest::header::AUTHORIZATION].is_sensitive(),
        "decision bearer header must be sensitive"
    );

    let built = key_check_request(&http, "http://127.0.0.1:9/key", DUMMY_KEY)
        .build()
        .expect("builds");
    assert!(
        built.headers()[reqwest::header::AUTHORIZATION].is_sensitive(),
        "key-check bearer header must be sensitive"
    );
}

/// Read one complete HTTP/1.1 request: headers, then exactly
/// `Content-Length` bytes of body.
fn read_full_request(stream: &mut std::net::TcpStream) {
    let mut raw = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => raw.extend_from_slice(&chunk[..n]),
        }
        let Some(body_start) = raw
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .map(|headers_end| headers_end + 4)
        else {
            continue;
        };
        let head = String::from_utf8_lossy(&raw[..body_start]).to_ascii_lowercase();
        let body_len = head
            .lines()
            .find_map(|line| line.strip_prefix("content-length:"))
            .and_then(|value| value.trim().parse::<usize>().ok())
            .unwrap_or(0);
        if raw.len() >= body_start + body_len {
            break;
        }
    }
}

/// The key-check client never follows a `3xx`: the fixed status mapping is
/// the whole exchange, and the reflected `Location`/body are never read.
///
/// This is the **direct** `send_key_check` proof. The production key-check
/// URL is fixed and not overridable, so `HttpKeyCheck` has no
/// app-subscriber loopback seam, and Monitor's real-sink TRACE proof is
/// deliberately **not** claimed for it; no endpoint-injection
/// feature is added to manufacture one.
#[tokio::test]
async fn key_check_does_not_follow_redirects() {
    for status_line in [
        "301 Moved Permanently",
        "302 Found",
        "307 Temporary Redirect",
        "308 Permanent Redirect",
    ] {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let addr = listener.local_addr().expect("local addr");
        let count = Arc::new(AtomicUsize::new(0));
        let count2 = Arc::clone(&count);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                count2.fetch_add(1, Ordering::SeqCst);
                read_full_request(&mut stream);
                let location = format!("http://{DUMMY_KEY}@{addr}/next?k={DUMMY_KEY}");
                let body = format!("reflects {DUMMY_KEY}");
                let response = format!(
                    "HTTP/1.1 {status_line}\r\nLocation: {location}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes());
                let _ = stream.flush();
            }
        });

        let checker = HttpKeyCheck::new();
        let verdict = send_key_check(
            checker.http.clone(),
            &format!("http://{addr}/key"),
            DUMMY_KEY.to_string(),
        )
        .await;
        assert_eq!(verdict, KeyVerdict::Unreachable, "{status_line}");
        // A follow would land back on this same listener and bump the count.
        assert_eq!(count.load(Ordering::SeqCst), 1, "{status_line}");
    }
}

/// A loopback listener that counts connections, so a test can prove nothing
/// was sent.
fn counting_listener() -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let addr = listener.local_addr().expect("local addr");
    let count = Arc::new(AtomicUsize::new(0));
    let count2 = Arc::clone(&count);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            count2.fetch_add(1, Ordering::SeqCst);
            read_full_request(&mut stream);
            let _ = stream.write_all(b"HTTP/1.1 500 X\r\nContent-Length: 0\r\n\r\n");
        }
    });
    (format!("http://{addr}/"), count)
}

/// A loopback server that reads one request, then reports whether the
/// client closed the connection within `CLOSE_WAIT` while it held its answer.
fn holding_listener() -> (
    String,
    std::sync::mpsc::Receiver<()>,
    std::sync::mpsc::Receiver<bool>,
) {
    const CLOSE_WAIT: std::time::Duration = std::time::Duration::from_secs(5);
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let addr = listener.local_addr().expect("local addr");
    let (arrived_tx, arrived_rx) = std::sync::mpsc::channel();
    let (closed_tx, closed_rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else {
            return;
        };
        read_full_request(&mut stream);
        let _ = arrived_tx.send(());
        stream
            .set_read_timeout(Some(CLOSE_WAIT))
            .expect("set read timeout");
        let mut byte = [0u8; 1];
        let closed = match stream.read(&mut byte) {
            Ok(read) => read == 0,
            Err(error) => !matches!(
                error.kind(),
                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
            ),
        };
        let _ = closed_tx.send(closed);
    });
    (format!("http://{addr}/"), arrived_rx, closed_rx)
}

async fn wait_for_arrival(arrived: std::sync::mpsc::Receiver<()>) {
    tokio::task::spawn_blocking(move || {
        arrived
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("the request reached the loopback server");
    })
    .await
    .expect("join");
}

/// Dropping the app-side `decide` future aborts the request on the shared
/// runtime, so the server sees the connection close while it holds its answer.
#[tokio::test]
async fn dropping_decide_closes_the_connection() {
    let (url, arrived, closed) = holding_listener();
    let client = DecisionsClient::new(url, DUMMY_KEY);
    let app_side = tokio::spawn(async move {
        let _ = client
            .decide("m", "q", &decision_config(), &HashMap::new())
            .await;
    });
    wait_for_arrival(arrived).await;
    app_side.abort();
    let _ = app_side.await;
    let closed = tokio::task::spawn_blocking(move || closed.recv().expect("report"))
        .await
        .expect("join");
    assert!(closed, "the client kept the connection open after the drop");
}

/// Dropping the app-side key check aborts its ping the same way.
#[tokio::test]
async fn dropping_the_key_check_closes_the_connection() {
    let (url, arrived, closed) = holding_listener();
    let checker = HttpKeyCheck::new();
    let app_side = tokio::spawn(async move {
        check_endpoint(checker.http.clone(), url, DUMMY_KEY.to_string()).await
    });
    wait_for_arrival(arrived).await;
    app_side.abort();
    let _ = app_side.await;
    let closed = tokio::task::spawn_blocking(move || closed.recv().expect("report"))
        .await
        .expect("join");
    assert!(closed, "the client kept the connection open after the drop");
}

/// N10: an `sk-or-` key never reaches the network, and takes the fallback.
#[tokio::test]
async fn an_openrouter_key_is_never_sent_by_the_decisions_client() {
    let (url, count) = counting_listener();
    let client = DecisionsClient::new(url, "sk-or-v1-dummy");
    let err = client
        .decide("m", "q", &decision_config(), &HashMap::new())
        .await
        .unwrap_err();
    assert_eq!(err, DecisionError::OpenRouterKey);
    let resolved = client
        .decide_with_fallback("m", "q", &decision_config(), &HashMap::new())
        .await;
    assert!(resolved.is_fallback());
    assert_eq!(resolved.action, "cold");
    assert_eq!(count.load(Ordering::SeqCst), 0, "no request was made");
}

/// N10: the key check answers `OpenRouterKey` without any request.
#[tokio::test]
async fn an_openrouter_key_is_never_pinged() {
    let checker = HttpKeyCheck::new();
    assert_eq!(
        checker.check("  sk-or-v1-dummy ").await,
        KeyVerdict::OpenRouterKey
    );
}

/// The key-check URL is the NanoGPT `api-keys/current` read and a
/// non-OpenRouter key is sent to it as a bearer header.
#[test]
fn key_check_request_targets_the_nanogpt_key_endpoint() {
    let http = reqwest::Client::new();
    let built = key_check_request(&http, KEY_ENDPOINT, "sk-nano-dummy")
        .build()
        .expect("builds");
    assert_eq!(built.method(), reqwest::Method::GET);
    assert_eq!(
        built.url().as_str(),
        "https://api.nano-gpt.com/api/v1/api-keys/current"
    );
}
