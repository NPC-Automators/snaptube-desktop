//! Reqwest implementation of the extractor's SABR transport seam.
//!
//! [`ReqwestSabrTransport`] is the engine-side concrete transport
//! behind `snaptube_extract::sabr::request::SabrTransport` — the port
//! of the Kotlin `KtorSabrTransport` (Wave K4c), which POSTs the raw
//! UMP request body with the UMP request helper's headers and returns
//! the response body as a blocking stream for the (blocking) UMP
//! stream parser. The extract crate itself stays free of any HTTP
//! client: it only names the trait, and the SABR session loop it
//! drives goes through here.
//!
//! The client is the shared engine client built by
//! [`crate::net::http_client`]: rustls TLS, user agent
//! `SnaptubeDesktop/1.0`, a 20-second connect timeout and a
//! 60-second total timeout — the same conventions as every other
//! engine HTTP call (see `extract_http.rs`, whose client
//! construction and failure-reporting conventions this mirrors).
//!
//! # Content-Type travels on the body
//!
//! The `Content-Type` header (looked up case-insensitively) is NOT
//! sent as a plain header: it is applied to the request body, the
//! reqwest analogue of the Kotlin `ByteArrayContent(body,
//! ContentType.parse(contentType))` shape. The Kotlin comment
//! records why: Ktor drops a manually-set Content-Type header when
//! the body defines none — CI run 46881452923 in the Kotlin program
//! proved the wire request then carried no Content-Type at all. In
//! reqwest terms the net effect is that the Content-Type is set on
//! the request together with the raw body bytes, and every other
//! header is applied as a plain header.
//!
//! # No status check
//!
//! Like the Ktor original, `post` applies **no** status check: the
//! response body is returned for ANY status. The original's
//! host-bridged transport surfaces the response stream to the parser
//! the same way, and a non-UMP body simply parses as an
//! empty/truncated response in the helper's ladder. Only a
//! transport-level failure (DNS, connect, timeout, body read) is an
//! error here.
//!
//! # Error mapping
//!
//! A transport failure becomes a [`UmpException`] with code `0` and
//! the reqwest error's message. Basis: in the Kotlin helper,
//! `postWithTransportRetry` catches generic exceptions from the
//! transport and retries them (only a `UmpException` with code `-11`
//! is rethrown immediately); error normalisation to a coded
//! `UmpException` happens later, in `UmpRequestHelper.normalizeError`
//! (`a0()`), which passes `UmpException`s through unchanged and maps
//! anything else by session state. A transport-raised
//! `UmpException` therefore only needs a code that is not `-11` (so
//! the transport retry still applies) plus the failure's message;
//! `0` is the neutral code with no ladder meaning of its own.
//!
//! # Sync-over-async bridge and buffering
//!
//! The seam is synchronous (the Kotlin transport is `suspend`, but
//! it feeds a blocking parser, and the Rust seam's `post` is a plain
//! blocking call). The async reqwest request is driven to
//! completion on a dedicated worker thread running its own
//! current-thread tokio runtime, so `post` is safe to call from any
//! context — inside or outside a runtime, on either runtime
//! flavour — where `Handle::block_on` / `block_in_place` would
//! panic or deadlock.
//!
//! The Ktor original streams the response channel; this
//! implementation buffers the full response body into an in-memory
//! cursor and returns that as the `Read`. This is an implementation
//! note only: one UMP response is consumed whole by the parser
//! either way.

use std::io::{Cursor, Read};

use snaptube_extract::sabr::request::SabrTransport;
use snaptube_extract::sabr::state::UmpException;

/// Concrete [`SabrTransport`] backed by a shared `reqwest::Client`.
///
/// Construct with [`ReqwestSabrTransport::new`]; the client is built
/// once and reused for every request, so connection pooling and the
/// engine's timeout policy apply uniformly.
pub struct ReqwestSabrTransport {
    client: reqwest::Client,
}

impl ReqwestSabrTransport {
    /// Build a transport on the shared engine HTTP client
    /// (see [`crate::net::http_client`]): rustls, 20-second connect
    /// timeout, 60-second total timeout, no cookies file.
    ///
    /// Client construction only fails on TLS setup errors; should
    /// that ever happen, fall back to a default `reqwest::Client`
    /// rather than panicking — the SABR session loop already treats
    /// transport failures as recoverable.
    pub fn new() -> Self {
        let client = crate::net::http_client(None).unwrap_or_else(|_| reqwest::Client::new());
        Self { client }
    }
}

impl Default for ReqwestSabrTransport {
    fn default() -> Self {
        Self::new()
    }
}

/// Map a `reqwest` transport failure to the seam's failure type:
/// code `0` (never `-11`, so the helper's transport retry still
/// applies — see the module docs) with the error's message.
fn transport_error(err: reqwest::Error) -> UmpException {
    UmpException::new(0, err.to_string())
}

/// Drive `future` to completion from synchronous code.
///
/// The future runs on a dedicated worker thread with its own
/// current-thread tokio runtime (all drivers enabled, so reqwest's
/// connect/read timers and I/O work). Spawning a thread per call is
/// deliberately context-proof: SABR posts are round-based, not a hot
/// path, and this works whether the caller sits inside a
/// multi-thread runtime, a current-thread runtime, or no runtime at
/// all. A runtime-construction failure or a panicked worker surfaces
/// as a code-`0` [`UmpException`], like any other transport failure.
fn block_on<F, T>(future: F) -> Result<T, UmpException>
where
    F: std::future::Future<Output = T> + Send + 'static,
    T: Send + 'static,
{
    let worker = std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build();
        match runtime {
            Ok(runtime) => Ok(runtime.block_on(future)),
            Err(err) => Err(UmpException::new(0, err.to_string())),
        }
    });
    match worker.join() {
        Ok(result) => result,
        Err(_) => Err(UmpException::new(
            0,
            "SABR transport worker thread panicked",
        )),
    }
}

impl SabrTransport for ReqwestSabrTransport {
    fn post(
        &self,
        url: &str,
        headers: &[(String, String)],
        body: &[u8],
    ) -> Result<Box<dyn Read + Send>, UmpException> {
        // Content-Type travels on the body, not as a plain header
        // (see the module docs): the first Content-Type entry,
        // matched case-insensitively, is pulled out; every
        // Content-Type entry is skipped as a plain header, exactly
        // as the Kotlin loop does.
        let mut content_type: Option<String> = None;
        let mut plain_headers: Vec<(String, String)> = Vec::with_capacity(headers.len());
        for (name, value) in headers {
            if name.eq_ignore_ascii_case("content-type") {
                if content_type.is_none() {
                    content_type = Some(value.clone());
                }
            } else {
                plain_headers.push((name.clone(), value.clone()));
            }
        }

        let client = self.client.clone();
        let url = url.to_string();
        let body = body.to_vec();
        let bytes = block_on(async move {
            let mut request = client.post(&url);
            for (name, value) in plain_headers {
                request = request.header(name, value);
            }
            // The body's Content-Type, applied to the request with
            // the raw body bytes — the `ByteArrayContent` shape.
            if let Some(content_type) = content_type {
                request = request.header(reqwest::header::CONTENT_TYPE, content_type);
            }
            // No status check (see the module docs): the body goes
            // back for ANY status, and only a transport-level
            // failure — send or body read — is an error.
            let response = request.body(body).send().await.map_err(transport_error)?;
            response.bytes().await.map_err(transport_error)
        })??;
        Ok(Box::new(Cursor::new(bytes.to_vec())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::{TcpListener, TcpStream};
    use std::sync::mpsc;
    use std::time::Duration;

    /// One request as the loopback server saw it on the wire.
    struct CapturedRequest {
        method: String,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    }

    impl CapturedRequest {
        fn header(&self, name: &str) -> Option<&str> {
            self.headers
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.as_str())
        }
    }

    /// Serve exactly one canned HTTP response on a loopback listener
    /// in a std thread; returns the URL to post to and a receiver
    /// yielding the captured request once it has been read.
    fn serve_once(
        status: u16,
        response_body: &'static [u8],
    ) -> (String, mpsc::Receiver<CapturedRequest>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(10)))
                .unwrap();
            let captured = read_request(&mut stream);
            let response = format!(
                "HTTP/1.1 {status} X\r\nContent-Type: application/vnd.yt-ump\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                response_body.len()
            );
            stream.write_all(response.as_bytes()).unwrap();
            stream.write_all(response_body).unwrap();
            stream.flush().unwrap();
            let _ = tx.send(captured);
        });
        (format!("http://{addr}/ump"), rx)
    }

    /// Read one HTTP/1.1 request with a Content-Length body.
    fn read_request(stream: &mut TcpStream) -> CapturedRequest {
        let mut buf: Vec<u8> = Vec::new();
        let mut chunk = [0u8; 1024];
        let header_end = loop {
            let n = stream.read(&mut chunk).unwrap();
            assert!(n > 0, "connection closed before headers complete");
            buf.extend_from_slice(&chunk[..n]);
            if let Some(pos) = find_subslice(&buf, b"\r\n\r\n") {
                break pos + 4;
            }
        };
        let head = String::from_utf8_lossy(&buf[..header_end]).into_owned();
        let mut lines = head.lines();
        let request_line = lines.next().unwrap_or_default();
        let method = request_line
            .split(' ')
            .next()
            .unwrap_or_default()
            .to_string();
        let mut headers: Vec<(String, String)> = Vec::new();
        let mut content_length = 0usize;
        for line in lines {
            if let Some((name, value)) = line.split_once(':') {
                let value = value.trim().to_string();
                if name.trim().eq_ignore_ascii_case("content-length") {
                    content_length = value.parse().unwrap_or(0);
                }
                headers.push((name.trim().to_string(), value));
            }
        }
        let mut body = buf[header_end..].to_vec();
        while body.len() < content_length {
            let n = stream.read(&mut chunk).unwrap();
            assert!(n > 0, "connection closed before body complete");
            body.extend_from_slice(&chunk[..n]);
        }
        body.truncate(content_length);
        CapturedRequest {
            method,
            headers,
            body,
        }
    }

    fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
        haystack
            .windows(needle.len())
            .position(|window| window == needle)
    }

    fn read_all(reader: &mut (dyn Read + Send)) -> Vec<u8> {
        let mut out = Vec::new();
        reader.read_to_end(&mut out).unwrap();
        out
    }

    /// Translation of the Kotlin `ktorTransportPostsAndStreamsResponse`
    /// (SabrPlaybackIntegrationTests): the MockEngine there is
    /// replaced by a real loopback server, so the assertions run
    /// against the actual wire request — method, the body bytes, and
    /// the Content-Type, which reqwest serialises as a real
    /// Content-Type request header (the observable outcome the Kotlin
    /// test asserts via the body's content type).
    #[test]
    fn ktor_transport_posts_and_streams_response() {
        let (url, rx) = serve_once(200, &[9, 8, 7]);
        let transport = ReqwestSabrTransport::new();
        let headers = vec![
            (
                "Content-Type".to_string(),
                "application/x-protobuf".to_string(),
            ),
            ("Accept".to_string(), "application/vnd.yt-ump".to_string()),
        ];
        let mut stream = transport.post(&url, &headers, &[1, 2, 3]).unwrap();
        assert_eq!(read_all(&mut *stream), vec![9, 8, 7]);

        let captured = rx.recv().unwrap();
        assert_eq!(captured.method, "POST");
        assert_eq!(
            captured.header("content-type"),
            Some("application/x-protobuf")
        );
        assert_eq!(captured.header("accept"), Some("application/vnd.yt-ump"));
        assert_eq!(captured.body, vec![1, 2, 3]);
    }

    /// The Content-Type lookup is case-insensitive, as in the Kotlin
    /// `equals(..., ignoreCase = true)` scan.
    #[test]
    fn content_type_lookup_is_case_insensitive() {
        let (url, rx) = serve_once(200, &[9, 8, 7]);
        let transport = ReqwestSabrTransport::new();
        let headers = vec![(
            "content-type".to_string(),
            "application/x-protobuf".to_string(),
        )];
        let mut stream = transport.post(&url, &headers, &[1, 2, 3]).unwrap();
        assert_eq!(read_all(&mut *stream), vec![9, 8, 7]);

        let captured = rx.recv().unwrap();
        assert_eq!(
            captured.header("Content-Type"),
            Some("application/x-protobuf")
        );
        assert_eq!(captured.body, vec![1, 2, 3]);
    }

    /// Without a Content-Type entry the Kotlin transport sets the raw
    /// bytes as the body (`setBody(body)`), which carries no content
    /// type; the wire request likewise has no Content-Type header.
    #[test]
    fn no_content_type_header_when_none_supplied() {
        let (url, rx) = serve_once(200, &[9, 8, 7]);
        let transport = ReqwestSabrTransport::new();
        let headers = vec![("Accept".to_string(), "application/vnd.yt-ump".to_string())];
        let mut stream = transport.post(&url, &headers, &[1, 2, 3]).unwrap();
        assert_eq!(read_all(&mut *stream), vec![9, 8, 7]);

        let captured = rx.recv().unwrap();
        assert_eq!(captured.header("Content-Type"), None);
        assert_eq!(captured.body, vec![1, 2, 3]);
    }

    /// No status check: a 500 response body is returned to the
    /// caller like any other — it parses downstream as an
    /// empty/truncated UMP response, as in the Kotlin transport.
    #[test]
    fn error_status_body_is_returned_without_check() {
        let (url, rx) = serve_once(500, &[5, 4, 3]);
        let transport = ReqwestSabrTransport::new();
        let headers = vec![(
            "Content-Type".to_string(),
            "application/x-protobuf".to_string(),
        )];
        let mut stream = transport.post(&url, &headers, &[1, 2, 3]).unwrap();
        assert_eq!(read_all(&mut *stream), vec![5, 4, 3]);
        let _ = rx.recv().unwrap();
    }

    /// A transport-level failure (nothing listening) maps to an
    /// `UmpException` with code 0 — never -11, so the helper's
    /// transport retry still applies (see the module docs).
    #[test]
    fn transport_failure_maps_to_code_zero() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener);
        let transport = ReqwestSabrTransport::new();
        let result = transport.post(&format!("http://{addr}/ump"), &[], &[1, 2, 3]);
        let err = match result {
            Ok(_) => panic!("posting to a closed port must fail"),
            Err(err) => err,
        };
        assert_eq!(err.error_code, 0);
    }
}
