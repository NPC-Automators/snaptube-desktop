//! Extractor framework, ported from the Kotlin `ExtractorFramework.kt`
//! (original: the SnapTube pluginlib shapes, EXTRACTOR-RE.md §0 and §1.1).
//!
//! Dispatch is by an ordered registry where the first `host_matches`
//! wins and there is **no** cross-extractor fallback chain.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use crate::error::{codes, ExtractError, ExtractResult, ExtractionException};
use crate::model::ExtractedMediaInfo;

/// Per-request extraction context (original: `PageContext`, §1.1).
///
/// `from` is the caller's source tag (the original's `"from"` JSON key;
/// the value `"player"` skips the original's availability gate).
/// `extras` is the original's free-form extras map, string-valued here.
#[derive(Clone, Debug, PartialEq)]
pub struct PageContext {
    pub url: String,
    pub from: String,
    pub request_partial_info: bool,
    pub extras: HashMap<String, String>,
    pub cookies_path: String,
    pub locale_language_tag: String,
    pub logged_in: bool,
    pub music_mode: bool,
    pub extract_position: String,
    pub local_decipher_available: bool,
    pub js_manager_succeeded_once: bool,
    // K5-A (Kotlin note): the former `sabrEnabled` field was dead —
    // declared but never read anywhere (SABR enablement is carried by
    // YouTubeExtractor's sabrForceFlag/sabrHostSupport constructor
    // parameters, mirroring the original's host statics). It was removed
    // rather than wired to a synthetic read site; no caller constructed
    // PageContext with it. The Rust port likewise has no such field.
}

impl PageContext {
    pub fn new(url: impl Into<String>) -> Self {
        PageContext {
            url: url.into(),
            ..PageContext::default()
        }
    }
}

impl Default for PageContext {
    fn default() -> Self {
        PageContext {
            url: String::new(),
            from: "desktop".to_string(),
            request_partial_info: false,
            extras: HashMap::new(),
            cookies_path: String::new(),
            locale_language_tag: "en".to_string(),
            logged_in: false,
            music_mode: false,
            extract_position: String::new(),
            local_decipher_available: true,
            js_manager_succeeded_once: false,
        }
    }
}

/// URL pre-cleaning, mirroring the original `fixUrl` (§1.1): the URL is
/// truncated at the first whitespace character (original:
/// `PATTER_URL_FIX = Pattern.compile("^(\\S+).*", 32)`).
pub fn fix_url(url: &str) -> String {
    url.chars().take_while(|c| !c.is_whitespace()).collect()
}

/// The boxed future returned by [`SiteExtractor::extract`] (named to
/// satisfy clippy's type-complexity gate without changing the shape).
pub type ExtractFuture<'a> =
    Pin<Box<dyn Future<Output = ExtractResult<ExtractedMediaInfo>> + Send + 'a>>;

/// One site extractor (original: the per-site `lz4` interface, §1.1).
/// `id` is the extractor type reported in results (e.g. `"youtube"`).
pub trait SiteExtractor: Send + Sync {
    fn id(&self) -> &str;
    fn host_matches(&self, url: &str) -> bool;
    fn extract<'a>(&'a self, ctx: PageContext) -> ExtractFuture<'a>;
}

/// Original: the single-method partial-result callback `qw4` (§1.1).
pub trait PartialResultListener: Send + Sync {
    fn on_partial(&self, info: &ExtractedMediaInfo);
}

/// Ordered extractor registry (original: `PluginProvider` +
/// `ExtractorWrapper.findSite`, §0/§1.1): the first extractor whose
/// [`SiteExtractor::host_matches`] accepts the (fixed) URL runs, and only
/// that one — there is no fallback chain.
pub struct ExtractorRegistry {
    extractors: Vec<Arc<dyn SiteExtractor>>,
    /// Runtime-registered extractors (K7-B3): plugin extractors loaded
    /// through the hot-swap gate are consulted BEFORE the built-ins,
    /// mirroring the original's plugin-first dispatch. The Kotlin side
    /// uses a `CopyOnWriteArrayList`; a `Mutex<Vec<_>>` is the Rust
    /// equivalent here (registrations are rare, lookups clone the list).
    dynamic_extractors: Mutex<Vec<Arc<dyn SiteExtractor>>>,
}

impl ExtractorRegistry {
    pub fn new(extractors: Vec<Arc<dyn SiteExtractor>>) -> Self {
        ExtractorRegistry {
            extractors,
            dynamic_extractors: Mutex::new(Vec::new()),
        }
    }

    /// Register a runtime (plugin) extractor; it takes dispatch
    /// precedence (inserted at the FRONT of the dynamic list, as in
    /// Kotlin's `dynamicExtractors.add(0, extractor)`).
    pub fn register(&self, extractor: Arc<dyn SiteExtractor>) {
        let mut dynamic = self
            .dynamic_extractors
            .lock()
            .expect("dynamic extractor registry poisoned");
        dynamic.insert(0, extractor);
    }

    pub fn find(&self, url: &str) -> Option<Arc<dyn SiteExtractor>> {
        let fixed = fix_url(url);
        let dynamic = self
            .dynamic_extractors
            .lock()
            .expect("dynamic extractor registry poisoned")
            .clone();
        dynamic
            .iter()
            .chain(self.extractors.iter())
            .find(|extractor| extractor.host_matches(&fixed))
            .cloned()
    }

    pub async fn extract(&self, ctx: PageContext) -> ExtractResult<ExtractedMediaInfo> {
        let fixed_url = fix_url(&ctx.url);
        let extractor = self.find(&fixed_url).ok_or_else(|| {
            ExtractionException::new(
                ExtractError::NotSupported,
                codes::ERR_UNSUPPORTED_OPERATION,
                format!("No extractor supports url: {fixed_url}"),
            )
        })?;
        let ctx = PageContext {
            url: fixed_url,
            ..ctx
        };
        extractor.extract(ctx).await
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::*;

    struct FakeExtractor {
        id: String,
        matcher: Box<dyn Fn(&str) -> bool + Send + Sync>,
        fail: bool,
        called: AtomicBool,
        last_url: Mutex<Option<String>>,
    }

    impl FakeExtractor {
        fn new(id: &str, matcher: impl Fn(&str) -> bool + Send + Sync + 'static) -> Self {
            FakeExtractor {
                id: id.to_string(),
                matcher: Box::new(matcher),
                fail: false,
                called: AtomicBool::new(false),
                last_url: Mutex::new(None),
            }
        }

        fn failing(id: &str, matcher: impl Fn(&str) -> bool + Send + Sync + 'static) -> Self {
            FakeExtractor {
                fail: true,
                ..FakeExtractor::new(id, matcher)
            }
        }
    }

    impl SiteExtractor for FakeExtractor {
        fn id(&self) -> &str {
            &self.id
        }

        fn host_matches(&self, url: &str) -> bool {
            (self.matcher)(url)
        }

        fn extract<'a>(&'a self, ctx: PageContext) -> ExtractFuture<'a> {
            Box::pin(async move {
                self.called.store(true, Ordering::SeqCst);
                *self.last_url.lock().expect("last_url poisoned") = Some(ctx.url.clone());
                if self.fail {
                    return Err(ExtractionException::new(
                        ExtractError::Other,
                        codes::ERR_NETWORK,
                        "fake failure",
                    ));
                }
                Ok(ExtractedMediaInfo::new(
                    ctx.url.clone(),
                    format!("from-{}", self.id),
                ))
            })
        }
    }

    #[test]
    fn fix_url_truncates_at_first_whitespace() {
        assert_eq!("https://a.b/c", fix_url("https://a.b/c d"));
        assert_eq!("https://a.b/c", fix_url("https://a.b/c\td"));
        assert_eq!("https://a.b/c", fix_url("https://a.b/c\nd"));
        assert_eq!("https://a.b/c", fix_url("https://a.b/c"));
        assert_eq!("", fix_url(""));
    }

    #[test]
    fn page_context_defaults_match_kotlin() {
        let ctx = PageContext::new("https://example.com/watch");
        assert_eq!("desktop", ctx.from);
        assert!(!ctx.request_partial_info);
        assert!(ctx.extras.is_empty());
        assert_eq!("", ctx.cookies_path);
        assert_eq!("en", ctx.locale_language_tag);
        assert!(!ctx.logged_in);
        assert!(!ctx.music_mode);
        assert_eq!("", ctx.extract_position);
        assert!(ctx.local_decipher_available);
        assert!(!ctx.js_manager_succeeded_once);
    }

    #[tokio::test]
    async fn registry_first_match_wins() {
        let first = Arc::new(FakeExtractor::new("first", |_| true));
        let second = Arc::new(FakeExtractor::new("second", |_| true));
        let registry = ExtractorRegistry::new(vec![first.clone(), second.clone()]);

        let found = registry.find("https://example.com/watch").expect("a match");
        assert_eq!("first", found.id());

        let info = registry
            .extract(PageContext::new("https://example.com/watch"))
            .await
            .expect("extraction succeeds");
        assert_eq!("from-first", info.title);
        assert!(!second.called.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn registry_has_no_fallback_when_first_match_fails() {
        let first = Arc::new(FakeExtractor::failing("first", |_| true));
        let second = Arc::new(FakeExtractor::new("second", |_| true));
        let registry = ExtractorRegistry::new(vec![first, second.clone()]);

        let err = registry
            .extract(PageContext::new("https://example.com/watch"))
            .await
            .expect_err("the first extractor's error must propagate");
        assert_eq!(codes::ERR_NETWORK, err.code);
        assert!(!second.called.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn registry_throws_not_supported_when_no_match() {
        let registry =
            ExtractorRegistry::new(vec![Arc::new(FakeExtractor::new("never", |_| false))]);
        let err = registry
            .extract(PageContext::new("https://example.com/x"))
            .await
            .expect_err("no match must throw");
        assert_eq!(ExtractError::NotSupported, err.error);
        assert_eq!(codes::ERR_UNSUPPORTED_OPERATION, err.code);
        assert_eq!(29, err.code);
    }

    #[tokio::test]
    async fn registry_truncates_url_at_first_whitespace() {
        let fake = Arc::new(FakeExtractor::new("fake", |url| {
            url == "https://example.com/watch?v=1"
        }));
        let registry = ExtractorRegistry::new(vec![fake.clone()]);
        let info = registry
            .extract(PageContext::new(
                "https://example.com/watch?v=1 extra words",
            ))
            .await
            .expect("extraction succeeds");
        assert_eq!("https://example.com/watch?v=1", info.url);
        assert_eq!(
            Some("https://example.com/watch?v=1".to_string()),
            *fake.last_url.lock().expect("last_url poisoned")
        );
    }

    #[tokio::test]
    async fn dynamic_registration_takes_precedence_over_builtins() {
        let builtin = Arc::new(FakeExtractor::new("builtin", |_| true));
        let registry = ExtractorRegistry::new(vec![builtin]);
        let plugin = Arc::new(FakeExtractor::new("plugin", |_| true));
        registry.register(plugin);

        let found = registry.find("https://example.com/watch").expect("a match");
        assert_eq!("plugin", found.id());

        let info = registry
            .extract(PageContext::new("https://example.com/watch"))
            .await
            .expect("extraction succeeds");
        assert_eq!("from-plugin", info.title);

        // A later registration goes in front of an earlier one.
        let newer = Arc::new(FakeExtractor::new("newer", |_| true));
        registry.register(newer);
        let found = registry.find("https://example.com/watch").expect("a match");
        assert_eq!("newer", found.id());
    }
}
