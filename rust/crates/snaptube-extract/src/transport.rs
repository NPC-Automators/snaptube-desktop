//! HTTP transport seam for the extractor (mirrors the Kotlin Ktor seam's
//! call shape). The extract crate never performs I/O itself: the engine
//! crate supplies the concrete reqwest implementation, and tests supply
//! fakes — exactly as the Kotlin tests fake the Ktor client.

use std::future::Future;
use std::pin::Pin;

use crate::error::ExtractResult;

/// A completed HTTP response: status code plus the body decoded as text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    pub body: String,
}

/// The boxed future returned by [`HttpTransport::get_text`] (named to
/// satisfy clippy's type-complexity gate without changing the shape).
pub type TextFuture<'a> = Pin<Box<dyn Future<Output = ExtractResult<String>> + Send + 'a>>;

/// The boxed future returned by [`HttpTransport::post`].
pub type ResponseFuture<'a> =
    Pin<Box<dyn Future<Output = ExtractResult<HttpResponse>> + Send + 'a>>;

/// Minimal text-oriented HTTP transport used by the Innertube layer.
///
/// The trait is object-shaped through boxed futures (rather than
/// `async fn` in a trait) so implementations stay dyn-friendly for the
/// engine's orchestration service.
pub trait HttpTransport: Send + Sync {
    /// GET `url` with `headers`, returning the response body as text.
    /// Implementations surface transport failures as an
    /// [`crate::error::ExtractionException`].
    fn get_text<'a>(&'a self, url: &'a str, headers: Vec<(String, String)>) -> TextFuture<'a>;

    /// POST `body` to `url` with `headers`, returning the raw status and
    /// body so callers can apply their own status handling (the Kotlin
    /// Innertube client inspects the status itself).
    fn post<'a>(
        &'a self,
        url: &'a str,
        headers: Vec<(String, String)>,
        body: String,
    ) -> ResponseFuture<'a>;
}
