//! Integration tests for [`ReqwestTransport`], the engine's reqwest
//! implementation of `snaptube_extract::transport::HttpTransport`.
//!
//! Each test stands up a one-shot TCP server on `127.0.0.1:0` (an
//! OS-assigned port), captures the raw request the transport sends,
//! and replies with a canned HTTP response — no external network.
//! Every wait is bounded by a timeout so a failure cannot hang CI.

use std::time::Duration;

use snaptube_engine::extract_http::ReqwestTransport;
use snaptube_extract::transport::HttpTransport;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

/// How long any single wait in these tests may take before failing.
const TIMEOUT: Duration = Duration::from_secs(10);

/// Build a canned HTTP/1.1 response with an exact `Content-Length`
/// and `Connection: close` (the one-shot server serves one request).
fn canned_response(status_line: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status_line}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

/// Position of the blank line ending the request head, if present.
fn header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|window| window == b"\r\n\r\n")
}

/// The request's `Content-Length`, parsed case-insensitively from
/// the head; `0` when the header is absent.
fn content_length(head: &[u8]) -> usize {
    let head = String::from_utf8_lossy(head);
    for line in head.lines() {
        let mut parts = line.splitn(2, ':');
        if let (Some(name), Some(value)) = (parts.next(), parts.next()) {
            if name.trim().eq_ignore_ascii_case("content-length") {
                return value.trim().parse().unwrap_or(0);
            }
        }
    }
    0
}

/// Read one full request from `socket`: the head up to the blank
/// line, then exactly `Content-Length` body bytes.
async fn read_request(socket: &mut TcpStream) -> String {
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0_u8; 1024];
    loop {
        if let Some(end) = header_end(&buf) {
            if buf.len() >= end + 4 + content_length(&buf[..end]) {
                break;
            }
        }
        let read = socket.read(&mut chunk).await.expect("read request");
        if read == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..read]);
    }
    String::from_utf8_lossy(&buf).into_owned()
}

/// Bind a one-shot server on `127.0.0.1:0` that captures the first
/// request, replies with `response`, and returns the captured raw
/// request through the join handle. Returns the server's base URL
/// (`http://127.0.0.1:<port>`) and the handle.
async fn one_shot_server(response: String) -> (String, JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind one-shot server");
    let addr = listener.local_addr().expect("one-shot server addr");
    let handle = tokio::spawn(async move {
        let serve = async {
            let (mut socket, _) = listener.accept().await.expect("accept");
            let request = read_request(&mut socket).await;
            socket
                .write_all(response.as_bytes())
                .await
                .expect("write response");
            let _ = socket.shutdown().await;
            request
        };
        tokio::time::timeout(TIMEOUT, serve)
            .await
            .expect("one-shot server timed out")
    });
    (format!("http://{addr}"), handle)
}

/// Await the captured request, bounded by [`TIMEOUT`].
async fn captured_request(handle: JoinHandle<String>) -> String {
    tokio::time::timeout(TIMEOUT, handle)
        .await
        .expect("capturing the request timed out")
        .expect("one-shot server task panicked")
}

/// Split a raw request into its head and body at the blank line.
fn split_request(request: &str) -> (&str, &str) {
    request.split_once("\r\n\r\n").expect("request has a body")
}

#[tokio::test]
async fn post_sends_exact_body_and_header_and_passes_status_through() {
    // A 403 proves status pass-through: post returns it as data,
    // not as an error (the Kotlin fetchPlayer checks status itself).
    let canned = canned_response("403 Forbidden", "forbidden");
    let (base_url, server) = one_shot_server(canned).await;
    let transport = ReqwestTransport::new();
    let url = format!("{base_url}/player");

    let response = tokio::time::timeout(
        TIMEOUT,
        transport.post(
            &url,
            vec![
                ("X-Custom-Header".to_string(), "custom-value".to_string()),
                ("Content-Type".to_string(), "application/json".to_string()),
            ],
            "{\"hello\":\"world\"}".to_string(),
        ),
    )
    .await
    .expect("post timed out")
    .expect("post should succeed even on a 403 status");

    assert_eq!(response.status, 403);
    assert_eq!(response.body, "forbidden");

    let request = captured_request(server).await;
    let (head, body) = split_request(&request);
    let head_lower = head.to_ascii_lowercase();
    assert!(
        head_lower.starts_with("post /player http/1.1"),
        "unexpected request line: {head}"
    );
    assert!(
        head_lower.contains("x-custom-header: custom-value"),
        "custom header missing from request head: {head}"
    );
    assert_eq!(body, "{\"hello\":\"world\"}");
}

#[tokio::test]
async fn get_text_returns_body_of_200_response() {
    let canned = canned_response("200 OK", "hello ytcfg");
    let (base_url, server) = one_shot_server(canned).await;
    let transport = ReqwestTransport::new();
    let url = format!("{base_url}/config");

    let body = tokio::time::timeout(
        TIMEOUT,
        transport.get_text(
            &url,
            vec![("X-Custom-Header".to_string(), "custom-value".to_string())],
        ),
    )
    .await
    .expect("get_text timed out")
    .expect("get_text should succeed on a 200 status");

    assert_eq!(body, "hello ytcfg");

    let request = captured_request(server).await;
    let (head, _) = split_request(&request);
    let head_lower = head.to_ascii_lowercase();
    assert!(
        head_lower.starts_with("get /config http/1.1"),
        "unexpected request line: {head}"
    );
    assert!(
        head_lower.contains("x-custom-header: custom-value"),
        "custom header missing from request head: {head}"
    );
}
