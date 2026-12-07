//! Player POT (§2.5A) and the provider seam, ported from the Kotlin
//! `PoTokenProvider` interface in `YouTubeExtractor.kt` and the
//! `NativePlayerPoTokenProvider` / `CachingPlayerPoTokenProvider` in
//! `PoTokenProviders.kt`, plus the flag-level player-POT leg
//! (`YouTubeExtractor.obtainPlayerPot`, doc 27 semantics).
//!
//! The GVS half of the seam lives here too (the trait covers both token
//! kinds); the GVS *rules* (when a token is requested and how it is
//! appended to media URLs) are in [`crate::gvs`].

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::clients::YouTubeClientConfig;
use crate::error::{codes, ExtractError, ExtractionException};
use crate::po_token::PoTokenException;

/// GVS POT result (§2.5B): the token plus the visitor data it was minted
/// against, when the minter reports one. Original: the `PoTokenResult`
/// data class in `YouTubeExtractor.kt`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PoTokenResult {
    pub token: String,
    pub visitor_data: Option<String>,
}

/// The boxed future returned by [`PoTokenProvider::player_po_token`]
/// (named to satisfy clippy's type-complexity gate without changing the
/// shape).
pub type PlayerPotFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Option<String>, PoTokenException>> + Send + 'a>>;

/// The boxed future returned by [`PoTokenProvider::gvs_po_token`].
pub type GvsPotFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Option<PoTokenResult>, PoTokenException>> + Send + 'a>>;

/// PO-token provider seam (§2.5). Wave K3 supplies the real WebView
/// minters (BotGuard / BaseJsPatch); a host with no provider attaches no
/// player POT and appends no GVS `pot=` — clients that require tokens
/// simply fail in the sweep and the next client is tried, mirroring the
/// original's degradation (§2.5 failure summary).
pub trait PoTokenProvider: Send + Sync {
    /// Player POT for `serviceIntegrityDimensions` (§2.5A).
    /// `Ok(None)` = unavailable.
    fn player_po_token<'a>(
        &'a self,
        config: YouTubeClientConfig,
        visitor_data: &'a str,
    ) -> PlayerPotFuture<'a>;

    /// GVS POT appended as `pot=` to media URLs (§2.5B).
    /// `Ok(None)` = token-less success.
    fn gvs_po_token<'a>(
        &'a self,
        config: YouTubeClientConfig,
        video_id: &'a str,
    ) -> GvsPotFuture<'a>;
}

// ---------------------------------------------------------------------------
// Native player POT seam (§2.5A) — EXPERIMENTAL, interface only
// ---------------------------------------------------------------------------

/// EXPERIMENTAL — the §2.5A player-POT seam.
///
/// The original's player POT is produced by `AndroidPoTokenGenerator`
/// (SafetyNet/DroidGuard-class): it runs device/Google-side and **cannot
/// be recovered statically** — only the protobuf type name
/// (`com.youtube.proto.ServiceIntegrityDimensions`) survives in the
/// tree. There is therefore nothing faithful to implement on desktop:
/// [`PoTokenProvider::player_po_token`] returns `Ok(None)`
/// (unavailable), which the extractor treats as "proceed without a
/// player POT" for recommended clients and as a client failure for the
/// single required client (ONESIE_ANDROID_X86, itself unimplementable
/// on desktop). GVS minting is delegated to `gvs_delegate` (typically a
/// WebView-backed provider).
pub struct NativePlayerPoTokenProvider {
    gvs_delegate: Option<Arc<dyn PoTokenProvider>>,
}

impl NativePlayerPoTokenProvider {
    pub fn new(gvs_delegate: Option<Arc<dyn PoTokenProvider>>) -> Self {
        NativePlayerPoTokenProvider { gvs_delegate }
    }
}

impl PoTokenProvider for NativePlayerPoTokenProvider {
    fn player_po_token<'a>(
        &'a self,
        _config: YouTubeClientConfig,
        _visitor_data: &'a str,
    ) -> PlayerPotFuture<'a> {
        Box::pin(async { Ok(None) })
    }

    fn gvs_po_token<'a>(
        &'a self,
        config: YouTubeClientConfig,
        video_id: &'a str,
    ) -> GvsPotFuture<'a> {
        match &self.gvs_delegate {
            Some(delegate) => delegate.gvs_po_token(config, video_id),
            None => Box::pin(async { Ok(None) }),
        }
    }
}

// ---------------------------------------------------------------------------
// Per-visitorData caching provider (doc 27)
// ---------------------------------------------------------------------------

/// One cached player POT: the minted token and the millisecond instant
/// at which it stops being served.
struct CacheEntry {
    token: String,
    expiry_millis: i64,
}

/// Per-visitorData player-POT cache (K7-C1, doc 27 §3): the original's
/// `wm.c` caches the minted `ServiceIntegrityDimensions` per INPUT
/// (visitorData) string and serves it while `now < expiry`, with
/// `expiry = max(5 min, (PotResponse.time − 1800) s)`. The port's
/// [`PoTokenProvider`] seam returns only the finished token string — the
/// response's `time` field is not plumbed through it — so the cache uses
/// the recovered DEFAULT `time` (7200 s), giving the default expiry
/// max(300 s, 5400 s) = 5400 s. Only successful (non-null) mints are
/// cached; failures are never cached (the original returns null and the
/// next call retries the mint). GVS tokens pass through untouched (their
/// own minters carry their own caches).
pub struct CachingPlayerPoTokenProvider {
    delegate: Arc<dyn PoTokenProvider>,
    clock: Arc<dyn Fn() -> i64 + Send + Sync>,
    cache: Mutex<HashMap<String, CacheEntry>>,
}

impl CachingPlayerPoTokenProvider {
    /// max(5 min, (7200 − 1800) s) with the recovered default response
    /// time: `max(300_000, (7200 − 1800) * 1000)`.
    pub const EXPIRY_MILLIS: i64 = 5_400_000;

    /// `clock` returns the current time in milliseconds since the Unix
    /// epoch (the Kotlin default is `System.currentTimeMillis()`); it
    /// is injectable so tests can control expiry.
    pub fn new(
        delegate: Arc<dyn PoTokenProvider>,
        clock: Arc<dyn Fn() -> i64 + Send + Sync>,
    ) -> Self {
        CachingPlayerPoTokenProvider {
            delegate,
            clock,
            cache: Mutex::new(HashMap::new()),
        }
    }

    /// A caching provider reading the real system clock.
    pub fn with_system_clock(delegate: Arc<dyn PoTokenProvider>) -> Self {
        Self::new(
            delegate,
            Arc::new(|| {
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
                    .unwrap_or(0)
            }),
        )
    }
}

impl PoTokenProvider for CachingPlayerPoTokenProvider {
    fn player_po_token<'a>(
        &'a self,
        config: YouTubeClientConfig,
        visitor_data: &'a str,
    ) -> PlayerPotFuture<'a> {
        Box::pin(async move {
            let now = (self.clock)();
            {
                let mut cache = self.cache.lock().expect("player POT cache poisoned");
                match cache.get(visitor_data) {
                    Some(hit) if now < hit.expiry_millis => {
                        return Ok(Some(hit.token.clone()));
                    }
                    Some(_) => {
                        // Expired: drop the entry and mint afresh.
                        cache.remove(visitor_data);
                    }
                    None => {}
                }
            }
            let minted = self.delegate.player_po_token(config, visitor_data).await?;
            if let Some(token) = &minted {
                let mut cache = self.cache.lock().expect("player POT cache poisoned");
                cache.insert(
                    visitor_data.to_string(),
                    CacheEntry {
                        token: token.clone(),
                        expiry_millis: now + Self::EXPIRY_MILLIS,
                    },
                );
            }
            Ok(minted)
        })
    }

    fn gvs_po_token<'a>(
        &'a self,
        config: YouTubeClientConfig,
        video_id: &'a str,
    ) -> GvsPotFuture<'a> {
        // GVS tokens pass through untouched, every call.
        self.delegate.gvs_po_token(config, video_id)
    }
}

// ---------------------------------------------------------------------------
// The player-POT leg (doc 27)
// ---------------------------------------------------------------------------

/// A code-24 player-POT failure (original: `ExtractionException(OTHER,
/// ERR_POTOKEN_EXTRACT_FAIL, …)` raised by `addPlayerPoToken`).
fn pot_extract_fail(message: impl Into<String>) -> ExtractionException {
    ExtractionException::new(
        ExtractError::Other,
        codes::ERR_POTOKEN_EXTRACT_FAIL,
        message,
    )
}

/// The flag-level core of the player-POT leg (§2.5A + K7-C1 doc-27
/// alignment), extracted so the recommended-skip branch is directly
/// testable — the recovered 32-client table contains NO
/// `player_pot_recommended = true` client, so no real config can reach
/// that branch through the sweep.
///
/// Semantics, faithful to the Kotlin original: the whole block is gated
/// by the global switch (`enabled`, default on); when neither flag is
/// set, or the switch is off, it returns `Ok(None)` immediately — no
/// login/visitor checks run and `mint` is never called. Inside, the
/// original's pre-mint rejections apply BEFORE any minting — a
/// logged-in request ("login not support player pot") and an empty
/// visitorData both raise code 24 from `addPlayerPoToken`, which is
/// FATAL when the client requires POT and logged-and-skipped when it
/// merely recommends it. A mint returning `Ok(None)` is the generator's
/// null-return case (the original's generator is always present; a
/// missing provider is folded into this case by
/// [`obtain_player_pot_for`]): fatal-if-required, skip-if-recommended.
/// No retry, no fallback to another mechanism for the player slot.
pub async fn obtain_player_pot<F, Fut>(
    required: bool,
    recommended: bool,
    config_name: &str,
    enabled: bool,
    logged_in: bool,
    visitor_data: Option<&str>,
    mint: F,
) -> Result<Option<String>, ExtractionException>
where
    F: FnOnce(String) -> Fut,
    Fut: Future<Output = Result<Option<String>, PoTokenException>>,
{
    if !(required || recommended) || !enabled {
        return Ok(None);
    }
    if logged_in {
        if required {
            return Err(pot_extract_fail("login not support player pot"));
        }
        return Ok(None);
    }
    let visitor_data = match visitor_data {
        Some(vd) if !vd.trim().is_empty() => vd,
        _ => {
            if required {
                return Err(pot_extract_fail("visitorData is empty"));
            }
            return Ok(None);
        }
    };
    match mint(visitor_data.to_string()).await {
        Err(e) => {
            if required {
                Err(pot_extract_fail(format!(
                    "player pot failed for {config_name}: {e}"
                )))
            } else {
                // Recommended: skip player pot, proceed token-less.
                Ok(None)
            }
        }
        Ok(None) => {
            if required {
                Err(pot_extract_fail(format!(
                    "player pot unavailable for {config_name}"
                )))
            } else {
                Ok(None)
            }
        }
        Ok(Some(token)) => Ok(Some(token)),
    }
}

/// The config-level player-POT leg: reads `required` / `recommended`
/// from the client's spec and the config name from
/// `spec().client_name`, and mints through `provider`'s
/// [`PoTokenProvider::player_po_token`]. A missing provider is the
/// generator's null-return case: the mint yields `Ok(None)`.
pub async fn obtain_player_pot_for<P: PoTokenProvider + ?Sized>(
    provider: Option<&P>,
    config: YouTubeClientConfig,
    enabled: bool,
    logged_in: bool,
    visitor_data: Option<&str>,
) -> Result<Option<String>, ExtractionException> {
    let spec = config.spec();
    obtain_player_pot(
        spec.player_pot_required,
        spec.player_pot_recommended,
        spec.client_name,
        enabled,
        logged_in,
        visitor_data,
        |vd| async move {
            match provider {
                Some(provider) => provider.player_po_token(config, &vd).await,
                None => Ok(None),
            }
        },
    )
    .await
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};

    use super::*;

    /// Counting fake provider, translated from the Kotlin
    /// `cachingPlayerProviderCachesPerVisitorData` fake: player mints
    /// return `tok-<visitorData>`, except `vd-bad`, which mints null;
    /// GVS mints return a fixed `gvs` result.
    struct FakeProvider {
        player_mints: AtomicUsize,
        gvs_mints: AtomicUsize,
    }

    impl FakeProvider {
        fn new() -> Self {
            FakeProvider {
                player_mints: AtomicUsize::new(0),
                gvs_mints: AtomicUsize::new(0),
            }
        }
    }

    impl PoTokenProvider for FakeProvider {
        fn player_po_token<'a>(
            &'a self,
            _config: YouTubeClientConfig,
            visitor_data: &'a str,
        ) -> PlayerPotFuture<'a> {
            Box::pin(async move {
                self.player_mints.fetch_add(1, Ordering::SeqCst);
                if visitor_data == "vd-bad" {
                    Ok(None)
                } else {
                    Ok(Some(format!("tok-{visitor_data}")))
                }
            })
        }

        fn gvs_po_token<'a>(
            &'a self,
            _config: YouTubeClientConfig,
            _video_id: &'a str,
        ) -> GvsPotFuture<'a> {
            Box::pin(async move {
                self.gvs_mints.fetch_add(1, Ordering::SeqCst);
                Ok(Some(PoTokenResult {
                    token: "gvs".to_string(),
                    visitor_data: None,
                }))
            })
        }
    }

    fn fixed_clock(millis: i64) -> Arc<dyn Fn() -> i64 + Send + Sync> {
        Arc::new(move || millis)
    }

    // Translated from the Kotlin `cachingPlayerProviderCachesPerVisitorData`.
    #[tokio::test]
    async fn caching_player_provider_caches_per_visitor_data() {
        let delegate = Arc::new(FakeProvider::new());
        let provider = CachingPlayerPoTokenProvider::new(delegate.clone(), fixed_clock(0));
        let config = YouTubeClientConfig::AndroidVr;

        assert_eq!(
            Some("tok-vd-1".to_string()),
            provider
                .player_po_token(config, "vd-1")
                .await
                .expect("mint")
        );
        assert_eq!(
            Some("tok-vd-1".to_string()),
            provider
                .player_po_token(config, "vd-1")
                .await
                .expect("mint")
        );
        assert_eq!(
            1,
            delegate.player_mints.load(Ordering::SeqCst),
            "second call for the same visitorData must hit the cache"
        );
        assert_eq!(
            Some("tok-vd-2".to_string()),
            provider
                .player_po_token(config, "vd-2")
                .await
                .expect("mint")
        );
        assert_eq!(2, delegate.player_mints.load(Ordering::SeqCst));
        // A null mint is a failure and is NOT cached.
        assert_eq!(
            None,
            provider
                .player_po_token(config, "vd-bad")
                .await
                .expect("mint")
        );
        assert_eq!(3, delegate.player_mints.load(Ordering::SeqCst));
        assert_eq!(
            None,
            provider
                .player_po_token(config, "vd-bad")
                .await
                .expect("mint")
        );
        assert_eq!(
            4,
            delegate.player_mints.load(Ordering::SeqCst),
            "failed mints must not be cached"
        );
        // GVS passes through every time.
        provider
            .gvs_po_token(config, "vid")
            .await
            .expect("gvs mint");
        provider
            .gvs_po_token(config, "vid")
            .await
            .expect("gvs mint");
        assert_eq!(2, delegate.gvs_mints.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn caching_player_provider_drops_expired_entries() {
        let delegate = Arc::new(FakeProvider::new());
        let now = Arc::new(AtomicI64::new(0));
        let clock_now = now.clone();
        let provider = CachingPlayerPoTokenProvider::new(
            delegate.clone(),
            Arc::new(move || clock_now.load(Ordering::SeqCst)),
        );
        let config = YouTubeClientConfig::AndroidVr;

        assert_eq!(5_400_000, CachingPlayerPoTokenProvider::EXPIRY_MILLIS);
        provider
            .player_po_token(config, "vd-1")
            .await
            .expect("mint");
        assert_eq!(1, delegate.player_mints.load(Ordering::SeqCst));

        // Served while now < expiry.
        now.store(
            CachingPlayerPoTokenProvider::EXPIRY_MILLIS - 1,
            Ordering::SeqCst,
        );
        provider
            .player_po_token(config, "vd-1")
            .await
            .expect("mint");
        assert_eq!(1, delegate.player_mints.load(Ordering::SeqCst));

        // At expiry the entry is dropped and the token re-minted.
        now.store(
            CachingPlayerPoTokenProvider::EXPIRY_MILLIS,
            Ordering::SeqCst,
        );
        provider
            .player_po_token(config, "vd-1")
            .await
            .expect("mint");
        assert_eq!(2, delegate.player_mints.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn native_provider_player_is_always_unavailable_and_gvs_delegates() {
        let config = YouTubeClientConfig::AndroidVr;

        let bare = NativePlayerPoTokenProvider::new(None);
        assert_eq!(
            None,
            bare.player_po_token(config, "vd").await.expect("player")
        );
        assert_eq!(None, bare.gvs_po_token(config, "vid").await.expect("gvs"));

        let delegate = Arc::new(FakeProvider::new());
        let native = NativePlayerPoTokenProvider::new(Some(delegate as Arc<dyn PoTokenProvider>));
        assert_eq!(
            None,
            native.player_po_token(config, "vd").await.expect("player")
        );
        assert_eq!(
            Some(PoTokenResult {
                token: "gvs".to_string(),
                visitor_data: None,
            }),
            native.gvs_po_token(config, "vid").await.expect("gvs")
        );
    }

    #[tokio::test]
    async fn obtain_player_pot_neither_flag_returns_none_without_minting() {
        let called = Arc::new(AtomicBool::new(false));
        let mint_called = called.clone();
        let result = obtain_player_pot(
            false,
            false,
            "TEST",
            true,
            false,
            Some("vd"),
            move |_vd: String| {
                mint_called.store(true, Ordering::SeqCst);
                async move { Ok::<Option<String>, PoTokenException>(Some("tok".to_string())) }
            },
        )
        .await
        .expect("no failure");
        assert_eq!(None, result);
        assert!(!called.load(Ordering::SeqCst), "mint must not be called");
    }

    #[tokio::test]
    async fn obtain_player_pot_disabled_returns_none_without_minting() {
        let called = Arc::new(AtomicBool::new(false));
        let mint_called = called.clone();
        let result = obtain_player_pot(
            true,
            false,
            "TEST",
            false,
            false,
            Some("vd"),
            move |_vd: String| {
                mint_called.store(true, Ordering::SeqCst);
                async move { Ok::<Option<String>, PoTokenException>(Some("tok".to_string())) }
            },
        )
        .await
        .expect("no failure");
        assert_eq!(None, result);
        assert!(!called.load(Ordering::SeqCst), "mint must not be called");
    }

    #[tokio::test]
    async fn obtain_player_pot_required_logged_in_fails_code_24() {
        let err =
            obtain_player_pot(
                true,
                false,
                "TEST",
                true,
                true,
                Some("vd"),
                |_vd: String| async move {
                    Ok::<Option<String>, PoTokenException>(Some("tok".to_string()))
                },
            )
            .await
            .expect_err("logged-in required POT must fail");
        assert_eq!(ExtractError::Other, err.error);
        assert_eq!(codes::ERR_POTOKEN_EXTRACT_FAIL, err.code);
        assert_eq!(24, err.code);
        assert_eq!("login not support player pot", err.message);
    }

    #[tokio::test]
    async fn obtain_player_pot_required_blank_visitor_data_fails_code_24() {
        for visitor_data in [None, Some(""), Some("   ")] {
            let err = obtain_player_pot(
                true,
                false,
                "TEST",
                true,
                false,
                visitor_data,
                |_vd: String| async move {
                    Ok::<Option<String>, PoTokenException>(Some("tok".to_string()))
                },
            )
            .await
            .expect_err("blank visitorData must fail when required");
            assert_eq!(codes::ERR_POTOKEN_EXTRACT_FAIL, err.code);
            assert_eq!("visitorData is empty", err.message);
        }
    }

    #[tokio::test]
    async fn obtain_player_pot_required_mint_none_fails_code_24() {
        let err = obtain_player_pot(
            true,
            false,
            "TEST",
            true,
            false,
            Some("vd"),
            |_vd: String| async move { Ok::<Option<String>, PoTokenException>(None) },
        )
        .await
        .expect_err("unavailable required POT must fail");
        assert_eq!(codes::ERR_POTOKEN_EXTRACT_FAIL, err.code);
        assert_eq!("player pot unavailable for TEST", err.message);
    }

    #[tokio::test]
    async fn obtain_player_pot_required_mint_error_fails_code_24() {
        let err = obtain_player_pot(
            true,
            false,
            "TEST",
            true,
            false,
            Some("vd"),
            |_vd: String| async move {
                Err::<Option<String>, PoTokenException>(PoTokenException {
                    fail_code: "mint_fail".to_string(),
                    detail: Some("fake".to_string()),
                })
            },
        )
        .await
        .expect_err("failed required POT mint must fail");
        assert_eq!(codes::ERR_POTOKEN_EXTRACT_FAIL, err.code);
        assert!(
            err.message.starts_with("player pot failed for TEST: "),
            "{}",
            err.message
        );
        assert_eq!("player pot failed for TEST: mint_fail: fake", err.message);
    }

    #[tokio::test]
    async fn obtain_player_pot_recommended_mint_error_skips() {
        let result = obtain_player_pot(
            false,
            true,
            "TEST",
            true,
            false,
            Some("vd"),
            |_vd: String| async move {
                Err::<Option<String>, PoTokenException>(PoTokenException {
                    fail_code: "mint_fail".to_string(),
                    detail: Some("fake".to_string()),
                })
            },
        )
        .await
        .expect("recommended failures are skipped");
        assert_eq!(None, result);
    }

    #[tokio::test]
    async fn obtain_player_pot_recommended_mint_none_skips() {
        let result = obtain_player_pot(
            false,
            true,
            "TEST",
            true,
            false,
            Some("vd"),
            |_vd: String| async move { Ok::<Option<String>, PoTokenException>(None) },
        )
        .await
        .expect("recommended unavailability is skipped");
        assert_eq!(None, result);
    }

    #[tokio::test]
    async fn obtain_player_pot_recommended_logged_in_skips() {
        let result =
            obtain_player_pot(
                false,
                true,
                "TEST",
                true,
                true,
                Some("vd"),
                |_vd: String| async move {
                    Ok::<Option<String>, PoTokenException>(Some("tok".to_string()))
                },
            )
            .await
            .expect("recommended login rejection is skipped");
        assert_eq!(None, result);
    }

    #[tokio::test]
    async fn obtain_player_pot_mint_success_returns_token() {
        let result = obtain_player_pot(
            true,
            false,
            "TEST",
            true,
            false,
            Some("vd"),
            |vd: String| async move {
                Ok::<Option<String>, PoTokenException>(Some(format!("tok-{vd}")))
            },
        )
        .await
        .expect("mint succeeds");
        assert_eq!(Some("tok-vd".to_string()), result);
    }

    #[tokio::test]
    async fn obtain_player_pot_for_reads_flags_from_config_spec() {
        // ONESIE_ANDROID_X86 is the one player_pot_required client; with
        // no provider the mint yields Ok(None) — the missing-provider
        // case — which is fatal for a required client.
        let err = obtain_player_pot_for::<FakeProvider>(
            None,
            YouTubeClientConfig::OnesieAndroidX86,
            true,
            false,
            Some("vd"),
        )
        .await
        .expect_err("required POT without a provider must fail");
        assert_eq!(codes::ERR_POTOKEN_EXTRACT_FAIL, err.code);
        assert_eq!("player pot unavailable for ANDROID", err.message);

        // DESKTOP neither requires nor recommends: no mint, no failure,
        // even logged in with no visitor data.
        let result = obtain_player_pot_for::<FakeProvider>(
            None,
            YouTubeClientConfig::Desktop,
            true,
            true,
            None,
        )
        .await
        .expect("unflagged config skips the leg");
        assert_eq!(None, result);

        // With a provider, the required client's mint goes through it.
        let provider = FakeProvider::new();
        let result = obtain_player_pot_for(
            Some(&provider),
            YouTubeClientConfig::OnesieAndroidX86,
            true,
            false,
            Some("vd"),
        )
        .await
        .expect("provider mint succeeds");
        assert_eq!(Some("tok-vd".to_string()), result);
        assert_eq!(1, provider.player_mints.load(Ordering::SeqCst));
    }
}
