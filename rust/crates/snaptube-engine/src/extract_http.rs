//! Reqwest implementation of the extractor's HTTP transport seam.
//!
//! [`ReqwestTransport`] is the engine-side concrete transport behind
//! `snaptube_extract::transport::HttpTransport` (the Rust mirror of
//! the Kotlin Ktor seam). The extract crate itself stays free of any
//! HTTP client: it only names the trait, and every Innertube / ytcfg
//! / player call it makes goes through here.
//!
//! The client is the shared engine client built by
//! [`crate::net::http_client`]: rustls TLS, user agent
//! `SnaptubeDesktop/1.0`, a 20-second connect timeout and a
//! 60-second total timeout — the same conventions as every other
//! engine HTTP call (suggestions, thumbnails, feed helpers). No
//! cookies file is attached: extractor callers pass any headers they
//! need explicitly, per request, exactly as the Kotlin seam did.
//!
//! # Status handling — `get_text` returns the body for ANY status
//!
//! `get_text` deliberately does **not** fail on a non-2xx status.
//! Its Kotlin counterpart is a Ktor `get` + `bodyAsText`, and Ktor's
//! default `HttpClient` does not throw on non-2xx (it only does so
//! with `expectSuccess` enabled, which the Kotlin ytcfg fetch does
//! not use); that fetch instead wraps the whole call in
//! `runCatching` and degrades to `null` when the returned body fails
//! to parse. Mirroring that behaviour, this implementation hands the
//! body back for every status and lets the caller decide what the
//! status means — a caller that needs the status code uses
//! [`HttpTransport::post`], which returns it verbatim. Only a
//! transport-level failure (DNS, connect, timeout, body read) is an
//! error here, reported as `ExtractError::IoException` with
//! `codes::ERR_NETWORK_IO_EXCEPTION`, which the Kotlin callers'
//! `runCatching`-to-`None` handling treats as recoverable.
//!
//! `post` likewise returns the status and body verbatim for ANY
//! status: the Kotlin `fetchPlayer` checks the status itself, so a
//! 403 (or any other non-2xx) is data, not an exception. Only a
//! transport-level failure becomes
//! `ExtractError::IoException` / `codes::ERR_NETWORK_IO_EXCEPTION`.

use std::future::Future;
use std::pin::Pin;

use snaptube_extract::error;
use snaptube_extract::transport::{HttpResponse, HttpTransport};

/// Concrete [`HttpTransport`] backed by a shared `reqwest::Client`.
///
/// Construct with [`ReqwestTransport::new`]; the client is built
/// once and reused for every request, so connection pooling and the
/// engine's timeout policy apply uniformly.
pub struct ReqwestTransport {
    client: reqwest::Client,
}

impl ReqwestTransport {
    /// Build a transport on the shared engine HTTP client
    /// (see [`crate::net::http_client`]): rustls, 20-second connect
    /// timeout, 60-second total timeout, no cookies file.
    ///
    /// Client construction only fails on TLS setup errors; should
    /// that ever happen, fall back to a default `reqwest::Client`
    /// rather than panicking — extractor callers already treat
    /// transport failures as recoverable.
    pub fn new() -> Self {
        let client = crate::net::http_client(None).unwrap_or_else(|_| reqwest::Client::new());
        Self { client }
    }
}

impl Default for ReqwestTransport {
    fn default() -> Self {
        Self::new()
    }
}

/// Map a `reqwest` transport failure to the extractor error model:
/// an I/O exception with the network-I/O code (14), matching how
/// the Kotlin seam's failures surfaced to its callers.
fn network_error(url: &str, err: reqwest::Error) -> error::ExtractionException {
    error::ExtractionException::new(
        error::ExtractError::IoException,
        error::codes::ERR_NETWORK_IO_EXCEPTION,
        format!("network error for {url}: {err}"),
    )
}

impl HttpTransport for ReqwestTransport {
    fn get_text<'a>(
        &'a self,
        url: &'a str,
        headers: Vec<(String, String)>,
    ) -> Pin<Box<dyn Future<Output = error::ExtractResult<String>> + Send + 'a>> {
        Box::pin(async move {
            let mut request = self.client.get(url);
            for (name, value) in headers {
                request = request.header(name, value);
            }
            let response = request
                .send()
                .await
                .map_err(|err| network_error(url, err))?;
            // Any status is success here (see the module docs): the
            // body goes back to the caller, who decides what the
            // status means. Only a body-read failure is an error.
            response
                .text()
                .await
                .map_err(|err| network_error(url, err))
        })
    }

    fn post<'a>(
        &'a self,
        url: &'a str,
        headers: Vec<(String, String)>,
        body: String,
    ) -> Pin<Box<dyn Future<Output = error::ExtractResult<HttpResponse>> + Send + 'a>> {
        Box::pin(async move {
            let mut request = self.client.post(url);
            for (name, value) in headers {
                request = request.header(name, value);
            }
            let response = request
                .body(body)
                .send()
                .await
                .map_err(|err| network_error(url, err))?;
            // Status and body pass through verbatim for ANY status
            // (the Kotlin fetchPlayer checks the status itself).
            let status = response.status().as_u16();
            let body = response
                .text()
                .await
                .map_err(|err| network_error(url, err))?;
            Ok(HttpResponse { status, body })
        })
    }
}
